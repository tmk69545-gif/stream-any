use std::path::Path;
use std::process::{Command, Stdio};

use crate::models::{PlayerPreference, StreamLink};

#[derive(Debug, Clone)]
pub struct DetectedPlayers {
    pub mpv: Option<String>,
    pub vlc: Option<String>,
    pub ffplay: Option<String>,
}

impl DetectedPlayers {
    pub fn detect() -> Self {
        Self {
            mpv: find_executable(&["mpv"]),
            vlc: find_executable(&["vlc"]),
            ffplay: find_executable(&["ffplay"]),
        }
    }

    pub fn summary(&self) -> String {
        let mut found = Vec::new();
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
            "None detected (will fall back to browser/system handler)".to_string()
        } else {
            format!("Detected: {}", found.join(", "))
        }
    }
}

fn find_executable(candidates: &[&str]) -> Option<String> {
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

    #[cfg(windows)]
    {
        let well_known = [
            ("mpv", r"C:\Program Files\mpv\mpv.exe"),
            ("vlc", r"C:\Program Files\VideoLAN\VLC\vlc.exe"),
            ("vlc", r"C:\Program Files (x86)\VideoLAN\VLC\vlc.exe"),
        ];
        for (name, full) in well_known {
            if candidates.contains(&name) && Path::new(full).is_file() {
                return Some(full.to_string());
            }
        }
    }

    #[cfg(target_os = "linux")]
    {
        let well_known = [
            ("vlc", "/snap/bin/vlc"),
            ("mpv", "/usr/bin/mpv"),
            ("ffplay", "/usr/bin/ffplay"),
        ];
        for (name, full) in well_known {
            if candidates.contains(&name) && Path::new(full).is_file() {
                return Some(full.to_string());
            }
        }
    }

    None
}

pub fn launch_stream(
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
        PlayerPreference::Auto => {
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
        PlayerPreference::Mpv => (
            "mpv",
            detected.mpv.as_deref().unwrap_or("mpv"),
        ),
        PlayerPreference::Vlc => (
            "vlc",
            detected.vlc.as_deref().unwrap_or("vlc"),
        ),
        PlayerPreference::Ffplay => (
            "ffplay",
            detected.ffplay.as_deref().unwrap_or("ffplay"),
        ),
        PlayerPreference::Browser => ("browser", ""),
        PlayerPreference::Custom => {
            let trimmed = custom_path.trim();
            if trimmed.is_empty() {
                return Err("Custom player path is empty in Settings.".to_string());
            }
            ("custom", trimmed)
        }
    };

    if resolved.0 == "browser" {
        open::that(url).map_err(|e| format!("Failed to open URL in system handler: {e}"))?;
        return Ok("Opened in system default handler".to_string());
    }

    let mut cmd = Command::new(resolved.1);
    match resolved.0 {
        "mpv" => {
            cmd.arg(format!("--force-media-title={}", link.title));
            cmd.arg("--hwdec=auto-safe");
            if let Some(r) = &link.referer {
                if !r.is_empty() {
                    cmd.arg(format!("--referrer={r}"));
                }
            }
            if let Some(ua) = &link.user_agent {
                if !ua.is_empty() {
                    cmd.arg(format!("--user-agent={ua}"));
                }
            }
            cmd.arg(url);
        }
        "vlc" => {
            cmd.arg(format!("--meta-title={}", link.title));
            if let Some(r) = &link.referer {
                if !r.is_empty() {
                    cmd.arg(format!(":http-referrer={r}"));
                }
            }
            if let Some(ua) = &link.user_agent {
                if !ua.is_empty() {
                    cmd.arg(format!(":http-user-agent={ua}"));
                }
            }
            cmd.arg(url);
        }
        "ffplay" => {
            cmd.arg("-window_title").arg(&link.title);
            let mut headers = String::new();
            if let Some(r) = &link.referer {
                if !r.is_empty() {
                    headers.push_str(&format!("Referer: {r}\r\n"));
                }
            }
            if let Some(ua) = &link.user_agent {
                if !ua.is_empty() {
                    headers.push_str(&format!("User-Agent: {ua}\r\n"));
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

    Ok(format!("Playing in {}", resolved.0))
}
