use std::fs;
use std::time::Duration;

use serde_json::Value;

use crate::models::{
    APP_VERSION, ContentCategory, EpisodeItem, GITHUB_REPO, HttpAddon, M3uPlaylist, MediaItem,
    MediaKind, ReleaseInfo, StreamLink,
};

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(12)))
        .user_agent("StreamAny-Desktop/0.1 (Rust)")
        .build()
        .into()
}

fn strip_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .trim()
        .to_string()
}

fn url_encode(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() * 2);
    for b in raw.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub fn fetch_catalog(
    category: ContentCategory,
    addons: &[HttpAddon],
    playlists: &[M3uPlaylist],
) -> Result<Vec<MediaItem>, String> {
    match category {
        ContentCategory::Movies => fetch_cinemeta_movies(None),
        ContentCategory::Series => fetch_tvmaze_shows(None),
        ContentCategory::Anime => fetch_jikan_anime(None),
        ContentCategory::Streams => Ok(playlists
            .iter()
            .flat_map(|p| p.entries.iter().cloned())
            .collect()),
        ContentCategory::Addons => fetch_addons_catalog(addons),
    }
}

pub fn search_source(
    query: &str,
    source: &str,
    addons: &[HttpAddon],
    playlists: &[M3uPlaylist],
) -> Result<Vec<MediaItem>, String> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    match source {
        "movies" => fetch_cinemeta_movies(Some(q)),
        "series" => fetch_tvmaze_shows(Some(q)),
        "anime" => fetch_jikan_anime(Some(q)),
        "streams" => {
            let needle = q.to_lowercase();
            Ok(playlists
                .iter()
                .flat_map(|p| p.entries.iter())
                .filter(|item| {
                    item.title.to_lowercase().contains(&needle)
                        || item.genres.iter().any(|g| g.to_lowercase().contains(&needle))
                })
                .cloned()
                .collect())
        }
        "addons" => search_addons(addons, q),
        _ => Ok(Vec::new()),
    }
}

fn fetch_cinemeta_movies(query: Option<&str>) -> Result<Vec<MediaItem>, String> {
    let url = match query {
        Some(q) => format!(
            "https://v3-cinemeta.strem.io/catalog/movie/top/search={}.json",
            url_encode(q)
        ),
        None => "https://v3-cinemeta.strem.io/catalog/movie/top.json".to_string(),
    };
    let text = agent()
        .get(&url)
        .call()
        .map_err(|e| format!("Movies API error: {e}"))?
        .into_body()
        .read_to_string()
        .map_err(|e| format!("Movies read error: {e}"))?;

    let val: Value = serde_json::from_str(&text).map_err(|e| format!("Movies JSON error: {e}"))?;
    let metas = val
        .get("metas")
        .and_then(Value::as_array)
        .ok_or_else(|| "Unexpected Cinemeta response".to_string())?;

    let items = metas
        .iter()
        .take(40)
        .filter_map(|m| {
            let id = m.get("id").and_then(Value::as_str)?;
            let name = m.get("name").and_then(Value::as_str)?;
            Some(MediaItem {
                id: format!("imdb:{id}"),
                source: "Cinemeta".into(),
                title: name.into(),
                kind: MediaKind::Movie,
                year: m
                    .get("year")
                    .and_then(|y| y.as_str().map(String::from).or_else(|| y.as_i64().map(|n| n.to_string())))
                    .or_else(|| m.get("releaseInfo").and_then(Value::as_str).map(String::from)),
                rating: m
                    .get("imdbRating")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .map(|s| format!("★ {s}")),
                poster_url: m.get("poster").and_then(Value::as_str).map(String::from),
                description: m.get("description").and_then(Value::as_str).map(String::from),
                genres: m
                    .get("genres")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect())
                    .unwrap_or_default(),
                direct_stream_url: None,
                referer: None,
                user_agent: None,
                addon_manifest_url: None,
                external_url: Some(format!("https://www.imdb.com/title/{id}/")),
            })
        })
        .collect();
    Ok(items)
}

fn fetch_tvmaze_shows(query: Option<&str>) -> Result<Vec<MediaItem>, String> {
    let url = match query {
        Some(q) => format!("https://api.tvmaze.com/search/shows?q={}", url_encode(q)),
        None => "https://api.tvmaze.com/shows?page=0".to_string(),
    };
    let text = agent()
        .get(&url)
        .call()
        .map_err(|e| format!("Series API error: {e}"))?
        .into_body()
        .read_to_string()
        .map_err(|e| format!("Series read error: {e}"))?;

    let val: Value = serde_json::from_str(&text).map_err(|e| format!("Series JSON error: {e}"))?;
    let arr = val
        .as_array()
        .ok_or_else(|| "Unexpected TVMaze response".to_string())?;

    let items = arr
        .iter()
        .take(40)
        .filter_map(|entry| {
            let show = if query.is_some() {
                entry.get("show")?
            } else {
                entry
            };
            let id = show.get("id").and_then(Value::as_i64)?;
            let name = show.get("name").and_then(Value::as_str)?;
            let year = show
                .get("premiered")
                .and_then(Value::as_str)
                .and_then(|s| s.get(..4))
                .map(String::from);
            let rating = show
                .get("rating")
                .and_then(|r| r.get("average"))
                .and_then(Value::as_f64)
                .map(|v| format!("★ {v:.1}"));
            let poster = show
                .get("image")
                .and_then(|i| i.get("medium").or_else(|| i.get("original")))
                .and_then(Value::as_str)
                .map(String::from);
            let desc = show
                .get("summary")
                .and_then(Value::as_str)
                .map(strip_html);
            let genres = show
                .get("genres")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect())
                .unwrap_or_default();

            Some(MediaItem {
                id: format!("tvmaze:{id}"),
                source: "TVMaze".into(),
                title: name.into(),
                kind: MediaKind::Series,
                year,
                rating,
                poster_url: poster,
                description: desc,
                genres,
                direct_stream_url: None,
                referer: None,
                user_agent: None,
                addon_manifest_url: None,
                external_url: show.get("url").and_then(Value::as_str).map(String::from),
            })
        })
        .collect();
    Ok(items)
}

fn fetch_jikan_anime(query: Option<&str>) -> Result<Vec<MediaItem>, String> {
    let url = match query {
        Some(q) => format!("https://api.jikan.moe/v4/anime?q={}&limit=24", url_encode(q)),
        None => "https://api.jikan.moe/v4/top/anime?limit=24".to_string(),
    };
    let text = agent()
        .get(&url)
        .call()
        .map_err(|e| format!("Anime API error: {e}"))?
        .into_body()
        .read_to_string()
        .map_err(|e| format!("Anime read error: {e}"))?;

    let val: Value = serde_json::from_str(&text).map_err(|e| format!("Anime JSON error: {e}"))?;
    let arr = val
        .get("data")
        .and_then(Value::as_array)
        .ok_or_else(|| "Unexpected Jikan response".to_string())?;

    let items = arr
        .iter()
        .filter_map(|a| {
            let id = a.get("mal_id").and_then(Value::as_i64)?;
            let title = a
                .get("title_english")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .or_else(|| a.get("title").and_then(Value::as_str))?;
            let poster = a
                .get("images")
                .and_then(|i| i.get("jpg"))
                .and_then(|j| j.get("image_url").or_else(|| j.get("large_image_url")))
                .and_then(Value::as_str)
                .map(String::from);
            let rating = a
                .get("score")
                .and_then(Value::as_f64)
                .map(|v| format!("★ {v:.1}"));
            let year = a.get("year").and_then(Value::as_i64).map(|y| y.to_string());
            let genres = a
                .get("genres")
                .and_then(Value::as_array)
                .map(|g| {
                    g.iter()
                        .filter_map(|x| x.get("name").and_then(Value::as_str))
                        .map(String::from)
                        .collect()
                })
                .unwrap_or_default();

            Some(MediaItem {
                id: format!("mal:{id}"),
                source: "Jikan".into(),
                title: title.into(),
                kind: MediaKind::Anime,
                year,
                rating,
                poster_url: poster,
                description: a.get("synopsis").and_then(Value::as_str).map(String::from),
                genres,
                direct_stream_url: None,
                referer: None,
                user_agent: None,
                addon_manifest_url: None,
                external_url: a.get("url").and_then(Value::as_str).map(String::from),
            })
        })
        .collect();
    Ok(items)
}

pub fn fetch_details(
    item: &MediaItem,
    addons: &[HttpAddon],
) -> (Option<String>, Vec<EpisodeItem>, Vec<StreamLink>, Option<String>) {
    let mut description = item.description.clone();
    let mut episodes = Vec::new();
    let mut streams = Vec::new();
    let mut error = None;

    if let Some(direct) = &item.direct_stream_url {
        streams.push(StreamLink {
            title: item.title.clone(),
            url: direct.clone(),
            source_name: item.source.clone(),
            quality: None,
            referer: item.referer.clone(),
            user_agent: item.user_agent.clone(),
        });
    }

    if let Some(raw_id) = item.id.strip_prefix("tvmaze:") {
        let url = format!("https://api.tvmaze.com/shows/{raw_id}/episodes");
        match agent().get(&url).call() {
            Ok(resp) => {
                if let Ok(text) = resp.into_body().read_to_string() {
                    if let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(&text) {
                        episodes = arr
                            .into_iter()
                            .take(120)
                            .filter_map(|e| {
                                let eid = e.get("id")?.as_i64()?;
                                let name = e.get("name").and_then(Value::as_str).unwrap_or("Episode");
                                Some(EpisodeItem {
                                    id: format!("tvmaze-ep:{eid}"),
                                    season: e.get("season").and_then(Value::as_u64).map(|v| v as u32),
                                    episode: e.get("number").and_then(Value::as_u64).map(|v| v as u32),
                                    title: name.into(),
                                    summary: e.get("summary").and_then(Value::as_str).map(strip_html),
                                    air_date: e.get("airdate").and_then(Value::as_str).map(String::from),
                                    direct_url: None,
                                })
                            })
                            .collect();
                    }
                }
            }
            Err(e) => error = Some(format!("Failed to load episodes: {e}")),
        }
    } else if let Some(raw_id) = item.id.strip_prefix("mal:") {
        let url = format!("https://api.jikan.moe/v4/anime/{raw_id}/episodes");
        match agent().get(&url).call() {
            Ok(resp) => {
                if let Ok(text) = resp.into_body().read_to_string() {
                    if let Ok(val) = serde_json::from_str::<Value>(&text) {
                        if let Some(arr) = val.get("data").and_then(Value::as_array) {
                            episodes = arr
                                .iter()
                                .take(100)
                                .filter_map(|e| {
                                    let num = e.get("mal_id").and_then(Value::as_u64)? as u32;
                                    let name = e
                                        .get("title")
                                        .and_then(Value::as_str)
                                        .unwrap_or("Episode");
                                    Some(EpisodeItem {
                                        id: format!("mal-ep:{raw_id}:{num}"),
                                        season: Some(1),
                                        episode: Some(num),
                                        title: name.into(),
                                        summary: None,
                                        air_date: e
                                            .get("aired")
                                            .and_then(Value::as_str)
                                            .and_then(|s| s.get(..10))
                                            .map(String::from),
                                        direct_url: None,
                                    })
                                })
                                .collect();
                        }
                    }
                }
            }
            Err(e) => error = Some(format!("Failed to load anime episodes: {e}")),
        }
    } else if let Some(raw_id) = item.id.strip_prefix("imdb:") {
        let meta_type = match item.kind {
            MediaKind::Series => "series",
            _ => "movie",
        };
        let url = format!("https://v3-cinemeta.strem.io/meta/{meta_type}/{raw_id}.json");
        if let Ok(resp) = agent().get(&url).call() {
            if let Ok(text) = resp.into_body().read_to_string() {
                if let Ok(val) = serde_json::from_str::<Value>(&text) {
                    if let Some(meta) = val.get("meta") {
                        if description.as_deref().unwrap_or("").is_empty() {
                            description = meta
                                .get("description")
                                .and_then(Value::as_str)
                                .map(String::from);
                        }
                        if let Some(videos) = meta.get("videos").and_then(Value::as_array) {
                            episodes = videos
                                .iter()
                                .take(120)
                                .filter_map(|v| {
                                    let vid = v.get("id").and_then(Value::as_str)?;
                                    Some(EpisodeItem {
                                        id: vid.into(),
                                        season: v.get("season").and_then(Value::as_u64).map(|x| x as u32),
                                        episode: v.get("episode").and_then(Value::as_u64).map(|x| x as u32),
                                        title: v
                                            .get("title")
                                            .or_else(|| v.get("name"))
                                            .and_then(Value::as_str)
                                            .unwrap_or("Episode")
                                            .into(),
                                        summary: v
                                            .get("overview")
                                            .and_then(Value::as_str)
                                            .map(String::from),
                                        air_date: v
                                            .get("released")
                                            .and_then(Value::as_str)
                                            .and_then(|s| s.get(..10))
                                            .map(String::from),
                                        direct_url: None,
                                    })
                                })
                                .collect();
                        }
                    }
                }
            }
        }
        streams.extend(fetch_addon_streams(addons, meta_type, raw_id));
    } else if let Some(addon_manifest) = &item.addon_manifest_url {
        let meta_type = match item.kind {
            MediaKind::Series => "series",
            _ => "movie",
        };
        let matching: Vec<HttpAddon> = addons
            .iter()
            .filter(|a| &a.manifest_url == addon_manifest)
            .cloned()
            .collect();
        streams.extend(fetch_addon_streams(&matching, meta_type, &item.id));
    }

    (description, episodes, streams, error)
}

pub fn fetch_addon_streams(addons: &[HttpAddon], media_type: &str, id: &str) -> Vec<StreamLink> {
    let mut out = Vec::new();
    let client = agent();
    for addon in addons {
        let url = format!(
            "{}/stream/{}/{}.json",
            addon.base_url.trim_end_matches('/'),
            url_encode(media_type),
            url_encode(id)
        );
        let Ok(resp) = client.get(&url).call() else {
            continue;
        };
        let Ok(text) = resp.into_body().read_to_string() else {
            continue;
        };
        let Ok(val) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let Some(streams) = val.get("streams").and_then(Value::as_array) else {
            continue;
        };
        for s in streams.iter().take(20) {
            let Some(stream_url) = s.get("url").and_then(Value::as_str) else {
                continue;
            };
            let title = s
                .get("title")
                .or_else(|| s.get("description"))
                .and_then(Value::as_str)
                .unwrap_or("Stream")
                .replace('\n', " • ");
            let headers = s
                .get("behaviorHints")
                .and_then(|h| h.get("proxyHeaders"))
                .and_then(|p| p.get("request"));
            let referer = headers
                .and_then(|h| h.get("Referer").or_else(|| h.get("referer")))
                .and_then(Value::as_str)
                .map(String::from);
            let user_agent = headers
                .and_then(|h| h.get("User-Agent").or_else(|| h.get("user-agent")))
                .and_then(Value::as_str)
                .map(String::from);

            out.push(StreamLink {
                title,
                url: stream_url.into(),
                source_name: addon.name.clone(),
                quality: s.get("name").and_then(Value::as_str).map(String::from),
                referer,
                user_agent,
            });
        }
    }
    out
}

pub fn install_http_addon(manifest_url: &str) -> Result<HttpAddon, String> {
    let trimmed = manifest_url.trim().to_string();
    let normalized = if trimmed.ends_with("/manifest.json") {
        trimmed
    } else if trimmed.ends_with('/') {
        format!("{trimmed}manifest.json")
    } else {
        format!("{trimmed}/manifest.json")
    };
    let base_url = normalized
        .strip_suffix("/manifest.json")
        .unwrap_or(&normalized)
        .to_string();

    let text = agent()
        .get(&normalized)
        .call()
        .map_err(|e| format!("Failed fetching addon manifest: {e}"))?
        .into_body()
        .read_to_string()
        .map_err(|e| format!("Failed reading addon manifest: {e}"))?;
    let val: Value =
        serde_json::from_str(&text).map_err(|e| format!("Invalid addon JSON manifest: {e}"))?;

    let id = val
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| "Addon manifest missing 'id'".to_string())?
        .to_string();
    let name = val
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or(&id)
        .to_string();
    let description = val
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let version = val
        .get("version")
        .and_then(Value::as_str)
        .unwrap_or("1.0.0")
        .to_string();
    let types = val
        .get("types")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect())
        .unwrap_or_default();
    let catalog_types = val
        .get("catalogs")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|c| {
                    let t = c.get("type").and_then(Value::as_str)?;
                    let cid = c.get("id").and_then(Value::as_str)?;
                    Some((t.into(), cid.into()))
                })
                .collect()
        })
        .unwrap_or_default();

    Ok(HttpAddon {
        id,
        name,
        manifest_url: normalized,
        base_url,
        description,
        version,
        types,
        catalog_types,
    })
}

fn fetch_addons_catalog(addons: &[HttpAddon]) -> Result<Vec<MediaItem>, String> {
    let mut out = Vec::new();
    let client = agent();
    for addon in addons {
        for (ctype, cid) in addon.catalog_types.iter().take(2) {
            let url = format!(
                "{}/catalog/{}/{}.json",
                addon.base_url.trim_end_matches('/'),
                url_encode(ctype),
                url_encode(cid)
            );
            let Ok(resp) = client.get(&url).call() else {
                continue;
            };
            let Ok(text) = resp.into_body().read_to_string() else {
                continue;
            };
            let Ok(val) = serde_json::from_str::<Value>(&text) else {
                continue;
            };
            out.extend(parse_addon_metas(addon, ctype, &val));
        }
    }
    Ok(out)
}

fn search_addons(addons: &[HttpAddon], query: &str) -> Result<Vec<MediaItem>, String> {
    let mut out = Vec::new();
    let client = agent();
    for addon in addons {
        for (ctype, cid) in addon.catalog_types.iter().take(2) {
            let url = format!(
                "{}/catalog/{}/{}/search={}.json",
                addon.base_url.trim_end_matches('/'),
                url_encode(ctype),
                url_encode(cid),
                url_encode(query)
            );
            let Ok(resp) = client.get(&url).call() else {
                continue;
            };
            let Ok(text) = resp.into_body().read_to_string() else {
                continue;
            };
            let Ok(val) = serde_json::from_str::<Value>(&text) else {
                continue;
            };
            out.extend(parse_addon_metas(addon, ctype, &val));
        }
    }
    Ok(out)
}

fn parse_addon_metas(addon: &HttpAddon, ctype: &str, val: &Value) -> Vec<MediaItem> {
    let Some(metas) = val.get("metas").and_then(Value::as_array) else {
        return Vec::new();
    };
    let kind = match ctype {
        "series" => MediaKind::Series,
        "tv" => MediaKind::Live,
        _ => MediaKind::Movie,
    };
    metas
        .iter()
        .take(25)
        .filter_map(|m| {
            let id = m.get("id").and_then(Value::as_str)?;
            let name = m.get("name").and_then(Value::as_str)?;
            Some(MediaItem {
                id: id.into(),
                source: addon.name.clone(),
                title: name.into(),
                kind,
                year: m.get("year").and_then(Value::as_str).map(String::from),
                rating: m.get("imdbRating").and_then(Value::as_str).map(|s| format!("★ {s}")),
                poster_url: m.get("poster").and_then(Value::as_str).map(String::from),
                description: m.get("description").and_then(Value::as_str).map(String::from),
                genres: m
                    .get("genres")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect())
                    .unwrap_or_default(),
                direct_stream_url: None,
                referer: None,
                user_agent: None,
                addon_manifest_url: Some(addon.manifest_url.clone()),
                external_url: None,
            })
        })
        .collect()
}

pub fn load_m3u_from_url(url: &str) -> Result<M3uPlaylist, String> {
    let text = agent()
        .get(url.trim())
        .call()
        .map_err(|e| format!("Failed fetching M3U playlist: {e}"))?
        .into_body()
        .read_to_string()
        .map_err(|e| format!("Failed reading M3U playlist: {e}"))?;
    let name = url
        .trim()
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("Remote Playlist")
        .to_string();
    parse_m3u(&name, url.trim(), &text)
}

pub fn load_m3u_from_file(path: &std::path::Path) -> Result<M3uPlaylist, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("Failed reading M3U file: {e}"))?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Local Playlist")
        .to_string();
    parse_m3u(&name, &path.to_string_lossy(), &text)
}

pub fn parse_m3u(name: &str, source: &str, content: &str) -> Result<M3uPlaylist, String> {
    let mut entries = Vec::new();
    let mut cur_title: Option<String> = None;
    let mut cur_logo: Option<String> = None;
    let mut cur_group: Option<String> = None;
    let mut cur_referer: Option<String> = None;
    let mut cur_ua: Option<String> = None;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("#EXTINF:") {
            cur_logo = extract_attr(rest, "tvg-logo");
            cur_group = extract_attr(rest, "group-title");
            cur_title = rest
                .rsplit_once(',')
                .map(|(_, t)| t.trim().to_string())
                .filter(|t| !t.is_empty());
        } else if let Some(val) = line.strip_prefix("#EXTVLCOPT:http-referrer=") {
            cur_referer = Some(val.trim().to_string());
        } else if let Some(val) = line.strip_prefix("#EXTVLCOPT:http-user-agent=") {
            cur_ua = Some(val.trim().to_string());
        } else if line.starts_with('#') {
            continue;
        } else if line.starts_with("http://")
            || line.starts_with("https://")
            || line.starts_with("rtmp://")
            || line.starts_with("rtsp://")
        {
            let title = cur_title
                .take()
                .unwrap_or_else(|| line.rsplit('/').next().unwrap_or(line).to_string());
            let genres = cur_group.take().into_iter().collect();
            let id = format!("m3u:{}:{}", name, entries.len());
            entries.push(MediaItem {
                id,
                source: name.into(),
                title,
                kind: MediaKind::Live,
                year: None,
                rating: None,
                poster_url: cur_logo.take(),
                description: Some(format!("Direct stream from playlist: {name}")),
                genres,
                direct_stream_url: Some(line.into()),
                referer: cur_referer.take(),
                user_agent: cur_ua.take(),
                addon_manifest_url: None,
                external_url: None,
            });
            if entries.len() >= 1500 {
                break; // Guard memory on huge IPTV lists
            }
        }
    }

    if entries.is_empty() {
        return Err("No playable stream URLs found in playlist.".to_string());
    }

    Ok(M3uPlaylist {
        name: name.into(),
        source: source.into(),
        entries,
    })
}

fn extract_attr(line: &str, key: &str) -> Option<String> {
    let needle = format!("{key}=\"");
    let start = line.find(&needle)? + needle.len();
    let end = line[start..].find('"')? + start;
    let value = line[start..end].trim();
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

pub fn check_github_update() -> Result<ReleaseInfo, String> {
    let url = format!("https://api.github.com/repos/{GITHUB_REPO}/releases/latest");
    let resp = agent()
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("Update check failed (note: private repos return 404): {e}"))?;
    let text = resp
        .into_body()
        .read_to_string()
        .map_err(|e| format!("Failed reading GitHub response: {e}"))?;
    let val: Value =
        serde_json::from_str(&text).map_err(|e| format!("Invalid GitHub JSON: {e}"))?;
    let tag_name = val
        .get("tag_name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let html_url = val
        .get("html_url")
        .and_then(Value::as_str)
        .unwrap_or("https://github.com/tmk69545-gif/stream-any/releases")
        .to_string();
    let body = val
        .get("body")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let has_newer = is_semver_newer(&tag_name, APP_VERSION);
    Ok(ReleaseInfo {
        tag_name,
        html_url,
        body,
        has_newer,
    })
}

pub fn is_semver_newer(remote_tag: &str, local_version: &str) -> bool {
    let parse = |s: &str| -> Vec<u64> {
        s.trim()
            .trim_start_matches('v')
            .trim_start_matches("desktop-v")
            .split(|c: char| !c.is_ascii_digit())
            .filter(|p| !p.is_empty())
            .filter_map(|p| p.parse::<u64>().ok())
            .take(3)
            .collect()
    };
    let r = parse(remote_tag);
    let l = parse(local_version);
    for i in 0..3 {
        let rv = *r.get(i).unwrap_or(&0);
        let lv = *l.get(i).unwrap_or(&0);
        if rv != lv {
            return rv > lv;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_m3u_playlist_with_headers() {
        let sample = r#"#EXTM3U
#EXTINF:-1 tvg-logo="https://img.example/a.png" group-title="Movies",Sample Movie
#EXTVLCOPT:http-referrer=https://ref.example
#EXTVLCOPT:http-user-agent=StreamAny/1.0
https://cdn.example/movie.m3u8
"#;
        let playlist = parse_m3u("Test", "local", sample).unwrap();
        assert_eq!(playlist.entries.len(), 1);
        let e = &playlist.entries[0];
        assert_eq!(e.title, "Sample Movie");
        assert_eq!(e.genres, vec!["Movies"]);
        assert_eq!(e.poster_url.as_deref(), Some("https://img.example/a.png"));
        assert_eq!(e.referer.as_deref(), Some("https://ref.example"));
        assert_eq!(e.user_agent.as_deref(), Some("StreamAny/1.0"));
        assert_eq!(e.direct_stream_url.as_deref(), Some("https://cdn.example/movie.m3u8"));
    }

    #[test]
    fn compares_semver_tags() {
        assert!(is_semver_newer("v0.2.0", "0.1.0"));
        assert!(is_semver_newer("desktop-v1.0.0", "0.9.9"));
        assert!(!is_semver_newer("v0.1.0", "0.1.0"));
        assert!(!is_semver_newer("v0.0.9", "0.1.0"));
    }

    #[test]
    fn strips_basic_html_entities() {
        assert_eq!(strip_html("<p>Hello &amp; <b>world</b></p>"), "Hello & world");
    }
}
