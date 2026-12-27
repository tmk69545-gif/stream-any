use std::path::Path;
use std::process::{Command, Stdio};

use crate::models::{PlayerPreference, StreamLink};

#[derive(Debug, Clone)]
pub struct DetectedPlayers {
    pub ffmpeg: Option<String>,
    pub mpv: Option<String>,
    pub vlc: Option<String>,
    pub ffplay: Option<String>,
}

impl DetectedPlayers {
    pub fn detect() -> Self {
        Self {
            ffmpeg: find_ffmpeg(),
            mpv: find_executable(&["mpv"]),
            vlc: find_executable(&["vlc"]),
            ffplay: find_executable(&["ffplay"]),
        }
    }

    pub fn is_available(&self, pref: PlayerPreference, custom_path: &str) -> bool {
        match pref {
            PlayerPreference::Builtin => self.ffmpeg.is_some(),
            PlayerPreference::Auto => {
                self.mpv.is_some() || self.vlc.is_some() || self.ffplay.is_some() || self.ffmpeg.is_some()
            }
            PlayerPreference::Mpv => self.mpv.is_some(),
            PlayerPreference::Vlc => self.vlc.is_some(),
            PlayerPreference::Ffplay => self.ffplay.is_some(),
            PlayerPreference::Browser => true,
            PlayerPreference::Custom => !custom_path.trim().is_empty() && Path::new(custom_path.trim()).is_file(),
        }
    }

    pub fn summary(&self) -> String {
        let mut found = Vec::new();
        if self.ffmpeg.is_some() {
            found.push("ffmpeg (Built-in)");
        }
        if self.mpv.is_some() {
            found.push("mpv");
        }
        if self.vlc.is_some() {
            found.push("vlc");
        }
        if self.ffplay.is_some() {
            found.push("ffplay");
        }
        if found.is_empty() {
            "None detected (install ffmpeg, mpv, or VLC)".to_string()
        } else {
            format!("Detected: {}", found.join(" • "))
        }
    }
}

pub fn find_ffprobe() -> Option<String> {
    if let Some(p) = find_bundled_beside_exe("ffprobe") {
        return Some(p);
    }
    #[cfg(target_os = "linux")]
    {
        for full in ["/usr/bin/ffprobe", "/usr/local/bin/ffprobe"] {
            if Path::new(full).is_file() {
                return Some(full.to_string());
            }
        }
    }
    if let Some(p) = find_executable(&["ffprobe"]) {
        return Some(p);
    }
    #[cfg(target_os = "linux")]
    {
        if let Some(home) = dirs::home_dir() {
            let local = home.join(".local/bin/ffprobe");
            if local.is_file() {
                return Some(local.to_string_lossy().into_owned());
            }
        }
    }
    #[cfg(windows)]
    {
        for full in [
            r"C:\ffmpeg\bin\ffprobe.exe",
            r"C:\Program Files\ffmpeg\bin\ffprobe.exe",
        ] {
            if Path::new(full).is_file() {
                return Some(full.to_string());
            }
        }
    }
    None
}

pub fn find_ffmpeg() -> Option<String> {
    if let Some(p) = find_bundled_beside_exe("ffmpeg") {
        return Some(p);
    }
    #[cfg(target_os = "linux")]
    {
        // Prefer distro-packaged ffmpeg over static ~/.local/bin builds (some static builds SIGSEGV on HLS/MPEG-TS).
        for full in ["/usr/bin/ffmpeg", "/usr/local/bin/ffmpeg"] {
            if Path::new(full).is_file() {
                return Some(full.to_string());
            }
        }
    }
    if let Some(p) = find_executable(&["ffmpeg"]) {
        return Some(p);
    }
    #[cfg(target_os = "linux")]
    {
        if let Some(home) = dirs::home_dir() {
            let local = home.join(".local/bin/ffmpeg");
            if local.is_file() {
                return Some(local.to_string_lossy().into_owned());
            }
        }
        if Path::new("/snap/bin/ffmpeg").is_file() {
            return Some("/snap/bin/ffmpeg".to_string());
        }
    }
    #[cfg(windows)]
    {
        for full in [
            r"C:\ffmpeg\bin\ffmpeg.exe",
            r"C:\Program Files\ffmpeg\bin\ffmpeg.exe",
        ] {
            if Path::new(full).is_file() {
                return Some(full.to_string());
            }
        }
    }
    None
}

fn find_bundled_beside_exe(base: &str) -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let name = if cfg!(windows) {
        format!("{base}.exe")
    } else {
        base.to_string()
    };
    for cand in [
        dir.join(&name),
        dir.join("bin").join(&name),
        dir.join("ffmpeg").join("bin").join(&name),
    ] {
        if cand.is_file() {
            return Some(cand.to_string_lossy().into_owned());
        }
    }
    None
}

fn find_executable(candidates: &[&str]) -> Option<String> {
    for cand in candidates {
        if let Some(p) = find_bundled_beside_exe(cand) {
            return Some(p);
        }
    }
    let path_var = std::env::var_os("PATH").unwrap_or_default();
    let exts: &[&str] = if cfg!(windows) {
        &[".exe", ".cmd", ".bat", ""]
    } else {
        &[""]
    };

    for dir in std::env::split_paths(&path_var) {
        for cand in candidates {
            for ext in exts {
                let p = dir.join(format!("{cand}{ext}"));
                if p.is_file() {
                    return Some(p.to_string_lossy().into_owned());
                }
            }
        }
    }

    #[cfg(target_os = "linux")]
    {
        if let Some(home) = dirs::home_dir() {
            for cand in candidates {
                let p = home.join(".local/bin").join(cand);
                if p.is_file() {
                    return Some(p.to_string_lossy().into_owned());
                }
            }
        }
        let well_known = [
            ("vlc", "/snap/bin/vlc"),
            ("vlc", "/usr/bin/vlc"),
            ("mpv", "/usr/bin/mpv"),
            ("ffplay", "/usr/bin/ffplay"),
        ];
        for (name, full) in well_known {
            if candidates.contains(&name) && Path::new(full).is_file() {
                return Some(full.to_string());
            }
        }
    }

    #[cfg(windows)]
    {
        let well_known = [
            ("mpv", r"C:\Program Files\mpv\mpv.exe"),
            ("vlc", r"C:\Program Files\VideoLAN\VLC\vlc.exe"),
            ("vlc", r"C:\Program Files (x86)\VideoLAN\VLC\vlc.exe"),
            ("ffplay", r"C:\ffmpeg\bin\ffplay.exe"),
        ];
        for (name, full) in well_known {
            if candidates.contains(&name) && Path::new(full).is_file() {
                return Some(full.to_string());
            }
        }
    }

    None
}

pub fn launch_external_stream(
    link: &StreamLink,
    pref: PlayerPreference,
    custom_path: &str,
    detected: &DetectedPlayers,
) -> Result<String, String> {
    let url = link.url.trim();
    if url.is_empty() {
        return Err("Stream URL is empty".to_string());
    }

    let resolved = match pref {
        PlayerPreference::Builtin | PlayerPreference::Auto => {
            if let Some(p) = &detected.mpv {
                ("mpv", p.as_str())
            } else if let Some(p) = &detected.vlc {
                ("vlc", p.as_str())
            } else if let Some(p) = &detected.ffplay {
                ("ffplay", p.as_str())
            } else {
                ("browser", "")
            }
        }
        PlayerPreference::Mpv => {
            if let Some(p) = &detected.mpv {
                ("mpv", p.as_str())
            } else {
                return Err("mpv is not installed. Run 'sudo apt install mpv', or switch to Built-in FFmpeg / VLC / Browser.".to_string());
            }
        }
        PlayerPreference::Vlc => {
            if let Some(p) = &detected.vlc {
                ("vlc", p.as_str())
            } else {
                return Err("VLC is not installed. Run 'sudo apt install vlc', or switch to Built-in FFmpeg / mpv / Browser.".to_string());
            }
        }
        PlayerPreference::Ffplay => {
            if let Some(p) = &detected.ffplay {
                ("ffplay", p.as_str())
            } else {
                return Err("ffplay is not installed. Run 'sudo apt install ffmpeg', or switch to Built-in FFmpeg / Browser.".to_string());
            }
        }
        PlayerPreference::Browser => ("browser", ""),
        PlayerPreference::Custom => {
            let trimmed = custom_path.trim();
            if trimmed.is_empty() {
                return Err("Custom player path is empty in Settings → Player.".to_string());
            }
            ("custom", trimmed)
        }
    };

    if resolved.0 == "browser" {
        open::that(url).map_err(|e| format!("Failed to open URL in system handler: {e}"))?;
        return Ok("Opened in system default handler".to_string());
    }

    let default_ua = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36";
    let effective_ua = link
        .user_agent
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            link.headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("user-agent"))
                .map(|(_, v)| v.as_str())
        })
        .unwrap_or(default_ua);
    let effective_ref = link
        .referer
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            link.headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("referer"))
                .map(|(_, v)| v.as_str())
        });

    let mut cmd = Command::new(resolved.1);
    match resolved.0 {
        "mpv" => {
            cmd.arg(format!("--force-media-title={}", link.title));
            cmd.arg("--hwdec=auto-safe");
            cmd.arg(format!("--user-agent={effective_ua}"));
            if let Some(r) = effective_ref {
                cmd.arg(format!("--referrer={r}"));
            }
            for (k, v) in &link.headers {
                let kl = k.to_ascii_lowercase();
                if matches!(kl.as_str(), "host" | "connection" | "range" | "content-length" | "user-agent" | "referer") {
                    continue;
                }
                if !v.trim().is_empty() {
                    cmd.arg(format!("--http-header-fields-append={}: {}", k.trim(), v.trim()));
                }
            }
            cmd.arg(url);
        }
        "vlc" => {
            cmd.arg(format!("--meta-title={}", link.title));
            cmd.arg(":network-caching=1500");
            cmd.arg(":http-reconnect");
            cmd.arg(format!(":http-user-agent={effective_ua}"));
            if let Some(r) = effective_ref {
                cmd.arg(format!(":http-referrer={r}"));
            }
            cmd.arg(url);
        }
        "ffplay" => {
            cmd.arg("-window_title").arg(&link.title);
            let mut headers = String::new();
            headers.push_str(&format!("User-Agent: {effective_ua}\r\n"));
            if let Some(r) = effective_ref {
                headers.push_str(&format!("Referer: {r}\r\n"));
            }
            for (k, v) in &link.headers {
                let kl = k.to_ascii_lowercase();
                if matches!(kl.as_str(), "host" | "connection" | "range" | "content-length" | "user-agent" | "referer") {
                    continue;
                }
                if !v.trim().is_empty() {
                    headers.push_str(&format!("{}: {}\r\n", k.trim(), v.trim()));
                }
            }
            if !headers.is_empty() {
                cmd.arg("-headers").arg(headers);
            }
            cmd.arg(url);
        }
        _ => {
            cmd.arg(url);
        }
    }

    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Failed to launch {}: {e}", resolved.1))?;

    let snap_note = if resolved.0 == "vlc" && resolved.1.contains("/snap/") {
        " (Snap VLC note: sandboxed VLC may fail on some hosts/custom headers — Built-in or mpv recommended)"
    } else {
        ""
    };
    Ok(format!("Playing in {}{snap_note}", resolved.0))
}
