use std::collections::HashSet;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, SystemTime};
use ureq::ResponseExt;

use crate::models::StreamLink;
use crate::storage::video_cache_dir;

const CHUNK_SIZE: u64 = 1024 * 1024; // 1 MiB aligned progressive cache blocks
const MAX_HLS_SEG_BYTES: usize = 16 * 1024 * 1024;
const DEFAULT_PREFETCH_AHEAD: u64 = 6;
const LARGE_CACHE_PREFETCH_AHEAD: u64 = 8;
const MAX_CONCURRENT_PREFETCH: usize = 2;

#[derive(Debug, Clone, Copy)]
pub struct VideoCacheConfig {
    pub enabled: bool,
    pub max_bytes: u64,
}

impl Default for VideoCacheConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            max_bytes: 512 * 1024 * 1024,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct VideoCacheSnapshot {
    pub hits: u64,
    pub misses: u64,
    pub bytes_served_from_cache: u64,
}

#[derive(Default)]
struct CacheStats {
    hits: AtomicU64,
    misses: AtomicU64,
    bytes_served: AtomicU64,
    writes_since_evict: AtomicU64,
    target_chunk: AtomicU64,
    active_total_size: AtomicU64,
    prefetch_cooldown_until: AtomicU64,
    active_url_key: Mutex<Option<String>>,
    prefetch_inflight: Mutex<HashSet<String>>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct ChunkMeta {
    total_size: u64,
    content_type: String,
}

/// Loopback-only HTTP proxy backed by Rust `ureq` (`rustls`) with a bounded LRU disk cache.
/// - Prevents static Linux ffmpeg binaries from crashing in glibc NSS/TLS.
/// - Forwards custom Referer / User-Agent / extra headers.
/// - Rewrites HLS `.m3u8` playlists transparently and caches `.ts`/`.m4s`/`.aac`/`.key` segments.
/// - Caches progressive MP4/MKV/WebM in 1 MiB aligned Range blocks with background read-ahead
///   prefetch so seeking backwards, pause/resume, speed changes, and 429 retries hit disk cache.
pub struct StreamProxy {
    pub local_url: String,
    pub source_url: String,
    stop: Arc<AtomicBool>,
    stats: Arc<CacheStats>,
    last_error: Arc<Mutex<Option<String>>>,
    cache_root: PathBuf,
}

impl StreamProxy {
    #[allow(dead_code)]
    pub fn start(link: &StreamLink) -> Result<Self, String> {
        Self::start_with_cache(link, VideoCacheConfig::default())
    }

    pub fn start_with_cache(link: &StreamLink, cache_cfg: VideoCacheConfig) -> Result<Self, String> {
        let listener = TcpListener::bind("127.0.0.1:0")
            .map_err(|e| format!("Failed binding local stream proxy: {e}"))?;
        let port = listener
            .local_addr()
            .map_err(|e| format!("Failed reading proxy addr: {e}"))?
            .port();
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("Failed setting proxy non-blocking: {e}"))?;

        let stop = Arc::new(AtomicBool::new(false));
        let stop_clone = Arc::clone(&stop);
        let stats = Arc::new(CacheStats::default());
        let stats_clone = Arc::clone(&stats);
        let last_error: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let last_error_clone = Arc::clone(&last_error);
        let root_url = sanitize_upstream_url(&link.url);
        let root_key = cache_key_for(&root_url);
        if let Ok(mut k) = stats.active_url_key.lock() {
            *k = Some(root_key);
        }
        let referer = link.referer.clone();
        let extra_headers = link.headers.clone();
        let default_ua = link
            .user_agent
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                extra_headers
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case("user-agent"))
                    .map(|(_, v)| v.as_str())
            })
            .unwrap_or("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/149.0.0.0 Safari/537.36")
            .to_string();

        // Shared pooled HTTP client with per-stage timeouts (NO global timeout that kills streams at 30s).
        let client: Arc<ureq::Agent> = Arc::new(
            ureq::Agent::config_builder()
                .timeout_resolve(Some(Duration::from_secs(10)))
                .timeout_connect(Some(Duration::from_secs(12)))
                .timeout_send_request(Some(Duration::from_secs(12)))
                .timeout_recv_response(Some(Duration::from_secs(25)))
                .timeout_per_read(Some(Duration::from_secs(30)))
                .http_status_as_error(false)
                .user_agent(&default_ua)
                .build()
                .into(),
        );

        let cache_root = video_cache_dir();
        if cache_cfg.enabled {
            let _ = fs::create_dir_all(cache_root.join("hls"));
            let _ = fs::create_dir_all(cache_root.join("chunks"));
        }
        let cache_root_loop = cache_root.clone();

        thread::Builder::new()
            .name("stream-any-proxy".into())
            .stack_size(512 * 1024)
            .spawn(move || {
                while !stop_clone.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let target_root = root_url.clone();
                            let ref_h = referer.clone();
                            let extra_h = extra_headers.clone();
                            let client_c = Arc::clone(&client);
                            let stop_req = Arc::clone(&stop_clone);
                            let stats_req = Arc::clone(&stats_clone);
                            let err_req = Arc::clone(&last_error_clone);
                            let cache_root_c = cache_root_loop.clone();
                            let _ = thread::Builder::new()
                                .name("stream-any-proxy-conn".into())
                                .stack_size(512 * 1024)
                                .spawn(move || {
                                    let _ = handle_conn(
                                        stream,
                                        port,
                                        &client_c,
                                        &target_root,
                                        ref_h.as_deref(),
                                        &extra_h,
                                        &stop_req,
                                        cache_cfg,
                                        &cache_root_c,
                                        &stats_req,
                                        &err_req,
                                    );
                                });
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(25));
                        }
                        Err(_) => break,
                    }
                }
            })
            .map_err(|e| format!("Failed spawning proxy thread: {e}"))?;

        let lower_url = link.url.to_lowercase();
        let kind_ext = if lower_url.contains(".m3u8") {
            "playlist.m3u8"
        } else if lower_url.contains(".webm") {
            "video.webm"
        } else if lower_url.contains(".mkv") {
            "video.mkv"
        } else {
            "video.mp4"
        };

        Ok(Self {
            local_url: format!("http://127.0.0.1:{port}/{kind_ext}"),
            source_url: link.url.clone(),
            stop,
            stats,
            last_error,
            cache_root,
        })
    }

    pub fn last_error(&self) -> Option<String> {
        self.last_error.lock().ok().and_then(|g| g.clone())
    }

    /// Returns merged normalized `[start_frac, end_frac]` ranges of cached chunks on disk
    /// for the active progressive media stream, so the player seek bar can visualize buffering.
    pub fn cached_ranges(&self) -> Vec<(f32, f32)> {
        let total = self.stats.active_total_size.load(Ordering::Relaxed);
        if total == 0 {
            return Vec::new();
        }
        let Some(key) = self.stats.active_url_key.lock().ok().and_then(|g| g.clone()) else {
            return Vec::new();
        };
        let chunk_dir = self.cache_root.join("chunks").join(key);
        let Ok(rd) = fs::read_dir(&chunk_dir) else {
            return Vec::new();
        };
        let mut indices: Vec<u64> = rd
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                if p.extension().and_then(|s| s.to_str()) != Some("bin") {
                    return None;
                }
                p.file_stem()?.to_str()?.parse::<u64>().ok()
            })
            .collect();
        let total_chunks = total.div_ceil(CHUNK_SIZE).max(1);
        merge_cached_chunks(&mut indices, total_chunks)
    }

    pub fn cache_snapshot(&self) -> VideoCacheSnapshot {
        VideoCacheSnapshot {
            hits: self.stats.hits.load(Ordering::Relaxed),
            misses: self.stats.misses.load(Ordering::Relaxed),
            bytes_served_from_cache: self.stats.bytes_served.load(Ordering::Relaxed),
        }
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for StreamProxy {
    fn drop(&mut self) {
        self.stop();
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_conn(
    mut stream: TcpStream,
    port: u16,
    client: &ureq::Agent,
    root_url: &str,
    referer: Option<&str>,
    extra_headers: &[(String, String)],
    stop: &Arc<AtomicBool>,
    cache_cfg: VideoCacheConfig,
    cache_root: &Path,
    stats: &Arc<CacheStats>,
    last_error: &Arc<Mutex<Option<String>>>,
) -> std::io::Result<()> {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(20)));

    let mut reader = BufReader::new(stream.try_clone()?);
    let mut req_line = String::new();
    if reader.read_line(&mut req_line)? == 0 {
        return Ok(());
    }
    let mut parts = req_line.split_whitespace();
    let method = parts.next().unwrap_or("GET");
    let path = parts.next().unwrap_or("/");
    let is_head = method.eq_ignore_ascii_case("HEAD");

    let mut range_hdr: Option<String> = None;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("range") {
                range_hdr = Some(v.trim().to_string());
            }
        }
    }

    let is_subresource = path.starts_with("/proxy?u=");
    let raw_upstream_url = if let Some(encoded) = path.strip_prefix("/proxy?u=") {
        percent_decode(encoded)
    } else {
        root_url.to_string()
    };
    let upstream_url = sanitize_upstream_url(&raw_upstream_url);

    let lower_up = upstream_url.to_ascii_lowercase();
    let up_path = lower_up.split(['?', '#']).next().unwrap_or(&lower_up);
    if !is_subresource && up_path.ends_with(".zip") {
        let msg = "This server returned a ZIP archive (.zip), not a streamable video — pick another server in Sources or use Download.".to_string();
        record_proxy_error(last_error, &msg, &upstream_url);
        return write_proxy_error(&mut stream, 415, "Unsupported Media Type", &msg, is_head);
    }
    let looks_m3u8 = lower_up.contains(".m3u8");
    let cache_enabled = cache_cfg.enabled && cache_cfg.max_bytes >= 8 * 1024 * 1024;
    let url_key = cache_key_for(&upstream_url);

    // 1. Check HLS segment disk cache first (only for rewritten sub-resources that are not playlists).
    if cache_enabled && is_subresource && !looks_m3u8 && !is_head && range_hdr.is_none() {
        let hls_dir = cache_root.join("hls");
        let seg_path = hls_dir.join(format!("{url_key}.seg"));
        let ct_path = hls_dir.join(format!("{url_key}.ct"));
        if let Ok(bytes) = fs::read(&seg_path) {
            if !bytes.is_empty() {
                let ct = fs::read_to_string(&ct_path).unwrap_or_else(|_| "video/mp2t".into());
                touch_file(&seg_path);
                stats.hits.fetch_add(1, Ordering::Relaxed);
                stats.bytes_served.fetch_add(bytes.len() as u64, Ordering::Relaxed);
                let hdr = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nX-StreamAny-Cache: HIT\r\nConnection: close\r\n\r\n",
                    bytes.len()
                );
                stream.write_all(hdr.as_bytes())?;
                stream.write_all(&bytes)?;
                return Ok(());
            }
        }
    }

    // 2. Check progressive chunk disk cache BEFORE hitting upstream (saves bandwidth & shields against 429 on seek/rewind!).
    let parsed_range = range_hdr.as_deref().and_then(parse_range_header);
    if cache_enabled && !looks_m3u8 && !is_head {
        let chunk_dir = cache_root.join("chunks").join(&url_key);
        if let Some(meta) = load_chunk_meta(&chunk_dir) {
            if meta.total_size > 0 {
                if !is_subresource {
                    stats.active_total_size.store(meta.total_size, Ordering::Relaxed);
                }
                let (req_start, req_end_opt) = match parsed_range {
                    Some((s, e_opt)) => (s, e_opt),
                    None => (0u64, None),
                };
                if req_start < meta.total_size {
                    let first_chunk = req_start / CHUNK_SIZE;
                    stats.target_chunk.store(first_chunk, Ordering::Relaxed);
                    let first_path = chunk_dir.join(format!("{first_chunk}.bin"));
                    if first_path.is_file() {
                        let req_end = req_end_opt
                            .map(|e| e.min(meta.total_size - 1))
                            .unwrap_or(meta.total_size - 1);
                        let is_partial = parsed_range.is_some();
                        let resp_len = req_end - req_start + 1;
                        let hdr = if is_partial {
                            format!(
                                "HTTP/1.1 206 Partial Content\r\nContent-Type: {}\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {req_start}-{req_end}/{}\r\nContent-Length: {resp_len}\r\nX-StreamAny-Cache: HIT\r\nConnection: close\r\n\r\n",
                                meta.content_type, meta.total_size
                            )
                        } else {
                            format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nAccept-Ranges: bytes\r\nContent-Length: {resp_len}\r\nX-StreamAny-Cache: HIT\r\nConnection: close\r\n\r\n",
                                meta.content_type
                            )
                        };
                        stream.write_all(hdr.as_bytes())?;
                        stats.hits.fetch_add(1, Ordering::Relaxed);

                        // Serve contiguous cached chunks, then seamlessly fetch remaining tail from upstream (and cache it!).
                        let mut cur = req_start;
                        while cur <= req_end && !stop.load(Ordering::Relaxed) {
                            let c_idx = cur / CHUNK_SIZE;
                            let c_start = c_idx * CHUNK_SIZE;
                            let c_path = chunk_dir.join(format!("{c_idx}.bin"));
                            if let Ok(mut f) = fs::File::open(&c_path) {
                                touch_file(&c_path);
                                let offset_in_chunk = (cur - c_start) as usize;
                                let want = ((req_end - cur + 1) as usize).min(CHUNK_SIZE as usize - offset_in_chunk);
                                let mut cbuf = Vec::new();
                                if f.read_to_end(&mut cbuf).is_ok() && cbuf.len() > offset_in_chunk {
                                    let avail = (cbuf.len() - offset_in_chunk).min(want);
                                    if avail > 0 {
                                        if stream.write_all(&cbuf[offset_in_chunk..offset_in_chunk + avail]).is_err() {
                                            return Ok(());
                                        }
                                        stats.bytes_served.fetch_add(avail as u64, Ordering::Relaxed);
                                        cur += avail as u64;
                                        spawn_prefetch_chunks(
                                            c_idx,
                                            meta.total_size,
                                            &chunk_dir,
                                            cache_root,
                                            cache_cfg,
                                            client,
                                            &upstream_url,
                                            referer,
                                            extra_headers,
                                            stop,
                                            stats,
                                        );
                                        continue;
                                    }
                                }
                            }
                            // First missing chunk reached -> stream remaining bytes from upstream while populating chunk cache!
                            let tail_range = format!("bytes={cur}-{req_end}");
                            let mut req = build_upstream_req(client, &upstream_url, referer, extra_headers);
                            req = req.header("Range", &tail_range);
                            stats.misses.fetch_add(1, Ordering::Relaxed);
                            let Ok(resp) = req.call() else {
                                break;
                            };
                            let st = resp.status().as_u16();
                            if st >= 400 {
                                let ct = resp
                                    .headers()
                                    .get("content-type")
                                    .and_then(|v| v.to_str().ok())
                                    .unwrap_or("text/plain")
                                    .to_string();
                                let mut er = resp.into_body().into_reader();
                                let mut ebuf = vec![0u8; 2048];
                                let n = er.read(&mut ebuf).unwrap_or(0);
                                ebuf.truncate(n);
                                let detail = parse_upstream_error_detail(st, &ct, &ebuf);
                                record_proxy_error(last_error, &detail, &upstream_url);
                                break;
                            }
                            let mut body_reader = resp.into_body().into_reader();
                            let _ = stream_and_cache_chunks(
                                &mut stream,
                                &mut body_reader,
                                cur,
                                req_end,
                                meta.total_size,
                                &chunk_dir,
                                cache_root,
                                cache_cfg,
                                client,
                                &upstream_url,
                                referer,
                                extra_headers,
                                stop,
                                stats,
                            );
                            break;
                        }
                        return Ok(());
                    }
                }
            }
        }
    }

    // 3. Cache miss: fetch from upstream.
    let mut req = build_upstream_req(client, &upstream_url, referer, extra_headers);
    if let Some(rg) = &range_hdr {
        req = req.header("Range", rg);
    }

    let resp = match req.call() {
        Ok(r) => r,
        Err(e) => {
            let msg = format!("Upstream transport error: {e}");
            record_proxy_error(last_error, &msg, &upstream_url);
            return write_proxy_error(&mut stream, 502, "Bad Gateway", &msg, is_head);
        }
    };

    let status = resp.status().as_u16();
    let content_type = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("application/octet-stream")
        .to_string();
    let content_range = resp
        .headers()
        .get("content-range")
        .and_then(|v| v.to_str().ok())
        .map(String::from);
    let content_len = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .map(String::from);
    let final_url = resp.get_uri().to_string();

    if status >= 400 {
        let mut body_reader = resp.into_body().into_reader();
        let mut err_buf = vec![0u8; 4096];
        let mut filled = 0usize;
        while filled < err_buf.len() {
            match body_reader.read(&mut err_buf[filled..]) {
                Ok(0) | Err(_) => break,
                Ok(n) => filled += n,
            }
        }
        err_buf.truncate(filled);
        let detail = parse_upstream_error_detail(status, &content_type, &err_buf);
        record_proxy_error(last_error, &detail, &upstream_url);
        let reason = status_reason(status);
        let safe_err_hdr = detail.replace(['\r', '\n'], " ");
        let mut hdr = format!(
            "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nX-StreamAny-Error: {safe_err_hdr}\r\nConnection: close\r\n"
        );
        if let Some(cl) = &content_len {
            hdr.push_str(&format!("Content-Length: {cl}\r\n"));
        } else {
            hdr.push_str(&format!("Content-Length: {}\r\n", err_buf.len()));
        }
        hdr.push_str("\r\n");
        stream.write_all(hdr.as_bytes())?;
        if !is_head {
            if !err_buf.is_empty() {
                let _ = stream.write_all(&err_buf);
            }
            if content_len.is_some() {
                let mut rest = [0u8; 4096];
                while let Ok(n) = body_reader.read(&mut rest) {
                    if n == 0 || stream.write_all(&rest[..n]).is_err() {
                        break;
                    }
                }
            }
        }
        return Ok(());
    }

    let is_m3u8 = final_url.to_lowercase().contains(".m3u8")
        || looks_m3u8
        || content_type.to_lowercase().contains("mpegurl");

    if is_m3u8 {
        let Ok(body) = resp.into_body().read_to_string() else {
            return Ok(());
        };
        let rewritten = rewrite_m3u8(&body, &final_url, port);
        let bytes = rewritten.into_bytes();
        let hdr = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/vnd.apple.mpegurl\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            bytes.len()
        );
        stream.write_all(hdr.as_bytes())?;
        if !is_head {
            stream.write_all(&bytes)?;
        }
        return Ok(());
    }

    let low_ct = content_type.to_ascii_lowercase();
    let final_low = final_url.to_ascii_lowercase();
    let final_path = final_low.split(['?', '#']).next().unwrap_or(&final_low);
    if !is_subresource
        && (low_ct.contains("application/zip")
            || low_ct.contains("application/x-zip")
            || final_path.ends_with(".zip"))
    {
        let msg = "This server returned a ZIP archive, not a streamable video — pick another server in Sources or use Download.".to_string();
        record_proxy_error(last_error, &msg, &upstream_url);
        return write_proxy_error(&mut stream, 415, "Unsupported Media Type", &msg, is_head);
    }

    let mut body_reader = resp.into_body().into_reader();
    let mut sniff_prefix = Vec::new();
    if !is_subresource && !is_head && (status == 200 || status == 206) {
        let mut head = [0u8; 4];
        let mut got = 0usize;
        while got < 4 {
            match body_reader.read(&mut head[got..]) {
                Ok(0) | Err(_) => break,
                Ok(n) => got += n,
            }
        }
        sniff_prefix.extend_from_slice(&head[..got]);
        if is_zip_magic(&sniff_prefix) {
            let msg = "This server returned a ZIP archive (PK header), not a streamable video — pick another server in Sources or use Download.".to_string();
            record_proxy_error(last_error, &msg, &upstream_url);
            return write_proxy_error(&mut stream, 415, "Unsupported Media Type", &msg, is_head);
        }
    }

    let reason = status_reason(status);
    let mut hdr = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nAccept-Ranges: bytes\r\nX-StreamAny-Cache: MISS\r\nConnection: close\r\n"
    );
    if let Some(cr) = &content_range {
        hdr.push_str(&format!("Content-Range: {cr}\r\n"));
    }
    if let Some(cl) = &content_len {
        hdr.push_str(&format!("Content-Length: {cl}\r\n"));
    }
    hdr.push_str("\r\n");
    stream.write_all(hdr.as_bytes())?;
    if is_head {
        return Ok(());
    }

    stats.misses.fetch_add(1, Ordering::Relaxed);
    let mut body_reader = std::io::Cursor::new(sniff_prefix).chain(body_reader);

    // Cache HLS segment on disk when status == 200.
    if cache_enabled && is_subresource && status == 200 && range_hdr.is_none() {
        let hls_dir = cache_root.join("hls");
        let _ = fs::create_dir_all(&hls_dir);
        let seg_path = hls_dir.join(format!("{url_key}.seg"));
        let ct_path = hls_dir.join(format!("{url_key}.ct"));
        let mut buf = [0u8; 32 * 1024];
        let mut collected: Option<Vec<u8>> = Some(Vec::new());
        while !stop.load(Ordering::Relaxed) {
            match body_reader.read(&mut buf) {
                Ok(0) => {
                    if let Some(data) = collected.take() {
                        if !data.is_empty() {
                            atomic_write(&seg_path, &data);
                            atomic_write(&ct_path, content_type.as_bytes());
                            maybe_evict_cache(cache_root, cache_cfg.max_bytes, stats);
                        }
                    }
                    break;
                }
                Err(_) => break,
                Ok(n) => {
                    if let Some(col) = &mut collected {
                        if col.len() + n <= MAX_HLS_SEG_BYTES {
                            col.extend_from_slice(&buf[..n]);
                        } else {
                            collected = None;
                        }
                    }
                    if stream.write_all(&buf[..n]).is_err() {
                        break;
                    }
                }
            }
        }
        return Ok(());
    }

    // Tee progressive stream bytes into 1 MiB aligned chunk cache if total size is known.
    let total_size_opt = content_range
        .as_deref()
        .and_then(parse_content_range_total)
        .or_else(|| {
            if status == 200 {
                content_len.as_deref().and_then(|s| s.parse::<u64>().ok())
            } else {
                None
            }
        });
    let start_offset = content_range
        .as_deref()
        .and_then(parse_content_range_start)
        .unwrap_or(0);

    if cache_enabled && (status == 200 || status == 206) {
        if let Some(total_size) = total_size_opt.filter(|&t| t > 0) {
            if !is_subresource {
                stats.active_total_size.store(total_size, Ordering::Relaxed);
            }
            stats.target_chunk.store(start_offset / CHUNK_SIZE, Ordering::Relaxed);
            let chunk_dir = cache_root.join("chunks").join(&url_key);
            save_chunk_meta(
                &chunk_dir,
                &ChunkMeta {
                    total_size,
                    content_type: content_type.clone(),
                },
            );
            let max_end = total_size - 1;
            let req_end = content_range
                .as_deref()
                .and_then(parse_content_range_end)
                .unwrap_or(max_end);
            let _ = stream_and_cache_chunks(
                &mut stream,
                &mut body_reader,
                start_offset,
                req_end,
                total_size,
                &chunk_dir,
                cache_root,
                cache_cfg,
                client,
                &upstream_url,
                referer,
                extra_headers,
                stop,
                stats,
            );
            return Ok(());
        }
    }

    // Fallback plain passthrough (e.g. live stream without Content-Length).
    let mut buf = [0u8; 32 * 1024];
    while !stop.load(Ordering::Relaxed) {
        match body_reader.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                if stream.write_all(&buf[..n]).is_err() {
                    break;
                }
            }
        }
    }
    Ok(())
}

fn build_upstream_req(
    client: &ureq::Agent,
    upstream_url: &str,
    referer: Option<&str>,
    extra_headers: &[(String, String)],
) -> ureq::RequestBuilder<ureq::typestate::WithoutBody> {
    let safe_url = sanitize_upstream_url(upstream_url);
    let mut req = client.get(&safe_url);
    let mut sent_referer = false;
    let mut sent_accept = false;
    for (k, v) in extra_headers {
        let kl = k.to_ascii_lowercase();
        if matches!(
            kl.as_str(),
            "host" | "connection" | "range" | "accept-encoding" | "content-length" | "user-agent"
        ) {
            continue;
        }
        if kl == "referer" {
            sent_referer = true;
        } else if kl == "accept" {
            sent_accept = true;
        }
        if !v.trim().is_empty() {
            req = req.header(k, v.trim());
        }
    }
    if !sent_accept {
        req = req.header("Accept", "*/*");
    }
    if !sent_referer {
        if let Some(r) = referer {
            if !r.trim().is_empty() {
                req = req.header("Referer", r.trim());
            }
        }
    }
    req
}

#[allow(clippy::too_many_arguments)]
fn stream_and_cache_chunks<R: Read>(
    stream: &mut TcpStream,
    reader: &mut R,
    start_offset: u64,
    end_offset: u64,
    total_size: u64,
    chunk_dir: &Path,
    cache_root: &Path,
    cache_cfg: VideoCacheConfig,
    client: &ureq::Agent,
    upstream_url: &str,
    referer: Option<&str>,
    extra_headers: &[(String, String)],
    stop: &Arc<AtomicBool>,
    stats: &Arc<CacheStats>,
) -> std::io::Result<()> {
    let _ = fs::create_dir_all(chunk_dir);
    let mut cur = start_offset;
    let mut cur_chunk_idx = cur / CHUNK_SIZE;
    let mut collecting = cur == cur_chunk_idx * CHUNK_SIZE;
    let mut chunk_buf: Vec<u8> = if collecting {
        Vec::with_capacity(CHUNK_SIZE as usize)
    } else {
        Vec::new()
    };
    let mut buf = [0u8; 32 * 1024];

    // Kick off read-ahead prefetch immediately on cache miss / forward seek so chunks ahead
    // start filling disk cache while the current frame is still decoding!
    spawn_prefetch_chunks(
        cur_chunk_idx,
        total_size,
        chunk_dir,
        cache_root,
        cache_cfg,
        client,
        upstream_url,
        referer,
        extra_headers,
        stop,
        stats,
    );
    let mut last_prefetched_chunk = cur_chunk_idx;

    while !stop.load(Ordering::Relaxed) {
        let n = match reader.read(&mut buf) {
            Ok(0) => {
                // Flush final partial chunk if it is the end of the file.
                if collecting && !chunk_buf.is_empty() {
                    let expected_len = chunk_expected_len(cur_chunk_idx, total_size);
                    if chunk_buf.len() as u64 == expected_len {
                        let path = chunk_dir.join(format!("{cur_chunk_idx}.bin"));
                        if !path.exists() {
                            atomic_write(&path, &chunk_buf);
                            maybe_evict_cache(cache_root, cache_cfg.max_bytes, stats);
                        }
                    }
                }
                break;
            }
            Err(_) => break,
            Ok(n) => n,
        };
        if stream.write_all(&buf[..n]).is_err() {
            break;
        }

        let mut slice = &buf[..n];
        while !slice.is_empty() {
            let chunk_start = cur_chunk_idx * CHUNK_SIZE;
            let expected_len = chunk_expected_len(cur_chunk_idx, total_size);
            let chunk_end = chunk_start + expected_len;
            let take = (chunk_end.saturating_sub(cur) as usize).min(slice.len()).max(1);
            if collecting {
                chunk_buf.extend_from_slice(&slice[..take]);
                if chunk_buf.len() as u64 >= expected_len {
                    let path = chunk_dir.join(format!("{cur_chunk_idx}.bin"));
                    if !path.exists() {
                        atomic_write(&path, &chunk_buf[..expected_len as usize]);
                        maybe_evict_cache(cache_root, cache_cfg.max_bytes, stats);
                    }
                    chunk_buf.clear();
                }
            }
            cur += take as u64;
            slice = &slice[take..];
            if cur >= chunk_end {
                cur_chunk_idx = cur / CHUNK_SIZE;
                stats.target_chunk.store(cur_chunk_idx, Ordering::Relaxed);
                collecting = cur == cur_chunk_idx * CHUNK_SIZE;
                chunk_buf.clear();
                if cur_chunk_idx != last_prefetched_chunk {
                    spawn_prefetch_chunks(
                        cur_chunk_idx,
                        total_size,
                        chunk_dir,
                        cache_root,
                        cache_cfg,
                        client,
                        upstream_url,
                        referer,
                        extra_headers,
                        stop,
                        stats,
                    );
                    last_prefetched_chunk = cur_chunk_idx;
                }
            }
            if cur > end_offset {
                break;
            }
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn spawn_prefetch_chunks(
    current_chunk: u64,
    total_size: u64,
    chunk_dir: &Path,
    cache_root: &Path,
    cache_cfg: VideoCacheConfig,
    client: &ureq::Agent,
    upstream_url: &str,
    referer: Option<&str>,
    extra_headers: &[(String, String)],
    stop: &Arc<AtomicBool>,
    stats: &Arc<CacheStats>,
) {
    let now_secs = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if now_secs < stats.prefetch_cooldown_until.load(Ordering::Relaxed) {
        return;
    }
    let last_chunk = total_size.saturating_sub(1) / CHUNK_SIZE;
    let ahead = if cache_cfg.max_bytes >= 256 * 1024 * 1024 {
        LARGE_CACHE_PREFETCH_AHEAD
    } else {
        DEFAULT_PREFETCH_AHEAD
    };
    // Include delta=0 so mid-chunk seeks also cache the active chunk completely in the background!
    for delta in 0..=ahead {
        let target = current_chunk + delta;
        if target > last_chunk || stop.load(Ordering::Relaxed) {
            break;
        }
        let target_path = chunk_dir.join(format!("{target}.bin"));
        if target_path.exists() {
            continue;
        }
        let key = format!("{}:{target}", chunk_dir.to_string_lossy());
        let inserted = stats
            .prefetch_inflight
            .lock()
            .map(|mut s| {
                if s.len() >= MAX_CONCURRENT_PREFETCH {
                    false
                } else {
                    s.insert(key.clone())
                }
            })
            .unwrap_or(false);
        if !inserted {
            continue;
        }

        let client_c = client.clone();
        let url_c = upstream_url.to_string();
        let ref_c = referer.map(String::from);
        let extra_c = extra_headers.to_vec();
        let stop_c = Arc::clone(stop);
        let stats_c = Arc::clone(stats);
        let cache_root_c = cache_root.to_path_buf();
        let cdir_c = chunk_dir.to_path_buf();
        let _ = thread::Builder::new()
            .name("stream-any-prefetch".into())
            .stack_size(256 * 1024)
            .spawn(move || {
                let c_start = target * CHUNK_SIZE;
                let expected = chunk_expected_len(target, total_size);
                let c_end = c_start + expected - 1;
                let cur_playhead = stats_c.target_chunk.load(Ordering::Relaxed);
                let stale = target + 2 < cur_playhead || target > cur_playhead + ahead + 4;
                if !stale && !stop_c.load(Ordering::Relaxed) && !target_path.exists() {
                    let req = build_upstream_req(&client_c, &url_c, ref_c.as_deref(), &extra_c)
                        .header("Range", &format!("bytes={c_start}-{c_end}"));
                    if let Ok(resp) = req.call() {
                        let st = resp.status().as_u16();
                        if st == 206 || (st == 200 && target == 0 && expected == total_size) {
                            let mut body = resp.into_body().into_reader();
                            let mut data = Vec::with_capacity(expected as usize);
                            let mut buf = [0u8; 32 * 1024];
                            while !stop_c.load(Ordering::Relaxed) && (data.len() as u64) < expected {
                                let playhead = stats_c.target_chunk.load(Ordering::Relaxed);
                                if target + 2 < playhead || target > playhead + ahead + 6 {
                                    break;
                                }
                                match body.read(&mut buf) {
                                    Ok(0) | Err(_) => break,
                                    Ok(n) => {
                                        let need = (expected as usize).saturating_sub(data.len());
                                        data.extend_from_slice(&buf[..n.min(need)]);
                                    }
                                }
                            }
                            if data.len() as u64 == expected {
                                let _ = fs::create_dir_all(&cdir_c);
                                atomic_write(&target_path, &data);
                                maybe_evict_cache(&cache_root_c, cache_cfg.max_bytes, &stats_c);
                            }
                        } else if st == 429 || st == 403 {
                            let until = SystemTime::now()
                                .duration_since(SystemTime::UNIX_EPOCH)
                                .map(|d| d.as_secs() + 15)
                                .unwrap_or(0);
                            stats_c.prefetch_cooldown_until.store(until, Ordering::Relaxed);
                        }
                    }
                }
                if let Ok(mut s) = stats_c.prefetch_inflight.lock() {
                    s.remove(&key);
                }
            });
    }
}

fn merge_cached_chunks(indices: &mut [u64], total_chunks: u64) -> Vec<(f32, f32)> {
    if indices.is_empty() || total_chunks == 0 {
        return Vec::new();
    }
    indices.sort_unstable();
    let mut out = Vec::new();
    let denom = total_chunks as f32;
    let mut start = indices[0];
    let mut prev = indices[0];
    for &idx in &indices[1..] {
        if idx <= prev + 1 {
            prev = idx;
        } else {
            out.push(((start as f32 / denom).clamp(0.0, 1.0), (((prev + 1) as f32) / denom).clamp(0.0, 1.0)));
            start = idx;
            prev = idx;
        }
    }
    out.push(((start as f32 / denom).clamp(0.0, 1.0), (((prev + 1) as f32) / denom).clamp(0.0, 1.0)));
    out
}

fn chunk_expected_len(chunk_idx: u64, total_size: u64) -> u64 {
    let start = chunk_idx * CHUNK_SIZE;
    total_size.saturating_sub(start).min(CHUNK_SIZE)
}

fn load_chunk_meta(chunk_dir: &Path) -> Option<ChunkMeta> {
    let raw = fs::read(chunk_dir.join("meta.json")).ok()?;
    serde_json::from_slice(&raw).ok()
}

fn save_chunk_meta(chunk_dir: &Path, meta: &ChunkMeta) {
    let _ = fs::create_dir_all(chunk_dir);
    if let Ok(bytes) = serde_json::to_vec(meta) {
        atomic_write(&chunk_dir.join("meta.json"), &bytes);
    }
}

fn atomic_write(path: &Path, bytes: &[u8]) {
    let tmp = path.with_extension("tmp");
    if fs::write(&tmp, bytes).is_ok() {
        let _ = fs::rename(&tmp, path);
    } else {
        let _ = fs::remove_file(&tmp);
    }
}

fn touch_file(path: &Path) {
    if let Ok(f) = fs::OpenOptions::new().write(true).open(path) {
        let _ = f.set_modified(SystemTime::now());
    }
}

fn maybe_evict_cache(cache_root: &Path, max_bytes: u64, stats: &CacheStats) {
    let count = stats.writes_since_evict.fetch_add(1, Ordering::Relaxed);
    if count % 12 != 0 {
        return;
    }
    evict_lru_cache(cache_root, max_bytes);
}

pub fn evict_lru_cache(cache_root: &Path, max_bytes: u64) {
    let mut files: Vec<(SystemTime, u64, PathBuf)> = Vec::new();
    collect_cache_files(cache_root, &mut files);
    let mut total: u64 = files.iter().map(|(_, sz, _)| *sz).sum();
    if total <= max_bytes {
        return;
    }
    let target = max_bytes * 9 / 10;
    files.sort_by_key(|(mt, _, _)| *mt);
    for (_, sz, path) in files {
        if total <= target {
            break;
        }
        if fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(sz);
            if path.extension().and_then(|s| s.to_str()) == Some("seg") {
                let _ = fs::remove_file(path.with_extension("ct"));
            }
        }
    }
}

fn collect_cache_files(dir: &Path, out: &mut Vec<(SystemTime, u64, PathBuf)>) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if let Ok(m) = entry.metadata() {
            if m.is_dir() {
                collect_cache_files(&p, out);
            } else if m.is_file() {
                let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("");
                if ext == "bin" || ext == "seg" {
                    let mt = m.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                    out.push((mt, m.len(), p));
                }
            }
        }
    }
}

/// Deterministic 128-bit key stripping ephemeral S3/R2 signature params so renewed presigned URLs
/// for the exact same media file still benefit from cached blocks.
fn cache_key_for(url: &str) -> String {
    let normalized = normalize_cache_url(url);
    let mut h1: u64 = 0xcbf29ce484222325;
    let mut h2: u64 = 0x84222325cbf29ce4;
    for (i, b) in normalized.bytes().enumerate() {
        h1 ^= b as u64;
        h1 = h1.wrapping_mul(0x100000001b3);
        h2 ^= (b as u64).wrapping_add(i as u64);
        h2 = h2.wrapping_mul(0x100000001b3);
    }
    format!("{h1:016x}{h2:016x}")
}

fn normalize_cache_url(url: &str) -> String {
    let Some((base, query)) = url.split_once('?') else {
        return url.to_string();
    };
    let mut kept: Vec<&str> = query
        .split('&')
        .filter(|pair| {
            let k = pair.split_once('=').map(|(k, _)| k).unwrap_or(pair).to_ascii_lowercase();
            !matches!(
                k.as_str(),
                "x-amz-signature"
                    | "x-amz-date"
                    | "x-amz-credential"
                    | "x-amz-expires"
                    | "x-amz-security-token"
                    | "x-amz-signedheaders"
            )
        })
        .collect();
    kept.sort_unstable();
    if kept.is_empty() {
        base.to_string()
    } else {
        format!("{base}?{}", kept.join("&"))
    }
}

fn parse_range_header(raw: &str) -> Option<(u64, Option<u64>)> {
    let val = raw.trim().strip_prefix("bytes=")?;
    let first = val.split(',').next()?.trim();
    let (s, e) = first.split_once('-')?;
    let start = s.trim().parse::<u64>().ok()?;
    let end = if e.trim().is_empty() {
        None
    } else {
        Some(e.trim().parse::<u64>().ok()?)
    };
    Some((start, end))
}

fn parse_content_range_start(cr: &str) -> Option<u64> {
    let spec = cr.trim().strip_prefix("bytes ")?.split_once('/')?.0;
    spec.split_once('-')?.0.trim().parse::<u64>().ok()
}

fn parse_content_range_end(cr: &str) -> Option<u64> {
    let spec = cr.trim().strip_prefix("bytes ")?.split_once('/')?.0;
    spec.split_once('-')?.1.trim().parse::<u64>().ok()
}

fn parse_content_range_total(cr: &str) -> Option<u64> {
    let total = cr.trim().strip_prefix("bytes ")?.split_once('/')?.1.trim();
    if total == "*" {
        None
    } else {
        total.parse::<u64>().ok()
    }
}

fn record_proxy_error(last_error: &Arc<Mutex<Option<String>>>, detail: &str, url: &str) {
    if let Ok(mut g) = last_error.lock() {
        *g = Some(detail.to_string());
    }
    log_proxy_error(&format!("{detail} for {url}"));
}

fn write_proxy_error(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    msg: &str,
    is_head: bool,
) -> std::io::Result<()> {
    let safe_hdr = msg.replace(['\r', '\n'], " ");
    let hdr = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: text/plain; charset=utf-8\r\nX-StreamAny-Error: {safe_hdr}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        msg.len()
    );
    stream.write_all(hdr.as_bytes())?;
    if !is_head {
        stream.write_all(msg.as_bytes())?;
    }
    Ok(())
}

fn log_proxy_error(msg: &str) {
    static LOG_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    let _guard = LOG_LOCK.get_or_init(|| Mutex::new(())).lock().ok();
    if let Some(mut dir) = dirs::data_local_dir() {
        dir.push("stream-any");
        let _ = std::fs::create_dir_all(&dir);
        dir.push("stream-proxy.log");
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir) {
            let line = format!("[stream-proxy] {msg}\n");
            let _ = f.write_all(line.as_bytes());
        }
    }
}

/// Detects standard ZIP local file header (`PK\x03\x04`) or empty archive header (`PK\x05\x06`).
fn is_zip_magic(bytes: &[u8]) -> bool {
    bytes.len() >= 4
        && bytes[0] == b'P'
        && bytes[1] == b'K'
        && ((bytes[2] == 0x03 && bytes[3] == 0x04) || (bytes[2] == 0x05 && bytes[3] == 0x06))
}

/// Extracts a concise human-readable error reason from upstream JSON/text error bodies.
fn parse_upstream_error_detail(status: u16, content_type: &str, body: &[u8]) -> String {
    let text = String::from_utf8_lossy(body);
    let trimmed = text.trim();
    if !trimmed.is_empty() && (content_type.to_ascii_lowercase().contains("json") || trimmed.starts_with('{')) {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
            let err_obj = val.get("error").unwrap_or(&val);
            let inner_code = err_obj.get("code").and_then(|c| c.as_u64());
            let msg = err_obj
                .get("message")
                .and_then(|m| m.as_str())
                .or_else(|| val.get("message").and_then(|m| m.as_str()))
                .unwrap_or("")
                .trim();
            let low = msg.to_ascii_lowercase();
            if low.contains("download quota") || low.contains("quota exceeded") {
                return format!("Google Drive download quota exceeded (HTTP {status})");
            }
            if inner_code == Some(404) || low.contains("file not found") {
                return format!("File not found on server (HTTP 404 inside {status})");
            }
            if !msg.is_empty() {
                let short: String = msg.chars().take(120).collect();
                return format!("Upstream HTTP {status}: {short}");
            }
        }
    }
    match status {
        429 => "Rate limited by upstream CDN (HTTP 429) — pick another server".to_string(),
        403 => "Upstream rejected access (HTTP 403 Forbidden)".to_string(),
        404 | 410 => format!("File expired or removed on server (HTTP {status})"),
        500..=599 => format!("Upstream server error (HTTP {status})"),
        _ => format!("Upstream HTTP {status} {}", status_reason(status)),
    }
}

/// Safely percent-encodes illegal URI characters (raw spaces, `{`, `}`, `[`, `]`, `"`, etc.)
/// emitted by plugins like BollyFlix/HubCloud without double-encoding existing `%XX` escapes.
/// Matches Android OkHttp/ExoPlayer leniency so Rust `ureq`/`http` never fails with `invalid uri character`.
pub(crate) fn sanitize_upstream_url(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = String::with_capacity(bytes.len() + 16);
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'%'
            && i + 2 < bytes.len()
            && bytes[i + 1].is_ascii_hexdigit()
            && bytes[i + 2].is_ascii_hexdigit()
        {
            out.push('%');
            out.push(bytes[i + 1] as char);
            out.push(bytes[i + 2] as char);
            i += 3;
            continue;
        }
        let needs_encode = b <= 0x20
            || b >= 0x7f
            || matches!(b, b'<' | b'>' | b'"' | b'{' | b'}' | b'|' | b'\\' | b'^' | b'`' | b'[' | b']');
        if needs_encode {
            out.push_str(&format!("%{b:02X}"));
        } else {
            out.push(b as char);
        }
        i += 1;
    }
    out
}

fn status_reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        206 => "Partial Content",
        301 => "Moved Permanently",
        302 => "Found",
        304 => "Not Modified",
        307 => "Temporary Redirect",
        308 => "Permanent Redirect",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        410 => "Gone",
        416 => "Range Not Satisfiable",
        429 => "Too Many Requests",
        451 => "Unavailable For Legal Reasons",
        500 => "Internal Server Error",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        _ if status >= 400 => "Error",
        _ => "OK",
    }
}

fn rewrite_m3u8(body: &str, base_url: &str, port: u16) -> String {
    let mut out = String::with_capacity(body.len() + 256);
    for line in body.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            out.push('\n');
        } else if trimmed.starts_with('#') {
            if let Some(pos) = trimmed.find("URI=\"") {
                let start = pos + 5;
                if let Some(end_rel) = trimmed[start..].find('"') {
                    let end = start + end_rel;
                    let abs = resolve_url(base_url, &trimmed[start..end]);
                    out.push_str(&trimmed[..start]);
                    out.push_str(&format!("http://127.0.0.1:{port}/proxy?u={}", percent_encode(&abs)));
                    out.push_str(&trimmed[end..]);
                    out.push('\n');
                    continue;
                }
            }
            out.push_str(line);
            out.push('\n');
        } else {
            let abs = sanitize_upstream_url(&resolve_url(base_url, trimmed));
            out.push_str(&format!("http://127.0.0.1:{port}/proxy?u={}\n", percent_encode(&abs)));
        }
    }
    out
}

fn resolve_url(base: &str, relative: &str) -> String {
    if relative.starts_with("http://") || relative.starts_with("https://") {
        return relative.to_string();
    }
    if relative.starts_with("//") {
        let scheme = base.split_once("://").map(|(s, _)| s).unwrap_or("https");
        return format!("{scheme}:{relative}");
    }
    if relative.starts_with('/') {
        if let Some((scheme, rest)) = base.split_once("://") {
            let host = rest.split('/').next().unwrap_or(rest);
            return format!("{scheme}://{host}{relative}");
        }
    }
    let prefix = base
        .split('?')
        .next()
        .unwrap_or(base)
        .rsplit_once('/')
        .map(|(dir, _)| dir)
        .unwrap_or(base);
    format!("{prefix}/{relative}")
}

fn percent_encode(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() * 2);
    for b in raw.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn percent_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrites_hls_segments_and_uris() {
        let m3u8 = "#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI=\"key.bin\"\nseg0.ts\n";
        let out = rewrite_m3u8(m3u8, "https://cdn.example/live/master.m3u8", 40000);
        assert!(out.contains("http://127.0.0.1:40000/proxy?u="));
        assert!(out.contains("seg0.ts"));
        assert!(out.contains("key.bin"));
    }

    #[test]
    fn maps_429_and_common_http_reasons() {
        assert_eq!(status_reason(429), "Too Many Requests");
        assert_eq!(status_reason(403), "Forbidden");
        assert_eq!(status_reason(410), "Gone");
        assert_eq!(status_reason(504), "Gateway Timeout");
        assert_eq!(status_reason(418), "Error");
    }

    #[test]
    fn percent_round_trips_url() {
        let u = "https://cdn.example/path/a b?c=1&d=2";
        assert_eq!(percent_decode(&percent_encode(u)), u);
    }

    #[test]
    fn cache_key_strips_r2_signature_but_preserves_media_params() {
        let a = "https://abc.r2.cloudflarestorage.com/hub/file.mkv?X-Amz-Date=20261227T100000Z&X-Amz-Signature=111&response-content-disposition=a";
        let b = "https://abc.r2.cloudflarestorage.com/hub/file.mkv?X-Amz-Date=20261227T110000Z&X-Amz-Signature=222&response-content-disposition=a";
        let c = "https://abc.r2.cloudflarestorage.com/hub/file.mkv?id=2&response-content-disposition=a";
        assert_eq!(cache_key_for(a), cache_key_for(b));
        assert_ne!(cache_key_for(a), cache_key_for(c));
    }

    #[test]
    fn parses_range_and_content_range_headers() {
        assert_eq!(parse_range_header("bytes=0-1048575"), Some((0, Some(1048575))));
        assert_eq!(parse_range_header("bytes=1024-"), Some((1024, None)));
        assert_eq!(parse_content_range_start("bytes 100-199/500"), Some(100));
        assert_eq!(parse_content_range_end("bytes 100-199/500"), Some(199));
        assert_eq!(parse_content_range_total("bytes 100-199/500"), Some(500));
        assert_eq!(parse_content_range_total("bytes 0-9/*"), None);
    }

    #[test]
    fn lru_eviction_trims_oldest_chunks_under_cap() {
        let tmp = std::env::temp_dir().join(format!("stream_any_cache_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let cdir = tmp.join("chunks").join("abc");
        fs::create_dir_all(&cdir).unwrap();
        let p0 = cdir.join("0.bin");
        let p1 = cdir.join("1.bin");
        fs::write(&p0, vec![1u8; 4000]).unwrap();
        std::thread::sleep(Duration::from_millis(20));
        fs::write(&p1, vec![2u8; 4000]).unwrap();
        evict_lru_cache(&tmp, 5000);
        assert!(!p0.exists(), "older chunk should be evicted first");
        assert!(p1.exists(), "newer chunk should remain");
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn sanitizes_raw_worker_urls_without_double_encoding() {
        let raw = "https://cloud-dl.example.workers.dev/hash/A Wild Last Boss Appeared S01E01 {Hindi-Japanese} 1080p [BollyFlix].mkv.zip?bytes=490&name=a%20b";
        let safe = sanitize_upstream_url(raw);
        assert!(!safe.contains(' '));
        assert!(!safe.contains('{') && !safe.contains('}'));
        assert!(!safe.contains('[') && !safe.contains(']'));
        assert!(safe.contains("%7BHindi-Japanese%7D"));
        assert!(safe.contains("%5BBollyFlix%5D"));
        assert!(safe.contains("name=a%20b"), "existing %20 must not be double-encoded");
        assert!(safe.parse::<ureq::http::Uri>().is_ok(), "sanitized URL must be valid URI");
    }

    #[test]
    fn parses_upstream_json_errors_and_zip_magic() {
        let quota = br#"{"error":{"code":403,"message":"The download quota for this file has been exceeded."}}"#;
        assert_eq!(
            parse_upstream_error_detail(403, "application/json", quota),
            "Google Drive download quota exceeded (HTTP 403)"
        );
        let not_found = br#"{"error":{"code":404,"message":"File not found: abc123"}}"#;
        assert_eq!(
            parse_upstream_error_detail(403, "application/json", not_found),
            "File not found on server (HTTP 404 inside 403)"
        );
        assert!(parse_upstream_error_detail(429, "text/plain", b"").contains("429"));
        assert!(is_zip_magic(&[b'P', b'K', 0x03, 0x04]));
        assert!(!is_zip_magic(&[0x1a, 0x45, 0xdf, 0xa3]));
    }

    #[test]
    fn merges_contiguous_cached_chunk_ranges() {
        let mut idx = vec![10, 2, 0, 6, 1, 5];
        let spans = merge_cached_chunks(&mut idx, 12);
        assert_eq!(spans.len(), 3);
        assert!((spans[0].0 - 0.0).abs() < 0.001 && (spans[0].1 - 3.0 / 12.0).abs() < 0.001);
        assert!((spans[1].0 - 5.0 / 12.0).abs() < 0.001 && (spans[1].1 - 7.0 / 12.0).abs() < 0.001);
        assert!((spans[2].0 - 10.0 / 12.0).abs() < 0.001 && (spans[2].1 - 11.0 / 12.0).abs() < 0.001);
    }
}