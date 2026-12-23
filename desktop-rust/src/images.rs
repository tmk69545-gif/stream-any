use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Read;
use std::time::Duration;

use egui::{ColorImage, Context, TextureHandle, TextureOptions};
use image::imageops::FilterType;

use crate::models::AppEvent;
use crate::worker::WorkerPool;

struct CachedImage {
    texture: TextureHandle,
    byte_size: usize,
}

/// Bounded LRU image cache that downscales posters before GPU upload to minimize RAM/VRAM.
pub struct ImageCache {
    entries: HashMap<String, CachedImage>,
    order: VecDeque<String>,
    in_flight: HashSet<String>,
    failed: HashSet<String>,
    used_bytes: usize,
    max_bytes: usize,
}

impl ImageCache {
    pub fn new(max_mb: usize) -> Self {
        Self {
            entries: HashMap::new(),
            order: VecDeque::new(),
            in_flight: HashSet::new(),
            failed: HashSet::new(),
            used_bytes: 0,
            max_bytes: max_mb.clamp(8, 256) * 1024 * 1024,
        }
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

    pub fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
        self.failed.clear();
        self.used_bytes = 0;
    }

    pub fn get_or_fetch(&mut self, url: &str, pool: &WorkerPool) -> Option<&TextureHandle> {
        let trimmed = url.trim();
        if trimmed.is_empty() || !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
            return None;
        }
        if self.entries.contains_key(trimmed) {
            return self.entries.get(trimmed).map(|e| &e.texture);
        }
        if self.failed.contains(trimmed) || self.in_flight.contains(trimmed) {
            return None;
        }
        if self.in_flight.len() >= 12 {
            return None; // Keep peak concurrent decode memory tight
        }

        let owned = trimmed.to_string();
        self.in_flight.insert(owned.clone());
        pool.spawn(move |sender| match download_and_decode(&owned) {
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
        let byte_size = rgba.len();
        let img = ColorImage::from_rgba_unmultiplied([width, height], &rgba);
        let texture = ctx.load_texture(format!("poster:{url}"), img, TextureOptions::LINEAR);
        self.used_bytes = self.used_bytes.saturating_add(byte_size);
        self.entries.insert(
            url.clone(),
            CachedImage {
                texture,
                byte_size,
            },
        );
        self.order.push_back(url);
        self.evict_if_needed();
    }

    pub fn mark_failed(&mut self, url: &str) {
        self.in_flight.remove(url);
        self.failed.insert(url.to_string());
    }

    fn evict_if_needed(&mut self) {
        while self.used_bytes > self.max_bytes {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            if let Some(removed) = self.entries.remove(&oldest) {
                self.used_bytes = self.used_bytes.saturating_sub(removed.byte_size);
            }
        }
    }
}

fn download_and_decode(url: &str) -> Result<(usize, usize, Vec<u8>), String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .user_agent("StreamAny-Desktop/0.1 (Rust)")
        .build()
        .into();

    let mut reader = agent
        .get(url)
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

    let decoded = image::load_from_memory(&bytes).map_err(|e| e.to_string())?;
    let resized = decoded.resize(220, 320, FilterType::Triangle);
    let rgba = resized.to_rgba8();
    let (w, h) = rgba.dimensions();
    Ok((w as usize, h as usize, rgba.into_raw()))
}
