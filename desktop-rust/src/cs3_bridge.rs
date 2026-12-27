use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::models::{ActorInfo, EpisodeItem, MediaItem, MediaKind, SeasonInfo, StreamLink, SubtitleTrack, infer_media_kind};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Cs3MainPage {
    pub name: String,
    pub data: String,
    pub horizontal_images: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Cs3ProviderInfo {
    pub name: String,
    pub main_url: String,
    pub lang: String,
    #[allow(dead_code)]
    pub has_main_page: bool,
    pub supported_types: Vec<String>,
    #[serde(default)]
    pub main_pages: Vec<Cs3MainPage>,
}

#[derive(Debug, Clone)]
pub struct Cs3HomeSection {
    pub name: String,
    pub data: String,
    pub items: Vec<MediaItem>,
    pub has_next: bool,
    pub page: u32,
}

#[derive(Debug, Clone)]
pub struct Cs3LoadResult {
    pub name: String,
    #[allow(dead_code)]
    pub plugin_class: String,
    pub providers: Vec<String>,
}

pub struct Cs3DetailResult {
    pub description: Option<String>,
    pub backdrop_url: Option<String>,
    pub runtime: Option<String>,
    pub year: Option<String>,
    pub rating: Option<String>,
    pub show_status: Option<String>,
    pub content_rating: Option<String>,
    pub coming_soon: bool,
    pub tags: Vec<String>,
    pub seasons: Vec<SeasonInfo>,
    pub actors: Vec<ActorInfo>,
    pub recommendations: Vec<MediaItem>,
    pub episodes: Vec<EpisodeItem>,
    pub streams: Vec<StreamLink>,
    pub subtitles: Vec<SubtitleTrack>,
    pub error: Option<String>,
    #[allow(dead_code)]
    pub movie_data: Option<(String, String)>,
}

#[derive(Clone)]
pub struct Cs3Bridge {
    inner: Arc<Mutex<BridgeState>>,
}

struct BridgeState {
    child: Option<Child>,
    base_url: Option<String>,
    last_error: Option<String>,
    dns_mode: String,
}

impl Default for Cs3Bridge {
    fn default() -> Self {
        Self::new()
    }
}

impl Cs3Bridge {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(BridgeState {
                child: None,
                base_url: None,
                last_error: None,
                dns_mode: "system".to_string(),
            })),
        }
    }

    pub fn set_dns(&self, mode: &str) -> Result<String, String> {
        let norm = mode.trim().to_ascii_lowercase();
        let base = {
            let mut st = self.inner.lock().map_err(|_| "Bridge lock poisoned".to_string())?;
            st.dns_mode = norm.clone();
            st.base_url.clone()
        };
        let Some(base) = base else {
            return Ok(norm);
        };
        let body = serde_json::to_string(&json!({ "dns": norm })).map_err(|e| e.to_string())?;
        let text = Self::agent()
            .post(&format!("{base}/config"))
            .header("Content-Type", "application/json")
            .send(body.as_bytes())
            .map_err(|e| format!("cs3-host config failed: {e}"))?
            .into_body()
            .read_to_string()
            .map_err(|e| format!("cs3-host config read error: {e}"))?;
        let val: Value = serde_json::from_str(&text).map_err(|e| format!("Invalid host JSON: {e}"))?;
        if val.get("ok").and_then(Value::as_bool) != Some(true) {
            return Err(val
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("Failed updating DNS config")
                .to_string());
        }
        Ok(val
            .get("dns")
            .and_then(Value::as_str)
            .unwrap_or(&norm)
            .to_string())
    }

    pub fn is_available() -> bool {
        find_java().is_some() && find_host_jar().is_some()
    }

    pub fn status_label(&self) -> String {
        if let Ok(g) = self.inner.lock() {
            if let Some(url) = &g.base_url {
                return format!("Running ({url})");
            }
            if let Some(err) = &g.last_error {
                return format!("Error: {err}");
            }
        }
        match (find_java(), find_host_jar()) {
            (Some(_), Some(_)) => "Ready (starts on demand)".to_string(),
            (None, _) => "Java runtime missing (bundle jre or install openjdk)".to_string(),
            (_, None) => "cs3-host-all.jar missing".to_string(),
        }
    }

    pub fn ensure_started(&self) -> Result<String, String> {
        let mut st = self.inner.lock().map_err(|_| "Bridge lock poisoned".to_string())?;
        if let Some(url) = st.base_url.clone() {
            if let Some(child) = &mut st.child {
                if let Ok(None) = child.try_wait() {
                    return Ok(url);
                }
            }
            st.base_url = None;
            st.child = None;
        }

        let java = find_java()
            .ok_or_else(|| "Java runtime not found (install OpenJDK 17+ or bundle jre/ next to the binary).".to_string())?;
        let jar = find_host_jar()
            .ok_or_else(|| "cs3-host-all.jar not found next to the binary.".to_string())?;
        let data_dir = dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("stream-any")
            .join("cs3-host");
        let _ = std::fs::create_dir_all(&data_dir);

        let log_path = data_dir.join("cs3-host-stderr.log");
        let stderr_cfg = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)
            .map(Stdio::from)
            .unwrap_or_else(|_| Stdio::null());

        let mut cmd = Command::new(&java);
        cmd.args([
            "-Xmx256m",
            "-XX:+UseSerialGC",
            "-jar",
        ])
        .arg(&jar)
        .arg("--port=0")
        .arg(format!("--data-dir={}", data_dir.to_string_lossy()))
        .arg(format!("--dns={}", st.dns_mode))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(stderr_cfg);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                let msg = format!("Failed starting cs3-host: {e}");
                st.last_error = Some(msg.clone());
                return Err(msg);
            }
        };

        let Some(stdout) = child.stdout.take() else {
            let _ = child.kill();
            let msg = "cs3-host stdout unavailable".to_string();
            st.last_error = Some(msg.clone());
            return Err(msg);
        };

        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        let read_res = reader.read_line(&mut line);
        let port = match read_res {
            Ok(n) if n > 0 => line
                .trim()
                .strip_prefix("READY port=")
                .and_then(|p| p.parse::<u16>().ok()),
            _ => None,
        };

        let Some(port) = port else {
            let _ = child.kill();
            let _ = child.wait();
            let msg = format!("cs3-host failed startup (got: {:?})", line.trim());
            st.last_error = Some(msg.clone());
            return Err(msg);
        };

        // Drain remaining stdout into cs3-host-stdout.log so JVM println()/Log never blocks the 64 KB pipe buffer.
        let out_log_path = data_dir.join("cs3-host-stdout.log");
        let _ = std::thread::Builder::new()
            .name("cs3-host-stdout-drain".into())
            .stack_size(256 * 1024)
            .spawn(move || {
                use std::io::Write;
                let mut log_file = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(out_log_path)
                    .ok();
                let mut buf = String::new();
                while let Ok(n) = reader.read_line(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    if let Some(f) = &mut log_file {
                        let _ = f.write_all(buf.as_bytes());
                    }
                    buf.clear();
                }
            });

        let url = format!("http://127.0.0.1:{port}");
        st.child = Some(child);
        st.base_url = Some(url.clone());
        st.last_error = None;
        Ok(url)
    }

    fn agent() -> ureq::Agent {
        ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(60)))
            .http_status_as_error(false)
            .build()
            .into()
    }

    pub fn load_plugin(&self, cs3_path: &str) -> Result<Cs3LoadResult, String> {
        let base = self.ensure_started()?;
        let body = serde_json::to_string(&json!({ "path": cs3_path }))
            .map_err(|e| e.to_string())?;
        let text = Self::agent()
            .post(&format!("{base}/plugins/load"))
            .header("Content-Type", "application/json")
            .send(body.as_bytes())
            .map_err(|e| format!("cs3-host load failed: {e}"))?
            .into_body()
            .read_to_string()
            .map_err(|e| format!("cs3-host read error: {e}"))?;
        let val: Value = serde_json::from_str(&text).map_err(|e| format!("Invalid host JSON: {e}"))?;
        if val.get("ok").and_then(Value::as_bool) != Some(true) {
            return Err(val
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("Unknown plugin load error")
                .to_string());
        }
        let providers = val
            .get("providers")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect())
            .unwrap_or_default();
        Ok(Cs3LoadResult {
            name: val.get("name").and_then(Value::as_str).unwrap_or("Plugin").into(),
            plugin_class: val
                .get("pluginClassName")
                .and_then(Value::as_str)
                .unwrap_or("")
                .into(),
            providers,
        })
    }

    pub fn list_providers(&self) -> Result<Vec<Cs3ProviderInfo>, String> {
        let base = {
            let st = self.inner.lock().map_err(|_| "Lock poisoned".to_string())?;
            st.base_url.clone()
        };
        let Some(base) = base else {
            return Ok(Vec::new());
        };
        let text = Self::agent()
            .get(&format!("{base}/providers"))
            .call()
            .map_err(|e| format!("Provider query failed: {e}"))?
            .into_body()
            .read_to_string()
            .map_err(|e| e.to_string())?;
        let val: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let arr = val
            .get("providers")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        Ok(arr
            .into_iter()
            .filter_map(|p| {
                let main_pages = p
                    .get("mainPages")
                    .and_then(Value::as_array)
                    .map(|pages| {
                        pages
                            .iter()
                            .filter_map(|mp| {
                                let name = mp.get("name").and_then(Value::as_str)?.trim().to_string();
                                let data = mp.get("data").and_then(Value::as_str).unwrap_or("").trim().to_string();
                                if name.is_empty() && data.is_empty() {
                                    return None;
                                }
                                Some(Cs3MainPage {
                                    name: if name.is_empty() { "Home".into() } else { name },
                                    data,
                                    horizontal_images: mp
                                        .get("horizontalImages")
                                        .and_then(Value::as_bool)
                                        .unwrap_or(false),
                                })
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                Some(Cs3ProviderInfo {
                    name: p.get("name")?.as_str()?.into(),
                    main_url: p.get("mainUrl").and_then(Value::as_str).unwrap_or("").into(),
                    lang: p.get("lang").and_then(Value::as_str).unwrap_or("en").into(),
                    has_main_page: p.get("hasMainPage").and_then(Value::as_bool).unwrap_or(false),
                    supported_types: p
                        .get("supportedTypes")
                        .and_then(Value::as_array)
                        .map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect())
                        .unwrap_or_default(),
                    main_pages,
                })
            })
            .collect())
    }

    pub fn get_home(&self, provider: &str) -> Result<Vec<MediaItem>, String> {
        let sec = self.get_home_section(provider, "", "", 1)?;
        Ok(sec.items)
    }

    pub fn get_home_section(
        &self,
        provider: &str,
        section_data: &str,
        section_name: &str,
        page: u32,
    ) -> Result<Cs3HomeSection, String> {
        let base = self.ensure_started()?;
        let page = page.max(1);
        let mut url = format!("{base}/home?provider={}&page={page}", url_encode(provider));
        if !section_data.is_empty() {
            url.push_str(&format!("&section={}", url_encode(section_data)));
        }
        let text = Self::agent()
            .get(&url)
            .call()
            .map_err(|e| format!("Plugin home failed: {e}"))?
            .into_body()
            .read_to_string()
            .map_err(|e| e.to_string())?;
        let val: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        if val.get("ok").and_then(Value::as_bool) == Some(false) {
            return Err(val
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("Provider home error")
                .to_string());
        }
        let has_next = val.get("hasNext").and_then(Value::as_bool).unwrap_or(false);
        let mut out = Vec::new();
        let mut resolved_name = section_name.to_string();
        if let Some(sections) = val.get("sections").and_then(Value::as_array) {
            for sec in sections {
                let sec_name = sec.get("name").and_then(Value::as_str).unwrap_or("");
                if resolved_name.is_empty() && !sec_name.is_empty() {
                    resolved_name = sec_name.to_string();
                }
                if let Some(items) = sec.get("items").and_then(Value::as_array) {
                    for it in items {
                        if let Some(m) = parse_search_item(provider, it, sec_name) {
                            out.push(m);
                        }
                    }
                }
            }
        }
        if resolved_name.is_empty() {
            resolved_name = "Featured".to_string();
        }
        Ok(Cs3HomeSection {
            name: resolved_name,
            data: section_data.to_string(),
            items: out,
            has_next,
            page,
        })
    }

    #[allow(dead_code)]
    pub fn search(&self, provider: &str, query: &str) -> Result<Vec<MediaItem>, String> {
        let (items, _) = self.search_page(provider, query, 1)?;
        Ok(items)
    }

    pub fn search_page(
        &self,
        provider: &str,
        query: &str,
        page: u32,
    ) -> Result<(Vec<MediaItem>, bool), String> {
        let base = self.ensure_started()?;
        let page = page.max(1);
        let url = format!(
            "{base}/search?provider={}&q={}&page={page}",
            url_encode(provider),
            url_encode(query)
        );
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(20)))
            .http_status_as_error(false)
            .build()
            .into();
        let text = agent
            .get(&url)
            .call()
            .map_err(|e| format!("Plugin search failed: {e}"))?
            .into_body()
            .read_to_string()
            .map_err(|e| e.to_string())?;
        let val: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        if val.get("ok").and_then(Value::as_bool) == Some(false) {
            return Err(val
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("Provider search error")
                .to_string());
        }
        let has_next = val.get("hasNext").and_then(Value::as_bool).unwrap_or(false);
        let mut out = Vec::new();
        if let Some(items) = val.get("items").and_then(Value::as_array) {
            for it in items {
                if let Some(m) = parse_search_item(provider, it, "") {
                    out.push(m);
                }
            }
        }
        Ok((out, has_next))
    }

    pub fn load_item(&self, provider: &str, item_url: &str) -> Result<Cs3DetailResult, String> {
        let base = self.ensure_started()?;
        let body = serde_json::to_string(&json!({ "provider": provider, "url": item_url }))
            .map_err(|e| e.to_string())?;
        let text = Self::agent()
            .post(&format!("{base}/load"))
            .header("Content-Type", "application/json")
            .send(body.as_bytes())
            .map_err(|e| format!("Plugin load failed: {e}"))?
            .into_body()
            .read_to_string()
            .map_err(|e| e.to_string())?;
        let val: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        if val.get("ok").and_then(Value::as_bool) == Some(false) {
            return Err(val
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("Provider load error")
                .to_string());
        }

        let description = val.get("plot").and_then(Value::as_str).map(String::from);
        let backdrop_url = val
            .get("backgroundPosterUrl")
            .and_then(Value::as_str)
            .map(String::from);
        let runtime = val
            .get("duration")
            .and_then(Value::as_i64)
            .filter(|&m| m > 0)
            .map(|m| format!("{m} min"));
        let year = val
            .get("year")
            .and_then(Value::as_i64)
            .filter(|&y| y > 1900)
            .map(|y| y.to_string());
        let rating = val
            .get("score")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .map(String::from);
        let show_status = val
            .get("showStatus")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .map(String::from);
        let content_rating = val
            .get("contentRating")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .map(String::from);
        let coming_soon = val.get("comingSoon").and_then(Value::as_bool).unwrap_or(false);
        let tags: Vec<String> = val
            .get("tags")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect())
            .unwrap_or_default();
        let seasons: Vec<SeasonInfo> = val
            .get("seasonNames")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|s| {
                        Some(SeasonInfo {
                            season: s.get("season")?.as_u64()? as u32,
                            name: s.get("name").and_then(Value::as_str).map(String::from),
                            display_season: s.get("displaySeason").and_then(Value::as_u64).map(|x| x as u32),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let actors: Vec<ActorInfo> = val
            .get("actors")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|ac| {
                        let name = ac.get("name")?.as_str()?.trim();
                        if name.is_empty() {
                            return None;
                        }
                        Some(ActorInfo {
                            name: name.to_string(),
                            role: ac.get("role").and_then(Value::as_str).map(String::from),
                            image_url: ac.get("image").and_then(Value::as_str).map(String::from),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let recommendations: Vec<MediaItem> = val
            .get("recommendations")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|it| parse_search_item(provider, it, "Recommended"))
                    .collect()
            })
            .unwrap_or_default();
        let episodes = val
            .get("episodes")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .enumerate()
                    .filter_map(|(idx, e)| {
                        let data = e.get("data")?.as_str()?;
                        let ep_num = e.get("episode").and_then(Value::as_u64).map(|x| x as u32);
                        let raw_name = e.get("name").and_then(Value::as_str).unwrap_or("").trim();
                        let title = if raw_name.is_empty() {
                            ep_num
                                .map(|n| format!("Episode {n}"))
                                .unwrap_or_else(|| format!("Episode {}", idx + 1))
                        } else {
                            raw_name.to_string()
                        };
                        let date_ms = e.get("dateMs").and_then(Value::as_i64);
                        let air_date = date_ms.and_then(format_unix_ms_date);
                        let dub_status = e
                            .get("dubStatus")
                            .and_then(Value::as_str)
                            .filter(|s| !s.trim().is_empty())
                            .map(String::from);
                        Some(EpisodeItem {
                            id: format!("cs3ep:{provider}:{idx}:{}", dub_status.as_deref().unwrap_or("none")),
                            season: e.get("season").and_then(Value::as_u64).map(|x| x as u32),
                            episode: ep_num,
                            title,
                            summary: e
                                .get("description")
                                .and_then(Value::as_str)
                                .filter(|s| !s.trim().is_empty())
                                .map(String::from),
                            air_date,
                            direct_url: Some(format!("cs3link:{provider}|{data}")),
                            poster_url: e
                                .get("posterUrl")
                                .and_then(Value::as_str)
                                .filter(|s| !s.trim().is_empty())
                                .map(String::from),
                            runtime_mins: e
                                .get("runTime")
                                .and_then(Value::as_u64)
                                .filter(|&m| m > 0)
                                .map(|m| m as u32),
                            rating: e
                                .get("score")
                                .and_then(Value::as_str)
                                .filter(|s| !s.trim().is_empty())
                                .map(String::from),
                            dub_status,
                            date_ms,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();

        let movie_data = val
            .get("dataUrl")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(|d| (provider.to_string(), d.to_string()));

        let mut streams = Vec::new();
        let mut subtitles = Vec::new();
        let mut error = None;
        if let Some((prov, data)) = &movie_data {
            match self.load_links_with_subs(prov, data) {
                Ok((resolved, subs)) => {
                    streams.extend(resolved);
                    subtitles.extend(subs);
                }
                Err(e) => error = Some(e),
            }
        }

        Ok(Cs3DetailResult {
            description,
            backdrop_url,
            runtime,
            year,
            rating,
            show_status,
            content_rating,
            coming_soon,
            tags,
            seasons,
            actors,
            recommendations,
            episodes,
            streams,
            subtitles,
            error,
            movie_data,
        })
    }

    pub fn load_links_with_subs(
        &self,
        provider: &str,
        data: &str,
    ) -> Result<(Vec<StreamLink>, Vec<SubtitleTrack>), String> {
        let base = self.ensure_started()?;
        let body = serde_json::to_string(&json!({ "provider": provider, "data": data }))
            .map_err(|e| e.to_string())?;
        let text = Self::agent()
            .post(&format!("{base}/links"))
            .header("Content-Type", "application/json")
            .send(body.as_bytes())
            .map_err(|e| format!("Plugin links failed: {e}"))?
            .into_body()
            .read_to_string()
            .map_err(|e| e.to_string())?;
        let val: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        if val.get("ok").and_then(Value::as_bool) == Some(false) {
            return Err(val
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("Provider links error")
                .to_string());
        }
        let links = val
            .get("links")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut parsed: Vec<StreamLink> = links
            .into_iter()
            .filter_map(|l| {
                let url = l.get("url")?.as_str()?.to_string();
                let name = l.get("name").and_then(Value::as_str).unwrap_or("Stream");
                let source = l.get("source").and_then(Value::as_str).unwrap_or(provider);
                let link_type = l
                    .get("type")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_ascii_uppercase();
                let quality_num = l.get("quality").and_then(Value::as_i64).unwrap_or(0);
                let quality = if quality_num > 0 {
                    Some(format!("{quality_num}p"))
                } else {
                    crate::models::VideoQuality::from_label(name)
                        .or_else(|| crate::models::VideoQuality::from_label(&url))
                        .map(|q| q.short_label().to_string())
                };
                let referer = l
                    .get("referer")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .map(String::from);
                let user_agent = l
                    .get("headers")
                    .and_then(|h| h.get("User-Agent").or_else(|| h.get("user-agent")))
                    .and_then(Value::as_str)
                    .map(String::from);
                let headers: Vec<(String, String)> = l
                    .get("headers")
                    .and_then(Value::as_object)
                    .map(|m| {
                        m.iter()
                            .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
                            .collect()
                    })
                    .unwrap_or_default();
                let low_url = url.to_ascii_lowercase();
                let is_live = l.get("isM3u8").and_then(Value::as_bool).unwrap_or(false)
                    || link_type == "M3U8"
                    || low_url.contains(".m3u8");
                let is_external = link_type == "MAGNET"
                    || link_type == "TORRENT"
                    || low_url.starts_with("magnet:")
                    || low_url.split(['?', '#']).next().unwrap_or(&low_url).ends_with(".torrent");
                Some(StreamLink {
                    title: format!("{source} • {name}"),
                    url,
                    source_name: source.to_string(),
                    quality,
                    referer,
                    user_agent,
                    headers,
                    is_live,
                    is_external,
                })
            })
            .collect();
        // Keep directly streamable links (MKV/MP4/HLS/DASH) ahead of ZIP archives & magnet/torrent links.
        parsed.sort_by_key(|s| (!s.is_directly_streamable(), s.is_external, s.is_archive()));
        let mut subtitles: Vec<SubtitleTrack> = val
            .get("subtitles")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|s| {
                        let url = s.get("url")?.as_str()?.trim();
                        if !url.starts_with("http://") && !url.starts_with("https://") {
                            return None;
                        }
                        let lang = s
                            .get("lang")
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|x| !x.is_empty())
                            .unwrap_or("Unknown");
                        let headers: Vec<(String, String)> = s
                            .get("headers")
                            .and_then(Value::as_object)
                            .map(|m| {
                                m.iter()
                                    .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
                                    .collect()
                            })
                            .unwrap_or_default();
                        let referer = headers
                            .iter()
                            .find(|(k, _)| k.eq_ignore_ascii_case("referer"))
                            .map(|(_, v)| v.clone());
                        Some(SubtitleTrack {
                            lang: lang.to_string(),
                            url: url.to_string(),
                            headers,
                            referer,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        // Deduplicate subtitles by URL while keeping English near the top.
        let mut seen = std::collections::HashSet::new();
        subtitles.retain(|s| seen.insert(s.url.clone()));
        subtitles.sort_by_key(|s| {
            let l = s.lang.to_ascii_lowercase();
            if l.contains("english") || l == "en" || l == "eng" {
                0u8
            } else if l.contains("hindi") || l == "hi" || l == "hin" {
                1u8
            } else {
                2u8
            }
        });
        Ok((parsed, subtitles))
    }

    pub fn stop(&self) {
        if let Ok(mut st) = self.inner.lock() {
            st.base_url = None;
            if let Some(mut c) = st.child.take() {
                let _ = c.kill();
                let _ = c.wait();
            }
        }
    }
}

impl Drop for Cs3Bridge {
    fn drop(&mut self) {
        if Arc::strong_count(&self.inner) == 1 {
            self.stop();
        }
    }
}

fn parse_search_item(provider: &str, it: &Value, section: &str) -> Option<MediaItem> {
    let title = it.get("name")?.as_str()?.to_string();
    let url = it.get("url")?.as_str()?.to_string();
    let raw_kind = match it.get("type").and_then(Value::as_str).unwrap_or("Movie") {
        "TvSeries" | "AsianDrama" | "Cartoon" => MediaKind::Series,
        "Anime" | "AnimeMovie" | "OVA" => MediaKind::Anime,
        "Live" => MediaKind::Live,
        _ => MediaKind::Movie,
    };
    let kind = infer_media_kind(raw_kind, &title, section, provider);
    let mut genres = Vec::new();
    if !section.is_empty() {
        genres.push(section.to_string());
    }
    if let Some(q) = it.get("quality").and_then(Value::as_str) {
        genres.push(q.to_string());
    }
    Some(MediaItem {
        id: format!("cs3:{provider}|{url}"),
        source: provider.to_string(),
        title,
        kind,
        year: None,
        rating: it.get("score").and_then(Value::as_str).map(String::from),
        poster_url: it.get("posterUrl").and_then(Value::as_str).map(String::from),
        description: Some(format!("Loaded from CloudStream plugin provider {provider}")),
        genres,
        direct_stream_url: None,
        referer: None,
        user_agent: None,
        addon_manifest_url: None,
        external_url: if url.starts_with("http") { Some(url) } else { None },
        backdrop_url: None,
        runtime: None,
        trailer_url: None,
        playable: true,
    })
}

fn find_java() -> Option<String> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let bundled = if cfg!(windows) {
                dir.join("jre").join("bin").join("java.exe")
            } else {
                dir.join("jre").join("bin").join("java")
            };
            if bundled.is_file() {
                return Some(bundled.to_string_lossy().into_owned());
            }
        }
    }
    let path_var = std::env::var_os("PATH").unwrap_or_default();
    let cand = if cfg!(windows) { "java.exe" } else { "java" };
    for dir in std::env::split_paths(&path_var) {
        let p = dir.join(cand);
        if p.is_file() {
            return Some(p.to_string_lossy().into_owned());
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Some(home) = dirs::home_dir() {
            let p = home.join(".local/bin/java");
            if p.is_file() {
                return Some(p.to_string_lossy().into_owned());
            }
        }
        if Path::new("/usr/bin/java").is_file() {
            return Some("/usr/bin/java".to_string());
        }
    }
    None
}

fn find_host_jar() -> Option<String> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("cs3-host-all.jar"));
            candidates.push(dir.join("..").join("share").join("stream-any").join("cs3-host-all.jar"));
            candidates.push(dir.join("..").join("cs3-host").join("build").join("libs").join("cs3-host-all.jar"));
            candidates.push(dir.join("..").join("..").join("cs3-host").join("build").join("libs").join("cs3-host-all.jar"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("cs3-host-all.jar"));
        candidates.push(cwd.join("cs3-host/build/libs/cs3-host-all.jar"));
        candidates.push(cwd.join("../cs3-host/build/libs/cs3-host-all.jar"));
    }
    candidates
        .into_iter()
        .find(|p| p.is_file())
        .map(|p| p.to_string_lossy().into_owned())
}

fn format_unix_ms_date(ms: i64) -> Option<String> {
    if ms <= 0 {
        return None;
    }
    let days = ms / 86_400_000;
    // Howard Hinnant civil-from-days conversion (no chrono crate needed!)
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let yr = if m <= 2 { y + 1 } else { y };
    if yr < 1900 || yr > 2200 {
        return None;
    }
    Some(format!("{yr:04}-{m:02}-{d:02}"))
}

fn url_encode(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() * 2);
    for b in raw.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}
