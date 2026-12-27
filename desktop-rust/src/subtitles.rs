use std::io::Read;
use std::time::Duration;

use crate::stream_proxy::sanitize_upstream_url;

const MAX_SUBTITLE_BYTES: usize = 4 * 1024 * 1024;
const DEFAULT_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/149.0.0.0 Safari/537.36";

#[derive(Debug, Clone, PartialEq)]
pub struct SubtitleCue {
    pub start_secs: f64,
    pub end_secs: f64,
    pub text: String,
}

/// Downloads an external SRT/WebVTT/ASS subtitle track safely and parses cues.
pub fn fetch_external_subtitle(
    url: &str,
    headers: &[(String, String)],
    referer: Option<&str>,
) -> Result<Vec<SubtitleCue>, String> {
    let safe_url = sanitize_upstream_url(url.trim());
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_resolve(Some(Duration::from_secs(10)))
        .timeout_connect(Some(Duration::from_secs(12)))
        .timeout_recv_response(Some(Duration::from_secs(20)))
        .timeout_per_read(Some(Duration::from_secs(15)))
        .http_status_as_error(false)
        .user_agent(
            headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("user-agent"))
                .map(|(_, v)| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(DEFAULT_UA),
        )
        .build()
        .into();

    let mut req = agent.get(&safe_url).header("Accept", "*/*");
    let mut sent_ref = false;
    for (k, v) in headers {
        let kl = k.to_ascii_lowercase();
        if matches!(kl.as_str(), "host" | "connection" | "accept-encoding" | "user-agent") {
            continue;
        }
        if kl == "referer" {
            sent_ref = true;
        }
        if !v.trim().is_empty() {
            req = req.header(k, v.trim());
        }
    }
    if !sent_ref {
        if let Some(r) = referer.filter(|s| !s.trim().is_empty()) {
            req = req.header("Referer", r.trim());
        }
    }

    let resp = req.call().map_err(|e| format!("Subtitle fetch error: {e}"))?;
    let status = resp.status().as_u16();
    if status >= 400 {
        return Err(format!("Subtitle HTTP {status}"));
    }

    let mut reader = resp.into_body().into_reader();
    let mut bytes = Vec::new();
    let mut buf = [0u8; 8192];
    while bytes.len() < MAX_SUBTITLE_BYTES {
        match reader.read(&mut buf) {
            Ok(0) => break,
            Err(e) => return Err(format!("Subtitle read error: {e}")),
            Ok(n) => {
                let take = n.min(MAX_SUBTITLE_BYTES - bytes.len());
                bytes.extend_from_slice(&buf[..take]);
            }
        }
    }

    let raw = String::from_utf8_lossy(&bytes);
    let cues = parse_subtitle_cues(&raw);
    if cues.is_empty() {
        return Err("Subtitle file contained no playable cues".to_string());
    }
    Ok(cues)
}

/// Parses WebVTT (`.vtt`), SubRip (`.srt`), or SubStation Alpha (`.ass`/`.ssa`) cues.
pub fn parse_subtitle_cues(raw: &str) -> Vec<SubtitleCue> {
    let cleaned = raw.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n");
    if cleaned.contains("[Events]") && cleaned.contains("Dialogue:") {
        return parse_ass_cues(&cleaned);
    }

    let mut cues = Vec::new();
    for block in cleaned.split("\n\n") {
        let lines: Vec<&str> = block.lines().map(str::trim_end).collect();
        if lines.is_empty() {
            continue;
        }
        let header_idx = lines
            .iter()
            .position(|l| l.contains("-->"));
        let Some(idx) = header_idx else {
            continue;
        };
        let timing_line = lines[idx];
        let Some((start_raw, end_rest)) = timing_line.split_once("-->") else {
            continue;
        };
        let end_raw = end_rest.split_whitespace().next().unwrap_or("");
        let (Some(start_secs), Some(end_secs)) =
            (parse_timestamp(start_raw.trim()), parse_timestamp(end_raw.trim()))
        else {
            continue;
        };
        if end_secs <= start_secs {
            continue;
        }
        let body = lines[idx + 1..].join("\n");
        let text = clean_cue_text(&body);
        if !text.is_empty() {
            cues.push(SubtitleCue {
                start_secs,
                end_secs,
                text,
            });
        }
    }
    cues.sort_by(|a, b| a.start_secs.partial_cmp(&b.start_secs).unwrap_or(std::cmp::Ordering::Equal));
    cues
}

fn parse_ass_cues(raw: &str) -> Vec<SubtitleCue> {
    let mut cues = Vec::new();
    let mut in_events = false;
    let mut start_col = 1usize;
    let mut end_col = 2usize;
    let mut text_col = 9usize;
    let mut col_count = 10usize;

    for line in raw.lines() {
        let t = line.trim();
        if t.starts_with('[') && t.ends_with(']') {
            in_events = t.eq_ignore_ascii_case("[Events]");
            continue;
        }
        if !in_events {
            continue;
        }
        if let Some(fmt) = t.strip_prefix("Format:") {
            let cols: Vec<&str> = fmt.split(',').map(|s| s.trim()).collect();
            col_count = cols.len().max(1);
            if let Some(i) = cols.iter().position(|c| c.eq_ignore_ascii_case("Start")) {
                start_col = i;
            }
            if let Some(i) = cols.iter().position(|c| c.eq_ignore_ascii_case("End")) {
                end_col = i;
            }
            if let Some(i) = cols.iter().position(|c| c.eq_ignore_ascii_case("Text")) {
                text_col = i;
            }
            continue;
        }
        if let Some(payload) = t.strip_prefix("Dialogue:") {
            let parts: Vec<&str> = payload.splitn(col_count, ',').collect();
            if parts.len() <= text_col.max(start_col).max(end_col) {
                continue;
            }
            let (Some(start_secs), Some(end_secs)) =
                (parse_timestamp(parts[start_col].trim()), parse_timestamp(parts[end_col].trim()))
            else {
                continue;
            };
            if end_secs <= start_secs {
                continue;
            }
            let text = clean_cue_text(parts[text_col]);
            if !text.is_empty() {
                cues.push(SubtitleCue {
                    start_secs,
                    end_secs,
                    text,
                });
            }
        }
    }
    cues.sort_by(|a, b| a.start_secs.partial_cmp(&b.start_secs).unwrap_or(std::cmp::Ordering::Equal));
    cues
}

fn parse_timestamp(raw: &str) -> Option<f64> {
    let norm = raw.replace(',', ".");
    let parts: Vec<&str> = norm.split(':').collect();
    match parts.len() {
        3 => {
            let h: f64 = parts[0].parse().ok()?;
            let m: f64 = parts[1].parse().ok()?;
            let s: f64 = parts[2].parse().ok()?;
            Some(h * 3600.0 + m * 60.0 + s)
        }
        2 => {
            let m: f64 = parts[0].parse().ok()?;
            let s: f64 = parts[1].parse().ok()?;
            Some(m * 60.0 + s)
        }
        _ => None,
    }
}

fn clean_cue_text(raw: &str) -> String {
    let norm = raw
        .replace("\\N", "\n")
        .replace("\\n", "\n")
        .replace("\\h", " ");
    let mut out = String::with_capacity(norm.len());
    let mut in_angle = false;
    let mut in_brace = false;
    for ch in norm.chars() {
        match ch {
            '<' => in_angle = true,
            '>' => in_angle = false,
            '{' => in_brace = true,
            '}' => in_brace = false,
            _ if !in_angle && !in_brace => out.push(ch),
            _ => {}
        }
    }
    let decoded = out
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ");
    decoded
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Returns the combined visible cue text for `pos_secs` (with optional sync offset).
pub fn active_cue_text(cues: &[SubtitleCue], pos_secs: f64) -> Option<String> {
    if cues.is_empty() || !pos_secs.is_finite() {
        return None;
    }
    // Cues are sorted by start_secs; stop scanning once cue.start > pos_secs.
    let mut lines: Vec<&str> = Vec::new();
    for cue in cues {
        if cue.start_secs > pos_secs {
            break;
        }
        if cue.end_secs >= pos_secs {
            lines.push(&cue.text);
        }
    }
    if lines.is_empty() {
        None
    } else {
        Some(lines.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_srt_and_strips_tags() {
        let srt = "\u{feff}1\r\n00:00:01,500 --> 00:00:04,250\r\n<i>Hello &amp; welcome</i>\r\nSecond line\r\n\r\n2\r\n00:00:05,000 --> 00:00:07,000\r\n{\\an8}Top text\r\n";
        let cues = parse_subtitle_cues(srt);
        assert_eq!(cues.len(), 2);
        assert_eq!(cues[0].text, "Hello & welcome\nSecond line");
        assert_eq!(active_cue_text(&cues, 2.0).as_deref(), Some("Hello & welcome\nSecond line"));
        assert_eq!(active_cue_text(&cues, 4.8), None);
        assert_eq!(active_cue_text(&cues, 5.5).as_deref(), Some("Top text"));
    }

    #[test]
    fn parses_webvtt_with_short_timestamps_and_settings() {
        let vtt = "WEBVTT\n\n01:02.500 --> 01:05.000 align:start position:10%\n<v Speaker>Line <b>one</b>\n";
        let cues = parse_subtitle_cues(vtt);
        assert_eq!(cues.len(), 1);
        assert!((cues[0].start_secs - 62.5).abs() < 0.001);
        assert_eq!(cues[0].text, "Line one");
    }

    #[test]
    fn parses_ass_dialogue_events() {
        let ass = "[Script Info]\nTitle: Test\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:10.00,0:00:12.50,Default,,0,0,0,,{\\i1}First\\NSecond\n";
        let cues = parse_subtitle_cues(ass);
        assert_eq!(cues.len(), 1);
        assert!((cues[0].start_secs - 10.0).abs() < 0.001);
        assert_eq!(cues[0].text, "First\nSecond");
    }
}
