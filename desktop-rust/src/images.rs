use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime};

use egui::{ColorImage, Context, TextureHandle, TextureOptions};

use crate::models::AppEvent;
use crate::storage::posters_cache_dir;
use crate::worker::WorkerPool;

const MAX_DISK_BYTES: u64 = 24 * 1024 * 1024;
const MAX_IN_FLIGHT: usize = 6;
const FAIL_RETRY_COOLDOWN: Duration = Duration::from_secs(45);
const FADE_IN_SECS: f32 = 0.16;
const CHROME_UA: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36";

static DISK_WRITES: AtomicU64 = AtomicU64::new(0);

fn shared_agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::Agent::config_builder()
            .timeout_resolve(Some(Duration::from_secs(8)))
            .timeout_connect(Some(Duration::from_secs(8)))
            .timeout_recv_response(Some(Duration::from_secs(12)))
            .timeout_per_read(Some(Duration::from_secs(10)))
            .http_status_as_error(true)
            .user_agent(CHROME_UA)
            .build()
            .into()
    })
}

struct CachedImage {
    texture: TextureHandle,
    byte_size: usize,
    last_used_frame: u64,
    loaded_at: Instant,
}

/// Bounded true-LRU image cache backed by an LRU disk cache (`~/.cache/stream-any/posters`).
/// - Tracks `last_used_frame` so currently visible thumbnails are NEVER evicted mid-scroll.
/// - Smooth 180ms alpha fade-in prevents abrupt pop-in flashes.
/// - Retries transient download failures after a 45s cooldown instead of locking blanks forever.
/// - Sends browser `Accept` + origin `Referer` headers to avoid hotlink rejections.
pub struct ImageCache {
    entries: HashMap<String, CachedImage>,
    in_flight: HashSet<String>,
    failed: HashMap<String, Instant>,
    used_bytes: usize,
    max_bytes: usize,
    frame_seq: u64,
}

impl ImageCache {
    pub fn new(max_mb: usize) -> Self {
        Self {
            entries: HashMap::new(),
            in_flight: HashSet::new(),
            failed: HashMap::new(),
            used_bytes: 0,
            max_bytes: max_mb.clamp(8, 256) * 1024 * 1024,
            frame_seq: 1,
        }
    }

    pub fn begin_frame(&mut self) {
        self.frame_seq = self.frame_seq.wrapping_add(1);
    }

    pub fn set_limit_mb(&mut self, max_mb: usize) {
        self.max_bytes = max_mb.clamp(8, 256) * 1024 * 1024;
        self.evict_if_needed();
    }

    pub fn used_bytes(&self) -> usize {
        self.used_bytes
    }

    pub fn count(&self) -> usize {
        self.entries.len()
    }

    pub fn is_loading(&self, url: &str) -> bool {
        self.in_flight.contains(url.trim())
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.in_flight.clear();
        self.failed.clear();
        self.used_bytes = 0;
    }

    #[allow(dead_code)]
    pub fn get_or_fetch(&mut self, url: &str, pool: &WorkerPool) -> Option<&TextureHandle> {
        self.get_or_fetch_with_alpha(url, pool).map(|(tex, _)| tex)
    }

    /// Returns `(texture, fade_alpha)` where `fade_alpha` eases `0.0 -> 1.0` over `180ms` on load.
    pub fn get_or_fetch_with_alpha(
        &mut self,
        url: &str,
        pool: &WorkerPool,
    ) -> Option<(&TextureHandle, f32)> {
        let trimmed = url.trim();
        if trimmed.is_empty()
            || !(trimmed.starts_with("http://") || trimmed.starts_with("https://"))
        {
            return None;
        }
        if let Some(entry) = self.entries.get_mut(trimmed) {
            entry.last_used_frame = self.frame_seq;
            let elapsed = entry.loaded_at.elapsed().as_secs_f32();
            let alpha = (elapsed / FADE_IN_SECS).clamp(0.15, 1.0);
            return Some((&entry.texture, alpha));
        }
        if let Some(failed_at) = self.failed.get(trimmed) {
            if failed_at.elapsed() < FAIL_RETRY_COOLDOWN {
                return None;
            }
            self.failed.remove(trimmed);
        }
        if self.in_flight.contains(trimmed) || self.in_flight.len() >= MAX_IN_FLIGHT {
            return None;
        }

        let owned = trimmed.to_string();
        self.in_flight.insert(owned.clone());
        pool.spawn(move |sender| match load_disk_or_download(&owned) {
            Ok((w, h, rgba)) => sender.send(AppEvent::ImageLoaded {
                url: owned,
                width: w,
                height: h,
                rgba,
            }),
            Err(_) => sender.send(AppEvent::ImageFailed { url: owned }),
        });
        None
    }

    pub fn insert_loaded(
        &mut self,
        ctx: &Context,
        url: String,
        width: usize,
        height: usize,
        rgba: Vec<u8>,
    ) {
        self.in_flight.remove(&url);
        self.failed.remove(&url);
        let byte_size = rgba.len();
        let img = ColorImage::from_rgba_unmultiplied([width, height], &rgba);
        let texture = ctx.load_texture(format!("poster:{url}"), img, TextureOptions::LINEAR);
        if let Some(prev) = self.entries.remove(&url) {
            self.used_bytes = self.used_bytes.saturating_sub(prev.byte_size);
        }
        self.used_bytes = self.used_bytes.saturating_add(byte_size);
        self.entries.insert(
            url,
            CachedImage {
                texture,
                byte_size,
                last_used_frame: self.frame_seq,
                loaded_at: Instant::now(),
            },
        );
        self.evict_if_needed();
        // Coalesce bursty image completion wakes into smooth ~30Hz updates instead of repaint storms.
        ctx.request_repaint_after(Duration::from_millis(33));
    }

    pub fn mark_failed(&mut self, url: &str) {
        self.in_flight.remove(url);
        self.failed.insert(url.to_string(), Instant::now());
    }

    /// True LRU eviction protecting thumbnails rendered in the most recent frames so visible
    /// posters never flash back to blank boxes mid-scroll.
    fn evict_if_needed(&mut self) {
        if self.used_bytes <= self.max_bytes {
            return;
        }
        let target = self.max_bytes.saturating_mul(9) / 10;
        let protect_after = self.frame_seq.saturating_sub(3);
        let mut candidates: Vec<(u64, String)> = self
            .entries
            .iter()
            .filter(|(_, e)| e.last_used_frame < protect_after)
            .map(|(k, e)| (e.last_used_frame, k.clone()))
            .collect();
        candidates.sort_unstable_by_key(|(frame, _)| *frame);
        for (_, key) in candidates {
            if self.used_bytes <= target {
                break;
            }
            if let Some(removed) = self.entries.remove(&key) {
                self.used_bytes = self.used_bytes.saturating_sub(removed.byte_size);
            }
        }
    }
}

fn cache_file_for(url: &str) -> PathBuf {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in url.bytes() {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    posters_cache_dir().join(format!("{hash:016x}.img"))
}

fn thumb_cache_file_for(url: &str) -> PathBuf {
    cache_file_for(url).with_extension("jpg")
}

fn origin_referer(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    let host = rest.split('/').next()?;
    if host.is_empty() {
        None
    } else {
        Some(format!("{scheme}://{host}/"))
    }
}

fn load_disk_or_download(url: &str) -> Result<(usize, usize, Vec<u8>), String> {
    let thumb_path = thumb_cache_file_for(url);
    if let Ok(bytes) = fs::read(&thumb_path) {
        if let Ok(decoded) = decode_pre_sized(&bytes) {
            if let Ok(f) = fs::OpenOptions::new().write(true).open(&thumb_path) {
                let _ = f.set_modified(SystemTime::now());
            }
            return Ok(decoded);
        }
        let _ = fs::remove_file(&thumb_path);
    }

    // One-time migration: convert oversized legacy `.img` raw downloads into tiny 260x380 JPEGs.
    let legacy_path = cache_file_for(url);
    if let Ok(bytes) = fs::read(&legacy_path) {
        if let Ok((w, h, rgba, encoded)) = decode_resize_and_encode(&bytes) {
            save_disk_bytes(&thumb_path, &encoded);
            let _ = fs::remove_file(&legacy_path);
            return Ok((w, h, rgba));
        }
        let _ = fs::remove_file(&legacy_path);
    }

    let mut req = shared_agent()
        .get(url)
        .header("Accept", "image/avif,image/webp,image/apng,image/*,*/*;q=0.8");
    if let Some(referer) = origin_referer(url) {
        req = req.header("Referer", &referer);
    }

    let mut reader = req
        .call()
        .map_err(|e| e.to_string())?
        .into_body()
        .into_reader();

    let mut bytes = Vec::new();
    const MAX_DOWNLOAD: u64 = 4 * 1024 * 1024;
    reader
        .by_ref()
        .take(MAX_DOWNLOAD)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;

    let (w, h, rgba, encoded) = decode_resize_and_encode(&bytes)?;
    save_disk_bytes(&thumb_path, &encoded);
    Ok((w, h, rgba))
}

fn decode_pre_sized(bytes: &[u8]) -> Result<(usize, usize, Vec<u8>), String> {
    let decoded = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let (w, h) = (decoded.width(), decoded.height());
    let img = if w > 280 || h > 400 {
        decoded.thumbnail(260, 380)
    } else {
        decoded
    };
    let rgba = img.to_rgba8();
    let (rw, rh) = rgba.dimensions();
    if rw == 0 || rh == 0 {
        return Err("empty image".into());
    }
    Ok((rw as usize, rh as usize, rgba.into_raw()))
}

fn decode_resize_and_encode(bytes: &[u8]) -> Result<(usize, usize, Vec<u8>, Vec<u8>), String> {
    let decoded = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let resized = if decoded.width() > 260 || decoded.height() > 380 {
        decoded.thumbnail(260, 380)
    } else {
        decoded
    };
    let rgb = resized.to_rgb8();
    let mut encoded = Vec::with_capacity(16 * 1024);
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut encoded, 82);
    enc.encode_image(&rgb).map_err(|e| e.to_string())?;
    let rgba = resized.to_rgba8();
    let (w, h) = rgba.dimensions();
    if w == 0 || h == 0 {
        return Err("empty image".into());
    }
    Ok((w as usize, h as usize, rgba.into_raw(), encoded))
}

fn save_disk_bytes(path: &PathBuf, bytes: &[u8]) {
    let dir = posters_cache_dir();
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let tmp = path.with_extension("tmp");
    if fs::write(&tmp, bytes).is_ok() {
        let _ = fs::rename(&tmp, path);
    }
    let w = DISK_WRITES.fetch_add(1, Ordering::Relaxed);
    if w % 24 == 0 {
        evict_poster_disk_lru(&dir, MAX_DISK_BYTES);
    }
}

fn evict_poster_disk_lru(dir: &Path, max_bytes: u64) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(SystemTime, u64, PathBuf)> = Vec::new();
    let mut total = 0u64;
    for entry in rd.flatten() {
        let p = entry.path();
        if let Ok(m) = entry.metadata() {
            if m.is_file() {
                total = total.saturating_add(m.len());
                files.push((m.modified().unwrap_or(SystemTime::UNIX_EPOCH), m.len(), p));
            }
        }
    }
    if total <= max_bytes {
        return;
    }
    let target = max_bytes * 9 / 10;
    files.sort_by_key(|(mt, _, _)| *mt);
    for (_, sz, p) in files {
        if total <= target {
            break;
        }
        if fs::remove_file(&p).is_ok() {
            total = total.saturating_sub(sz);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn poster_cache_key_is_deterministic_and_hex() {
        let a = cache_file_for("https://img.example/poster.jpg");
        let b = cache_file_for("https://img.example/poster.jpg");
        let c = cache_file_for("https://img.example/other.jpg");
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert!(a.to_string_lossy().ends_with(".img"));
    }

    #[test]
    fn extracts_origin_referer_cleanly() {
        assert_eq!(
            origin_referer("https://cdn.example.com/posters/123.jpg").as_deref(),
            Some("https://cdn.example.com/")
        );
        assert_eq!(origin_referer("not-a-url"), None);
    }
}
