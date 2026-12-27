use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use egui::Context;

use crate::models::{EmbeddedTrack, StreamLink, VideoQuality};
use crate::player::{find_ffmpeg, find_ffprobe};
use crate::stream_proxy::{StreamProxy, VideoCacheConfig};
use crate::storage::video_cache_bytes;
use crate::subtitles::{SubtitleCue, parse_subtitle_cues};
use crate::yuv_gl::{YuvFrame, YuvGlRenderer};

type ProbeMeta = (
    Option<f64>,
    Option<String>,
    Vec<EmbeddedTrack>,
    Vec<EmbeddedTrack>,
);

/// Lightweight embedded video/audio player powered by a single `ffmpeg` process
/// piping compact `yuv4mpegpipe` (`yuv420p`) frames directly to an OpenGL YUV->RGB shader
/// (+ `pw-cat`/`aplay` on Linux via loopback TCP PCM pipe).
/// Cuts pipe bandwidth 2.7x and removes the 921k-pixel CPU `ColorImage` loop that caused 10-12 FPS.
pub struct BuiltinPlayer {
    pub link: StreamLink,
    pub quality: VideoQuality,
    pub speed: f32,
    pub paused: bool,
    pub muted: bool,
    pub volume: f32,
    pub position_secs: f64,
    pub seek_base_secs: f64,
    pub duration_secs: Option<f64>,
    pub native_res: Option<String>,
    pub video_size: (usize, usize),
    pub started_at: Instant,
    pub buffering: bool,
    pub fps: f32,
    pub cache_hits: u64,
    pub cache_bytes_saved: u64,
    pub cache_disk_bytes: u64,
    pub cached_ranges: Vec<(f32, f32)>,
    pub audio_tracks: Vec<EmbeddedTrack>,
    pub embedded_subs: Vec<EmbeddedTrack>,
    pub audio_track_idx: usize,
    pub ended: bool,
    pub error: Option<String>,
    pub backend_label: String,
    proxy: Option<Arc<StreamProxy>>,
    last_cache_poll: Instant,

    stop_flag: Arc<AtomicBool>,
    ended_flag: Arc<AtomicBool>,
    volume_bits: Arc<AtomicU32>,
    frame_slot: Arc<Mutex<Option<YuvFrame>>>,
    spare_buf: Arc<Mutex<Option<Vec<u8>>>>,
    meta_slot: Arc<Mutex<Option<ProbeMeta>>>,
    error_slot: Arc<Mutex<Option<String>>>,
    source_fps_bits: Arc<AtomicU32>,
    first_frame_ready: Arc<AtomicBool>,
    video_child: Arc<Mutex<Option<Child>>>,
    audio_sink_child: Arc<Mutex<Option<Child>>>,
    last_frame_idx: u64,
    source_fps: f64,
    fps_counter: u32,
    fps_timer: Instant,
}

impl BuiltinPlayer {
    pub fn start(
        link: StreamLink,
        quality: VideoQuality,
        seek_secs: f64,
        speed: f32,
        muted: bool,
        volume: f32,
        cache_cfg: VideoCacheConfig,
        renderer: Arc<Mutex<YuvGlRenderer>>,
        ctx: Context,
    ) -> Self {
        Self::start_with_proxy(
            link,
            quality,
            seek_secs,
            speed,
            muted,
            volume,
            cache_cfg,
            renderer,
            ctx,
            None,
            None,
            None,
            0,
            Vec::new(),
            Vec::new(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn start_with_proxy(
        link: StreamLink,
        quality: VideoQuality,
        seek_secs: f64,
        speed: f32,
        muted: bool,
        volume: f32,
        cache_cfg: VideoCacheConfig,
        renderer: Arc<Mutex<YuvGlRenderer>>,
        ctx: Context,
        existing_proxy: Option<Arc<StreamProxy>>,
        known_duration: Option<f64>,
        known_res: Option<String>,
        audio_track_idx: usize,
        known_audio: Vec<EmbeddedTrack>,
        known_subs: Vec<EmbeddedTrack>,
    ) -> Self {
        let speed = speed.clamp(0.5, 2.0);
        let ffmpeg_path = find_ffmpeg();
        let ffprobe_path = find_ffprobe();
        let audio_sink = detect_audio_sink();
        let backend_label = match (&ffmpeg_path, &audio_sink) {
            (Some(_), Some(a)) => format!("FFmpeg GL-YUV + {a}"),
            (Some(_), None) => "FFmpeg GL-YUV (video only)".to_string(),
            (None, _) => "FFmpeg not installed".to_string(),
        };

        let frame_slot = if let Ok(mut r) = renderer.lock() {
            r.reset_frame_counter();
            r.frame_slot()
        } else {
            Arc::new(Mutex::new(None))
        };

        let stop_flag = Arc::new(AtomicBool::new(false));
        let ended_flag = Arc::new(AtomicBool::new(false));
        let volume_bits = Arc::new(AtomicU32::new(if muted { 0.0f32 } else { volume }.to_bits()));
        let spare_buf = Arc::new(Mutex::new(None));
        let meta_slot = Arc::new(Mutex::new(None));
        let error_slot = Arc::new(Mutex::new(None));
        let source_fps_bits = Arc::new(AtomicU32::new(24.0f32.to_bits()));
        let first_frame_ready = Arc::new(AtomicBool::new(false));
        let video_child = Arc::new(Mutex::new(None));
        let audio_sink_child = Arc::new(Mutex::new(None));

        let mut player = Self {
            link: link.clone(),
            quality,
            speed,
            paused: false,
            muted,
            volume,
            position_secs: seek_secs,
            seek_base_secs: seek_secs,
            duration_secs: known_duration,
            native_res: known_res,
            video_size: (0, 0),
            started_at: Instant::now(),
            buffering: true,
            fps: 0.0,
            cache_hits: 0,
            cache_bytes_saved: 0,
            cache_disk_bytes: 0,
            cached_ranges: Vec::new(),
            audio_tracks: known_audio.clone(),
            embedded_subs: known_subs.clone(),
            audio_track_idx,
            ended: false,
            error: None,
            backend_label,
            proxy: None,
            last_cache_poll: Instant::now() - Duration::from_secs(5),
            stop_flag: Arc::clone(&stop_flag),
            ended_flag: Arc::clone(&ended_flag),
            volume_bits: Arc::clone(&volume_bits),
            frame_slot: Arc::clone(&frame_slot),
            spare_buf: Arc::clone(&spare_buf),
            meta_slot: Arc::clone(&meta_slot),
            error_slot: Arc::clone(&error_slot),
            source_fps_bits: Arc::clone(&source_fps_bits),
            first_frame_ready: Arc::clone(&first_frame_ready),
            video_child: Arc::clone(&video_child),
            audio_sink_child: Arc::clone(&audio_sink_child),
            last_frame_idx: 0,
            source_fps: 24.0,
            fps_counter: 0,
            fps_timer: Instant::now(),
        };

        let Some(ffmpeg) = ffmpeg_path else {
            player.buffering = false;
            player.error = Some(
                "FFmpeg was not found for built-in playback. Run 'sudo apt install ffmpeg mpv' or click External to open in VLC / mpv / Browser.".to_string(),
            );
            return player;
        };

        let q_tag = link.quality_tag();
        let (tw, th) = quality.effective_dimensions(q_tag.as_deref());
        let is_live = link.is_live || link.url.contains(".m3u8");
        let input_url = if link.url.starts_with("http://") || link.url.starts_with("https://") {
            if let Some(reused) = existing_proxy.filter(|p| p.source_url == link.url) {
                let u = reused.local_url.clone();
                player.cached_ranges = reused.cached_ranges();
                player.proxy = Some(reused);
                u
            } else {
                match StreamProxy::start_with_cache(&link, cache_cfg) {
                    Ok(p) => {
                        let p = Arc::new(p);
                        let u = p.local_url.clone();
                        player.proxy = Some(p);
                        u
                    }
                    Err(e) => {
                        player.buffering = false;
                        player.error = Some(e);
                        return player;
                    }
                }
            }
        } else {
            link.url.clone()
        };

        // Background ffprobe waits until frame #1 is decoded so it never double-hits upstream
        // CDNs simultaneously with ffmpeg, and discovers duration + audio + embedded subtitle tracks.
        let need_probe = known_duration.is_none() || known_audio.is_empty();
        if need_probe {
            if let Some(ffprobe) = ffprobe_path {
                let url_p = input_url.clone();
                let stop_p = Arc::clone(&stop_flag);
                let ready_p = Arc::clone(&first_frame_ready);
                let meta_p = Arc::clone(&meta_slot);
                let ctx_p = ctx.clone();
                let _ = thread::Builder::new()
                    .name("stream-any-probe".into())
                    .stack_size(512 * 1024)
                    .spawn(move || {
                        while !stop_p.load(Ordering::Relaxed) && !ready_p.load(Ordering::Relaxed) {
                            thread::sleep(Duration::from_millis(80));
                        }
                        if stop_p.load(Ordering::Relaxed) {
                            return;
                        }
                        let mut cmd = Command::new(ffprobe);
                        cmd.args([
                            "-v",
                            "error",
                            "-show_entries",
                            "stream=codec_type,codec_name,width,height,channels:stream_tags=language,title:stream_disposition=default:format=duration",
                            "-of",
                            "json",
                        ]);
                        if url_p.starts_with("http://127.0.0.1:") {
                            cmd.args(["-rw_timeout", "10000000"]);
                        }
                        cmd.arg(&url_p).stdin(Stdio::null()).stderr(Stdio::null());
                        hide_console_window(&mut cmd);
                        if let Ok(out) = cmd.output() {
                            if stop_p.load(Ordering::Relaxed) || !out.status.success() {
                                return;
                            }
                            if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&out.stdout) {
                                let (dur, res, audio, subs) = parse_ffprobe_tracks(&val);
                                if let Ok(mut g) = meta_p.lock() {
                                    *g = Some((dur, res, audio, subs));
                                }
                                ctx_p.request_repaint();
                            }
                        }
                    });
            }
        }

        // Bind local TCP PCM pipe BEFORE spawning ffmpeg so one ffmpeg process handles both
        // video + audio cleanly.
        let audio_listener = if let Some(sink_name) = audio_sink {
            match TcpListener::bind("127.0.0.1:0") {
                Ok(l) => {
                    let _ = l.set_nonblocking(true);
                    let port = l.local_addr().ok().map(|a| a.port());
                    port.map(|p| (sink_name, l, p))
                }
                Err(_) => None,
            }
        } else {
            None
        };

        let audio_port = audio_listener.as_ref().map(|(_, _, p)| *p);

        if let Some((sink_name, listener, _)) = audio_listener {
            let stop_a = Arc::clone(&stop_flag);
            let vol_a = Arc::clone(&volume_bits);
            let sink_slot = Arc::clone(&audio_sink_child);

            let _ = thread::Builder::new()
                .name("stream-any-audio".into())
                .stack_size(512 * 1024)
                .spawn(move || {
                    let mut conn = None;
                    while !stop_a.load(Ordering::Relaxed) {
                        match listener.accept() {
                            Ok((s, _)) => {
                                let _ = s.set_nonblocking(false);
                                let _ = s.set_read_timeout(Some(Duration::from_secs(30)));
                                conn = Some(s);
                                break;
                            }
                            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                                thread::sleep(Duration::from_millis(20));
                            }
                            Err(_) => return,
                        }
                    }
                    let Some(mut pcm_in) = conn else {
                        return;
                    };

                    #[cfg(windows)]
                    {
                        let _ = (sink_name, sink_slot);
                        run_winmm_audio_loop(pcm_in, &stop_a, &vol_a);
                        return;
                    }

                    #[cfg(target_os = "linux")]
                    {
                        let mut sink_cmd = if sink_name == "pw-cat" {
                            let mut c = Command::new("/usr/bin/pw-cat");
                            c.args([
                                "--playback",
                                "--raw",
                                "--rate",
                                "48000",
                                "--channels",
                                "2",
                                "--format",
                                "s16",
                                "-",
                            ]);
                            c
                        } else {
                            let mut c = Command::new("/usr/bin/aplay");
                            c.args(["-q", "-f", "S16_LE", "-r", "48000", "-c", "2", "-t", "raw", "-"]);
                            c
                        };
                        sink_cmd
                            .stdin(Stdio::piped())
                            .stdout(Stdio::null())
                            .stderr(Stdio::null());

                        let Ok(mut sink_child) = sink_cmd.spawn() else {
                            return;
                        };
                        let Some(mut sink_in) = sink_child.stdin.take() else {
                            let _ = sink_child.kill();
                            return;
                        };
                        if let Ok(mut g) = sink_slot.lock() {
                            *g = Some(sink_child);
                        }

                        let mut pcm = [0u8; 8192];
                        let mut rem = [0u8; 4];
                        let mut rem_len = 0usize;
                        while !stop_a.load(Ordering::Relaxed) {
                            match pcm_in.read(&mut pcm[rem_len..]) {
                                Ok(0) | Err(_) => break,
                                Ok(read_n) => {
                                    if rem_len > 0 {
                                        pcm[..rem_len].copy_from_slice(&rem[..rem_len]);
                                    }
                                    let total = rem_len + read_n;
                                    let aligned = (total / 4) * 4;
                                    rem_len = total - aligned;
                                    if rem_len > 0 {
                                        rem[..rem_len].copy_from_slice(&pcm[aligned..total]);
                                    }
                                    if aligned == 0 {
                                        continue;
                                    }
                                    let vol = f32::from_bits(vol_a.load(Ordering::Relaxed)).clamp(0.0, 1.5);
                                    scale_pcm_s16le(&mut pcm[..aligned], vol);
                                    if sink_in.write_all(&pcm[..aligned]).is_err() {
                                        break;
                                    }
                                }
                            }
                        }
                    }

                    #[cfg(not(any(target_os = "linux", windows)))]
                    {
                        let _ = (sink_name, sink_slot, pcm_in, stop_a, vol_a);
                    }
                });
        }

        // Single ffmpeg decoder thread -> compact YUV420P (`yuv4mpegpipe`) directly to GL shader!
        {
            let ffmpeg_v = ffmpeg;
            let url_v = input_url;
            let stop_v = Arc::clone(&stop_flag);
            let frame_slot_v = Arc::clone(&frame_slot);
            let spare_slot = Arc::clone(&spare_buf);
            let err_v = Arc::clone(&error_slot);
            let ended_v = Arc::clone(&ended_flag);
            let fps_bits_v = Arc::clone(&source_fps_bits);
            let ready_v = Arc::clone(&first_frame_ready);
            let child_slot = Arc::clone(&video_child);
            let ctx_v = ctx;

            let _ = thread::Builder::new()
                .name("stream-any-video".into())
                .stack_size(1024 * 1024)
                .spawn(move || {
                    let mut cmd = Command::new(&ffmpeg_v);
                    hide_console_window(&mut cmd);
                    cmd.args([
                        "-hide_banner",
                        "-loglevel",
                        "error",
                        "-nostdin",
                        "-threads",
                        "0",
                        "-flags2",
                        "fast",
                        "-fflags",
                        "+fastseek+genpts",
                        "-analyzeduration",
                        "3000000",
                        "-probesize",
                        "3000000",
                    ]);
                    if url_v.starts_with("http://127.0.0.1:") {
                        cmd.args(["-rw_timeout", "30000000"]);
                    }
                    if seek_secs > 0.5 && !is_live {
                        cmd.arg("-ss").arg(format!("{seek_secs:.2}"));
                    }
                    cmd.arg("-i").arg(&url_v);

                    let mut vf = format!(
                        "scale=min(iw\\,{tw}):min(ih\\,{th}):force_original_aspect_ratio=decrease:force_divisible_by=2:flags=fast_bilinear"
                    );
                    if (speed - 1.0).abs() > 0.01 {
                        vf.push_str(&format!(",setpts=PTS/{speed:.3}"));
                    }

                    cmd.args([
                        "-map",
                        "0:v:0",
                        "-vf",
                        &vf,
                        "-pix_fmt",
                        "yuv420p",
                        "-f",
                        "yuv4mpegpipe",
                        "-strict",
                        "-1",
                        "pipe:1",
                    ]);
                    if let Some(aport) = audio_port {
                        let a_map = format!("0:a:{audio_track_idx}?");
                        cmd.args(["-map", &a_map]);
                        if (speed - 1.0).abs() > 0.01 {
                            cmd.args(["-af", &format!("atempo={speed:.3}")]);
                        }
                        cmd.args([
                            "-f",
                            "s16le",
                            "-acodec",
                            "pcm_s16le",
                            "-ar",
                            "48000",
                            "-ac",
                            "2",
                            &format!("tcp://127.0.0.1:{aport}"),
                        ]);
                    }
                    cmd.stdin(Stdio::null())
                        .stdout(Stdio::piped())
                        .stderr(Stdio::piped());

                    let mut child = match cmd.spawn() {
                        Ok(c) => c,
                        Err(e) => {
                            if let Ok(mut g) = err_v.lock() {
                                *g = Some(format!("Failed starting FFmpeg ({ffmpeg_v}): {e}"));
                            }
                            ctx_v.request_repaint();
                            return;
                        }
                    };
                    let stdout = child.stdout.take();
                    let stderr = child.stderr.take();
                    if let Ok(mut g) = child_slot.lock() {
                        *g = Some(child);
                    }

                    let Some(raw_out) = stdout else {
                        return;
                    };
                    let mut reader = BufReader::with_capacity(512 * 1024, raw_out);

                    // Parse YUV4MPEG2 stream header (e.g. `YUV4MPEG2 W1280 H536 F24000:1001 Ip A1:1 C420jpeg`)
                    let mut hdr_line = String::new();
                    let hdr_res = reader.read_line(&mut hdr_line);
                    let parsed = match hdr_res {
                        Ok(n) if n > 0 => parse_y4m_header(&hdr_line),
                        _ => None,
                    };
                    let Some((fw, fh, src_fps, full_range)) = parsed else {
                        if !stop_v.load(Ordering::Relaxed) {
                            let mut err_text = String::new();
                            if let Some(mut se) = stderr {
                                let _ = se.read_to_string(&mut err_text);
                            }
                            let exit_status = child_slot
                                .lock()
                                .ok()
                                .and_then(|mut g| g.take())
                                .and_then(|mut c| c.wait().ok());
                            let io_err = std::io::Error::new(
                                std::io::ErrorKind::UnexpectedEof,
                                "missing YUV4MPEG2 header",
                            );
                            let msg = format_decode_error(&ffmpeg_v, &err_text, exit_status, &io_err);
                            if let Ok(mut g) = err_v.lock() {
                                *g = Some(msg);
                            }
                            ctx_v.request_repaint();
                        }
                        return;
                    };

                    let frame_bytes = fw * fh * 3 / 2;
                    fps_bits_v.store((src_fps as f32).to_bits(), Ordering::Relaxed);
                    let mut buf = vec![0u8; frame_bytes];
                    let eff_fps = (src_fps * speed as f64).clamp(10.0, 60.0);
                    let frame_interval = Duration::from_secs_f64(1.0 / eff_fps);
                    let mut next_tick = Instant::now();
                    let mut idx: u64 = 0;

                    while !stop_v.load(Ordering::Relaxed) {
                        if !read_frame_marker(&mut reader) {
                            if idx == 0 && !stop_v.load(Ordering::Relaxed) {
                                let mut err_text = String::new();
                                if let Some(mut se) = stderr {
                                    let _ = se.read_to_string(&mut err_text);
                                }
                                let exit_status = child_slot
                                    .lock()
                                    .ok()
                                    .and_then(|mut g| g.take())
                                    .and_then(|mut c| c.wait().ok());
                                let io_err = std::io::Error::new(
                                    std::io::ErrorKind::UnexpectedEof,
                                    "stream ended before first frame",
                                );
                                let msg = format_decode_error(&ffmpeg_v, &err_text, exit_status, &io_err);
                                if let Ok(mut g) = err_v.lock() {
                                    *g = Some(msg);
                                }
                                ctx_v.request_repaint();
                            } else if idx > 0 && !stop_v.load(Ordering::Relaxed) {
                                ended_v.store(true, Ordering::Relaxed);
                                ctx_v.request_repaint();
                            }
                            break;
                        }
                        if let Err(e) = reader.read_exact(&mut buf) {
                            if idx == 0 && !stop_v.load(Ordering::Relaxed) {
                                let mut err_text = String::new();
                                if let Some(mut se) = stderr {
                                    let _ = se.read_to_string(&mut err_text);
                                }
                                let exit_status = child_slot
                                    .lock()
                                    .ok()
                                    .and_then(|mut g| g.take())
                                    .and_then(|mut c| c.wait().ok());
                                let msg = format_decode_error(&ffmpeg_v, &err_text, exit_status, &e);
                                if let Ok(mut g) = err_v.lock() {
                                    *g = Some(msg);
                                }
                                ctx_v.request_repaint();
                            }
                            break;
                        }

                        idx += 1;
                        if idx == 1 {
                            ready_v.store(true, Ordering::Relaxed);
                            next_tick = Instant::now();
                        }
                        let ready = std::mem::replace(
                            &mut buf,
                            spare_slot
                                .lock()
                                .ok()
                                .and_then(|mut s| s.take())
                                .filter(|v| v.len() == frame_bytes)
                                .unwrap_or_else(|| vec![0u8; frame_bytes]),
                        );
                        if let Ok(mut slot) = frame_slot_v.lock() {
                            if let Some(old) = slot.replace(YuvFrame {
                                width: fw,
                                height: fh,
                                yuv: ready,
                                full_range,
                                frame_index: idx,
                            }) {
                                if let Ok(mut sp) = spare_slot.lock() {
                                    *sp = Some(old.yuv);
                                }
                            }
                        }
                        ctx_v.request_repaint();

                        next_tick += frame_interval;
                        let now = Instant::now();
                        if next_tick > now {
                            thread::sleep(next_tick - now);
                        } else if now.duration_since(next_tick) > Duration::from_millis(250) {
                            next_tick = now;
                        }
                    }
                });
        }

        player
    }

    pub fn has_played_frame(&self) -> bool {
        self.last_frame_idx > 0
    }

    pub fn update_volume(&mut self, volume: f32, muted: bool) {
        self.volume = volume.clamp(0.0, 1.5);
        self.muted = muted;
        let effective = if self.muted { 0.0 } else { self.volume };
        self.volume_bits.store(effective.to_bits(), Ordering::Relaxed);
    }

    pub fn poll(&mut self, _ctx: &Context) {
        if let Some(p) = &self.proxy {
            let snap = p.cache_snapshot();
            self.cache_hits = snap.hits;
            self.cache_bytes_saved = snap.bytes_served_from_cache;
        }
        if self.last_cache_poll.elapsed() >= Duration::from_secs(1) {
            self.cache_disk_bytes = video_cache_bytes();
            if let Some(p) = &self.proxy {
                self.cached_ranges = p.cached_ranges();
            }
            self.last_cache_poll = Instant::now();
        }
        if self.ended_flag.load(Ordering::Relaxed) {
            self.ended = true;
            self.buffering = false;
        }
        if let Ok(mut g) = self.meta_slot.lock() {
            if let Some((dur, res, audio, subs)) = g.take() {
                if dur.is_some() {
                    self.duration_secs = dur;
                }
                if res.is_some() {
                    self.native_res = res;
                }
                if !audio.is_empty() {
                    self.audio_tracks = audio;
                }
                if !subs.is_empty() {
                    self.embedded_subs = subs;
                }
            }
        }
        if let Ok(mut g) = self.error_slot.lock() {
            if let Some(msg) = g.take() {
                let enriched = if let Some(proxy_err) = self.proxy.as_ref().and_then(|p| p.last_error()) {
                    if proxy_err.contains("File not found")
                        || proxy_err.contains("download quota")
                        || proxy_err.contains("ZIP archive")
                        || proxy_err.contains("Rate limited")
                        || proxy_err.contains("expired or removed")
                    {
                        format!("{proxy_err} — try another server or Search Other Providers.")
                    } else if !msg.contains(&proxy_err) {
                        format!("{proxy_err} ({msg})")
                    } else {
                        msg
                    }
                } else {
                    msg
                };
                self.error = Some(enriched);
                self.buffering = false;
            }
        }
        if let Ok(slot) = self.frame_slot.lock() {
            if let Some(frame) = slot.as_ref() {
                if frame.frame_index != self.last_frame_idx {
                    if self.last_frame_idx == 0 {
                        self.started_at = Instant::now();
                    }
                    self.last_frame_idx = frame.frame_index;
                    self.video_size = (frame.width, frame.height);
                    self.buffering = false;
                    self.fps_counter += 1;
                    let dt = self.fps_timer.elapsed().as_secs_f32();
                    if dt >= 0.75 {
                        self.fps = self.fps_counter as f32 / dt;
                        self.fps_counter = 0;
                        self.fps_timer = Instant::now();
                    }
                }
            }
        }
        let sfps = f32::from_bits(self.source_fps_bits.load(Ordering::Relaxed));
        if sfps.is_finite() && sfps >= 5.0 {
            self.source_fps = sfps as f64;
        }
        if !self.paused && !self.buffering {
            let elapsed_pos = self.seek_base_secs + self.started_at.elapsed().as_secs_f64() * self.speed as f64;
            let frame_pos = self.seek_base_secs + (self.last_frame_idx as f64 / self.source_fps.max(1.0));
            // Keep UI clock anchored smoothly without drifting ahead while buffering
            self.position_secs = if (elapsed_pos - frame_pos).abs() < 2.0 {
                elapsed_pos
            } else {
                frame_pos
            };
            if let Some(dur) = self.duration_secs {
                if self.position_secs > dur {
                    self.position_secs = dur;
                }
            }
        }
    }

    /// Detaches the live `StreamProxy` so seeks/pause/resume/quality/speed restarts reuse
    /// the warm HTTP connection pool and keep background prefetch chunks writing to disk cache.
    pub fn take_proxy(&mut self) -> Option<Arc<StreamProxy>> {
        self.proxy.take()
    }

    /// Stops only `ffmpeg` and audio output while keeping `StreamProxy` prefetching to disk cache.
    pub fn pause_keeping_proxy(&mut self) {
        self.stop_decoder_only();
        self.paused = true;
        self.buffering = false;
    }

    pub fn local_proxy_url(&self) -> Option<String> {
        self.proxy.as_ref().map(|p| p.local_url.clone())
    }

    pub fn stop_decoder_only(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Ok(mut g) = self.video_child.lock() {
            if let Some(mut c) = g.take() {
                let _ = c.kill();
                let _ = c.wait();
            }
        }
        if let Ok(mut g) = self.audio_sink_child.lock() {
            if let Some(mut c) = g.take() {
                let _ = c.kill();
                let _ = c.wait();
            }
        }
    }

    pub fn stop(&mut self) {
        self.stop_decoder_only();
        if let Some(p) = self.proxy.take() {
            if Arc::strong_count(&p) == 1 {
                p.stop();
            }
        }
    }
}

impl Drop for BuiltinPlayer {
    fn drop(&mut self) {
        self.stop_decoder_only();
    }
}

/// Parses `YUV4MPEG2 W1280 H536 F24000:1001 Ip A1:1 C420jpeg ...` header.
fn parse_y4m_header(line: &str) -> Option<(usize, usize, f64, bool)> {
    let trimmed = line.trim();
    if !trimmed.starts_with("YUV4MPEG2") {
        return None;
    }
    let mut w = 0usize;
    let mut h = 0usize;
    let mut fps = 24.0f64;
    let mut full_range = false;
    for tok in trimmed.split_whitespace().skip(1) {
        if let Some(val) = tok.strip_prefix('W') {
            w = val.parse().ok()?;
        } else if let Some(val) = tok.strip_prefix('H') {
            h = val.parse().ok()?;
        } else if let Some(val) = tok.strip_prefix('F') {
            if let Some((num, den)) = val.split_once(':') {
                let n: f64 = num.parse().unwrap_or(24.0);
                let d: f64 = den.parse().unwrap_or(1.0);
                if d > 0.0 && n > 0.0 {
                    fps = (n / d).clamp(5.0, 120.0);
                }
            }
        } else if let Some(val) = tok.strip_prefix('C') {
            if val.to_ascii_lowercase().contains("jpeg") {
                full_range = true;
            }
        }
    }
    if w >= 2 && h >= 2 && w % 2 == 0 && h % 2 == 0 {
        Some((w, h, fps, full_range))
    } else {
        None
    }
}

/// Reads the `FRAME...\n` delimiter preceding each raw YUV420P frame in a `yuv4mpegpipe` stream.
fn read_frame_marker<R: BufRead>(reader: &mut R) -> bool {
    let mut line = String::new();
    match reader.read_line(&mut line) {
        Ok(n) if n > 0 => line.starts_with("FRAME"),
        _ => false,
    }
}

fn format_decode_error(
    ffmpeg_path: &str,
    stderr: &str,
    exit_status: Option<std::process::ExitStatus>,
    io_err: &std::io::Error,
) -> String {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(sig) = exit_status.and_then(|s| s.signal()) {
            if sig == 11 {
                return format!(
                    "FFmpeg crashed (SIGSEGV) in {ffmpeg_path}. Static builds often crash on HLS/MPEG-TS streams — install distro packages with 'sudo apt install ffmpeg mpv' and restart Stream Any."
                );
            }
            return format!("FFmpeg terminated by signal {sig} ({ffmpeg_path}).");
        }
    }
    if !stderr.trim().is_empty() {
        let last = stderr.trim().lines().last().unwrap_or("decode error");
        let hint = if last.contains("429") {
            " — Server is rate-limiting requests (HTTP 429). Pick another server in Sources."
        } else if last.contains("403") {
            " — Server rejected access (HTTP 403). Try another server in Sources."
        } else if last.contains("404") || last.contains("410") {
            " — File expired or removed on this server. Try another server in Sources."
        } else if last.contains("5XX") || last.contains("500") || last.contains("502") || last.contains("503") {
            " — Upstream server error. Pick another server in Sources."
        } else {
            ""
        };
        return format!("Stream error: {last}{hint}");
    }
    if let Some(code) = exit_status.and_then(|s| s.code()) {
        return format!(
            "FFmpeg exited with code {code} ({io_err}). Try another stream, click External, or run 'sudo apt install ffmpeg mpv'."
        );
    }
    format!("Stream could not be decoded ({io_err}). Try another stream or External player.")
}

/// Extracts an embedded text subtitle track (`0:s:{sub_idx}`) into parsed WebVTT cues via FFmpeg.
pub fn extract_embedded_subtitle(
    source_url: &str,
    sub_rel_idx: usize,
) -> Result<Vec<SubtitleCue>, String> {
    let ffmpeg = find_ffmpeg().ok_or_else(|| "FFmpeg not installed".to_string())?;
    let mut cmd = Command::new(ffmpeg);
    hide_console_window(&mut cmd);
    cmd.args(["-hide_banner", "-loglevel", "error", "-nostdin"]);
    if source_url.starts_with("http://127.0.0.1:") {
        cmd.args(["-rw_timeout", "20000000"]);
    }
    let map_spec = format!("0:s:{sub_rel_idx}");
    cmd.args(["-i", source_url, "-map", &map_spec, "-f", "webvtt", "pipe:1"])
        .stdin(Stdio::null())
        .stderr(Stdio::piped());
    let out = cmd.output().map_err(|e| format!("Failed extracting subtitle: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let line = err.lines().last().unwrap_or("unsupported embedded subtitle codec");
        return Err(format!("Subtitle extraction failed: {line}"));
    }
    let raw = String::from_utf8_lossy(&out.stdout);
    let cues = parse_subtitle_cues(&raw);
    if cues.is_empty() {
        return Err("Embedded subtitle track contained no text cues (may be image-based PGS/VOB)".into());
    }
    Ok(cues)
}

fn parse_ffprobe_tracks(val: &serde_json::Value) -> ProbeMeta {
    let dur = val
        .get("format")
        .and_then(|f| f.get("duration"))
        .and_then(|d| {
            d.as_str()
                .and_then(|s| s.parse::<f64>().ok())
                .or_else(|| d.as_f64())
        })
        .filter(|d| d.is_finite() && *d > 1.0);
    let mut res = None;
    let mut audio_tracks = Vec::new();
    let mut sub_tracks = Vec::new();
    let mut a_idx = 0usize;
    let mut s_idx = 0usize;

    if let Some(arr) = val.get("streams").and_then(|s| s.as_array()) {
        for st in arr {
            let ctype = st.get("codec_type").and_then(|v| v.as_str()).unwrap_or("");
            let codec = st.get("codec_name").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let tags = st.get("tags");
            let lang = tags
                .and_then(|t| t.get("language").or_else(|| t.get("LANGUAGE")))
                .and_then(|v| v.as_str())
                .map(String::from);
            let title = tags
                .and_then(|t| t.get("title").or_else(|| t.get("TITLE")))
                .and_then(|v| v.as_str())
                .map(String::from);
            let is_default = st
                .get("disposition")
                .and_then(|d| d.get("default"))
                .and_then(|v| v.as_i64())
                .unwrap_or(0)
                == 1;
            match ctype {
                "video" if res.is_none() => {
                    if let (Some(w), Some(h)) = (
                        st.get("width").and_then(|v| v.as_u64()),
                        st.get("height").and_then(|v| v.as_u64()),
                    ) {
                        if w > 0 && h > 0 {
                            res = Some(format!("{w}×{h}"));
                        }
                    }
                }
                "audio" => {
                    let channels = st.get("channels").and_then(|v| v.as_u64()).map(|c| c as u32);
                    audio_tracks.push(EmbeddedTrack {
                        relative_index: a_idx,
                        codec,
                        lang,
                        title,
                        channels,
                        is_default,
                    });
                    a_idx += 1;
                }
                "subtitle" => {
                    sub_tracks.push(EmbeddedTrack {
                        relative_index: s_idx,
                        codec,
                        lang,
                        title,
                        channels: None,
                        is_default,
                    });
                    s_idx += 1;
                }
                _ => {}
            }
        }
    }
    (dur, res, audio_tracks, sub_tracks)
}

fn hide_console_window(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

fn scale_pcm_s16le(bytes: &mut [u8], vol: f32) {
    if (vol - 1.0).abs() <= 0.01 {
        return;
    }
    if vol <= 0.001 {
        bytes.fill(0);
        return;
    }
    for chunk in bytes.chunks_exact_mut(2) {
        let sample = i16::from_le_bytes([chunk[0], chunk[1]]) as f32;
        let scaled = (sample * vol).clamp(i16::MIN as f32, i16::MAX as f32) as i16;
        let out = scaled.to_le_bytes();
        chunk[0] = out[0];
        chunk[1] = out[1];
    }
}

/// Native Windows stereo PCM playback via `winmm.dll` (`waveOut`) — zero extra crates,
/// zero external audio binary, zero console window, works on Windows 7–11.
#[cfg(windows)]
fn run_winmm_audio_loop(
    mut pcm_in: std::net::TcpStream,
    stop_a: &Arc<AtomicBool>,
    vol_a: &Arc<AtomicU32>,
) {
    use core::ffi::c_void;

    type HWaveOut = *mut c_void;

    #[repr(C)]
    struct WaveFormatEx {
        w_format_tag: u16,
        n_channels: u16,
        n_samples_per_sec: u32,
        n_avg_bytes_per_sec: u32,
        n_block_align: u16,
        w_bits_per_sample: u16,
        cb_size: u16,
    }

    #[repr(C)]
    struct WaveHdr {
        lp_data: *mut u8,
        dw_buffer_length: u32,
        dw_bytes_recorded: u32,
        dw_user: usize,
        dw_flags: u32,
        dw_loops: u32,
        lp_next: *mut WaveHdr,
        reserved: usize,
    }

    #[link(name = "winmm")]
    unsafe extern "system" {
        fn waveOutOpen(
            phwo: *mut HWaveOut,
            u_device_id: u32,
            pwfx: *const WaveFormatEx,
            dw_callback: usize,
            dw_instance: usize,
            fdw_open: u32,
        ) -> u32;
        fn waveOutPrepareHeader(hwo: HWaveOut, pwh: *mut WaveHdr, cbwh: u32) -> u32;
        fn waveOutWrite(hwo: HWaveOut, pwh: *mut WaveHdr, cbwh: u32) -> u32;
        fn waveOutUnprepareHeader(hwo: HWaveOut, pwh: *mut WaveHdr, cbwh: u32) -> u32;
        fn waveOutReset(hwo: HWaveOut) -> u32;
        fn waveOutClose(hwo: HWaveOut) -> u32;
    }

    const WAVE_MAPPER: u32 = u32::MAX;
    const CALLBACK_NULL: u32 = 0;
    const WAVE_FORMAT_PCM: u16 = 1;
    const WHDR_DONE: u32 = 0x0000_0001;
    const NUM_BUFS: usize = 12;
    const BUF_SIZE: usize = 8192;

    let fmt = WaveFormatEx {
        w_format_tag: WAVE_FORMAT_PCM,
        n_channels: 2,
        n_samples_per_sec: 48_000,
        n_avg_bytes_per_sec: 48_000 * 2 * 2,
        n_block_align: 4,
        w_bits_per_sample: 16,
        cb_size: 0,
    };

    let mut hwo: HWaveOut = core::ptr::null_mut();
    let open_res = unsafe {
        waveOutOpen(
            &mut hwo,
            WAVE_MAPPER,
            &fmt,
            0,
            0,
            CALLBACK_NULL,
        )
    };
    if open_res != 0 || hwo.is_null() {
        return;
    }

    let mut buffers: Vec<Box<[u8; BUF_SIZE]>> = (0..NUM_BUFS)
        .map(|_| Box::new([0u8; BUF_SIZE]))
        .collect();
    let mut headers: Vec<Box<WaveHdr>> = (0..NUM_BUFS)
        .map(|i| {
            Box::new(WaveHdr {
                lp_data: buffers[i].as_mut_ptr(),
                dw_buffer_length: 0,
                dw_bytes_recorded: 0,
                dw_user: 0,
                dw_flags: 0,
                dw_loops: 0,
                lp_next: core::ptr::null_mut(),
                reserved: 0,
            })
        })
        .collect();
    let mut in_flight = [false; NUM_BUFS];
    let hdr_size = core::mem::size_of::<WaveHdr>() as u32;

    let mut idx = 0usize;
    let mut read_buf = [0u8; BUF_SIZE];
    let mut rem = [0u8; 4];
    let mut rem_len = 0usize;

    while !stop_a.load(Ordering::Relaxed) {
        let read_n = match pcm_in.read(&mut read_buf[rem_len..]) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        if rem_len > 0 {
            read_buf[..rem_len].copy_from_slice(&rem[..rem_len]);
        }
        let total = rem_len + read_n;
        let aligned = (total / 4) * 4;
        rem_len = total - aligned;
        if rem_len > 0 {
            rem[..rem_len].copy_from_slice(&read_buf[aligned..total]);
        }
        if aligned == 0 {
            continue;
        }

        // Wait until this ring slot finishes playback before reusing it.
        if in_flight[idx] {
            while !stop_a.load(Ordering::Relaxed) {
                let flags = unsafe { core::ptr::read_volatile(&headers[idx].dw_flags) };
                if (flags & WHDR_DONE) != 0 {
                    break;
                }
                thread::sleep(Duration::from_millis(4));
            }
            if stop_a.load(Ordering::Relaxed) {
                break;
            }
            unsafe {
                let _ = waveOutUnprepareHeader(hwo, headers[idx].as_mut(), hdr_size);
            }
            in_flight[idx] = false;
        }

        let vol = f32::from_bits(vol_a.load(Ordering::Relaxed)).clamp(0.0, 1.5);
        buffers[idx][..aligned].copy_from_slice(&read_buf[..aligned]);
        scale_pcm_s16le(&mut buffers[idx][..aligned], vol);

        headers[idx].lp_data = buffers[idx].as_mut_ptr();
        headers[idx].dw_buffer_length = aligned as u32;
        headers[idx].dw_flags = 0;

        let prep = unsafe { waveOutPrepareHeader(hwo, headers[idx].as_mut(), hdr_size) };
        if prep != 0 {
            break;
        }
        let wr = unsafe { waveOutWrite(hwo, headers[idx].as_mut(), hdr_size) };
        if wr != 0 {
            unsafe {
                let _ = waveOutUnprepareHeader(hwo, headers[idx].as_mut(), hdr_size);
            }
            break;
        }
        in_flight[idx] = true;
        idx = (idx + 1) % NUM_BUFS;
    }

    // Drain gently on clean EOF, or cut immediately on user stop/seek/pause.
    if !stop_a.load(Ordering::Relaxed) {
        let drain_deadline = Instant::now() + Duration::from_millis(650);
        while Instant::now() < drain_deadline && !stop_a.load(Ordering::Relaxed) {
            let all_done = (0..NUM_BUFS).all(|i| {
                !in_flight[i]
                    || (unsafe { core::ptr::read_volatile(&headers[i].dw_flags) } & WHDR_DONE) != 0
            });
            if all_done {
                break;
            }
            thread::sleep(Duration::from_millis(8));
        }
    }

    unsafe {
        let _ = waveOutReset(hwo);
        for i in 0..NUM_BUFS {
            if in_flight[i] {
                let _ = waveOutUnprepareHeader(hwo, headers[i].as_mut(), hdr_size);
            }
        }
        let _ = waveOutClose(hwo);
    }
}

fn detect_audio_sink() -> Option<&'static str> {
    #[cfg(target_os = "linux")]
    {
        if std::path::Path::new("/usr/bin/pw-cat").is_file() {
            return Some("pw-cat");
        }
        if std::path::Path::new("/usr/bin/aplay").is_file() {
            return Some("aplay");
        }
    }
    #[cfg(windows)]
    {
        return Some("winmm");
    }
    #[cfg(not(windows))]
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_y4m_headers_accurately() {
        let jpeg = "YUV4MPEG2 W1280 H536 F24000:1001 Ip A1:1 C420jpeg XYSCSS=420JPEG\n";
        let (w, h, fps, full) = parse_y4m_header(jpeg).expect("y4m jpeg");
        assert_eq!((w, h), (1280, 536));
        assert!((fps - 23.976).abs() < 0.05);
        assert!(full);

        let tv = "YUV4MPEG2 W1920 H1080 F30:1 Ip A1:1 C420mpeg2\n";
        let (w2, h2, fps2, full2) = parse_y4m_header(tv).expect("y4m tv");
        assert_eq!((w2, h2), (1920, 1080));
        assert!((fps2 - 30.0).abs() < 0.01);
        assert!(!full2);
    }

    #[test]
    fn reads_y4m_frame_markers() {
        let mut cursor = std::io::Cursor::new(b"FRAME\nabcdFRAME I123\nefgh".to_vec());
        assert!(read_frame_marker(&mut cursor));
        let mut tmp = [0u8; 4];
        cursor.read_exact(&mut tmp).unwrap();
        assert_eq!(&tmp, b"abcd");
        assert!(read_frame_marker(&mut cursor));
        cursor.read_exact(&mut tmp).unwrap();
        assert_eq!(&tmp, b"efgh");
        assert!(!read_frame_marker(&mut cursor));
    }

    #[test]
    fn parses_ffprobe_audio_and_subtitle_tracks() {
        let json: serde_json::Value = serde_json::from_str(
            r#"{
                "format": {"duration": "3600.5"},
                "streams": [
                    {"codec_type": "video", "codec_name": "hevc", "width": 1920, "height": 1080},
                    {"codec_type": "audio", "codec_name": "eac3", "channels": 6, "tags": {"language": "hin", "title": "Hindi DD+"}, "disposition": {"default": 1}},
                    {"codec_type": "audio", "codec_name": "aac", "channels": 2, "tags": {"language": "eng"}, "disposition": {"default": 0}},
                    {"codec_type": "subtitle", "codec_name": "subrip", "tags": {"language": "eng", "title": "English SDH"}, "disposition": {"default": 1}},
                    {"codec_type": "subtitle", "codec_name": "hdmv_pgs_subtitle", "tags": {"language": "eng"}, "disposition": {"default": 0}}
                ]
            }"#,
        )
        .unwrap();
        let (dur, res, audio, subs) = parse_ffprobe_tracks(&json);
        assert_eq!(dur, Some(3600.5));
        assert_eq!(res.as_deref(), Some("1920×1080"));
        assert_eq!(audio.len(), 2);
        assert_eq!(audio[0].relative_index, 0);
        assert!(audio[0].is_default);
        assert!(audio[0].display_label("Audio").contains("Hindi"));
        assert!(audio[0].display_label("Audio").contains("5.1"));
        assert_eq!(audio[1].relative_index, 1);
        assert_eq!(subs.len(), 2);
        assert!(subs[0].is_text_subtitle());
        assert!(!subs[1].is_text_subtitle());
    }
}
