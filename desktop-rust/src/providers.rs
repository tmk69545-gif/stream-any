use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::models::{
    APP_VERSION, AppEvent, ContentCategory, EpisodeItem, GITHUB_REPO, HttpAddon, M3uPlaylist,
    MediaItem, MediaKind, ReleaseInfo, StreamLink,
};
use crate::storage::downloads_dir;
use crate::worker::EventSender;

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
        ContentCategory::FreeMovies => fetch_archive_movies(None),
        ContentCategory::Movies => fetch_cinemeta_movies(None),
        ContentCategory::Series => fetch_tvmaze_shows(None),
        ContentCategory::Anime => fetch_anilist_anime(None),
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
        "free" => fetch_archive_movies(Some(q)),
        "movies" => fetch_cinemeta_movies(Some(q)),
        "series" => fetch_tvmaze_shows(Some(q)),
        "anime" => fetch_anilist_anime(Some(q)),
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
        _ => {
            // "all" merges fast playable + discovery sources
            let mut merged = Vec::new();
            if let Ok(a) = fetch_archive_movies(Some(q)) {
                merged.extend(a.into_iter().take(10));
            }
            if let Ok(m) = fetch_cinemeta_movies(Some(q)) {
                merged.extend(m.into_iter().take(10));
            }
            if let Ok(s) = fetch_tvmaze_shows(Some(q)) {
                merged.extend(s.into_iter().take(10));
            }
            if let Ok(an) = fetch_anilist_anime(Some(q)) {
                merged.extend(an.into_iter().take(10));
            }
            Ok(merged)
        }
    }
}

pub struct SuggestedAddon {
    pub name: &'static str,
    pub manifest_url: &'static str,
    pub badge: &'static str,
    pub description: &'static str,
}

/// Verified HTTP 200 public Stremio-compatible HTTP JSON addons (legal catalogs & official links).
pub fn builtin_http_addons() -> Vec<SuggestedAddon> {
    vec![
        SuggestedAddon {
            name: "Cinemeta Official Catalog",
            manifest_url: "https://v3-cinemeta.strem.io/manifest.json",
            badge: "Catalog",
            description: "Official IMDb-indexed movies & series metadata catalog (no direct video files).",
        },
        SuggestedAddon {
            name: "WatchHub",
            manifest_url: "https://watchhub.strem.io/manifest.json",
            badge: "Where to Watch",
            description: "Official streaming availability links (Netflix, Prime Video, Apple TV, Hulu, etc.).",
        },
    ]
}

/// Verified instant-start Creative Commons Blender Foundation open movies on Wikimedia Commons.
fn blender_open_movies() -> Vec<MediaItem> {
    vec![
        MediaItem {
            id: "open:bbb".into(),
            source: "Open Movie".into(),
            title: "Big Buck Bunny".into(),
            kind: MediaKind::Movie,
            year: Some("2008".into()),
            rating: Some("6.5".into()),
            poster_url: Some("https://upload.wikimedia.org/wikipedia/commons/thumb/c/c0/Big_Buck_Bunny_4K.webm/500px-Big_Buck_Bunny_4K.webm.jpg".into()),
            description: Some("Blender Foundation Creative Commons open animated short film. Fast-start 480p VP9 stream.".into()),
            genres: vec!["Open Movie".into(), "Animation".into(), "Instant Play".into()],
            direct_stream_url: Some("https://upload.wikimedia.org/wikipedia/commons/transcoded/c/c0/Big_Buck_Bunny_4K.webm/Big_Buck_Bunny_4K.webm.480p.vp9.webm".into()),
            referer: None,
            user_agent: None,
            addon_manifest_url: None,
            external_url: Some("https://commons.wikimedia.org/wiki/File:Big_Buck_Bunny_4K.webm".into()),
            backdrop_url: Some("https://upload.wikimedia.org/wikipedia/commons/thumb/c/c0/Big_Buck_Bunny_4K.webm/500px-Big_Buck_Bunny_4K.webm.jpg".into()),
            runtime: Some("10 min".into()),
            trailer_url: None,
            playable: true,
        },
        MediaItem {
            id: "open:sintel".into(),
            source: "Open Movie".into(),
            title: "Sintel".into(),
            kind: MediaKind::Movie,
            year: Some("2010".into()),
            rating: Some("7.4".into()),
            poster_url: Some("https://upload.wikimedia.org/wikipedia/commons/thumb/f/f1/Sintel_movie_4K.webm/500px-Sintel_movie_4K.webm.jpg".into()),
            description: Some("Blender Foundation fantasy open animated short film. Fast-start 480p VP9 stream.".into()),
            genres: vec!["Open Movie".into(), "Fantasy".into(), "Instant Play".into()],
            direct_stream_url: Some("https://upload.wikimedia.org/wikipedia/commons/transcoded/f/f1/Sintel_movie_4K.webm/Sintel_movie_4K.webm.480p.vp9.webm".into()),
            referer: None,
            user_agent: None,
            addon_manifest_url: None,
            external_url: Some("https://commons.wikimedia.org/wiki/File:Sintel_movie_4K.webm".into()),
            backdrop_url: Some("https://upload.wikimedia.org/wikipedia/commons/thumb/f/f1/Sintel_movie_4K.webm/500px-Sintel_movie_4K.webm.jpg".into()),
            runtime: Some("15 min".into()),
            trailer_url: None,
            playable: true,
        },
        MediaItem {
            id: "open:elephants".into(),
            source: "Open Movie".into(),
            title: "Elephants Dream".into(),
            kind: MediaKind::Movie,
            year: Some("2006".into()),
            rating: Some("5.6".into()),
            poster_url: Some("https://upload.wikimedia.org/wikipedia/commons/thumb/a/a2/Elephants_Dream_%282006%29.webm/500px-Elephants_Dream_%282006%29.webm.jpg".into()),
            description: Some("The world's first open movie from Blender Foundation. Fast-start 480p VP9 stream.".into()),
            genres: vec!["Open Movie".into(), "Sci-Fi".into(), "Instant Play".into()],
            direct_stream_url: Some("https://upload.wikimedia.org/wikipedia/commons/transcoded/a/a2/Elephants_Dream_%282006%29.webm/Elephants_Dream_%282006%29.webm.480p.vp9.webm".into()),
            referer: None,
            user_agent: None,
            addon_manifest_url: None,
            external_url: Some("https://commons.wikimedia.org/wiki/File:Elephants_Dream_(2006).webm".into()),
            backdrop_url: Some("https://upload.wikimedia.org/wikipedia/commons/thumb/a/a2/Elephants_Dream_%282006%29.webm/500px-Elephants_Dream_%282006%29.webm.jpg".into()),
            runtime: Some("11 min".into()),
            trailer_url: None,
            playable: true,
        },
        MediaItem {
            id: "open:tears".into(),
            source: "Open Movie".into(),
            title: "Tears of Steel".into(),
            kind: MediaKind::Movie,
            year: Some("2012".into()),
            rating: Some("5.6".into()),
            poster_url: Some("https://upload.wikimedia.org/wikipedia/commons/thumb/1/10/Tears_of_Steel_in_4k_-_Official_Blender_Foundation_release.webm/500px-Tears_of_Steel_in_4k_-_Official_Blender_Foundation_release.webm.jpg".into()),
            description: Some("Blender Foundation live-action & VFX sci-fi open short film. Fast-start 480p VP9 stream.".into()),
            genres: vec!["Open Movie".into(), "Sci-Fi".into(), "Instant Play".into()],
            direct_stream_url: Some("https://upload.wikimedia.org/wikipedia/commons/transcoded/1/10/Tears_of_Steel_in_4k_-_Official_Blender_Foundation_release.webm/Tears_of_Steel_in_4k_-_Official_Blender_Foundation_release.webm.480p.vp9.webm".into()),
            referer: None,
            user_agent: None,
            addon_manifest_url: None,
            external_url: Some("https://commons.wikimedia.org/wiki/File:Tears_of_Steel_in_4k_-_Official_Blender_Foundation_release.webm".into()),
            backdrop_url: Some("https://upload.wikimedia.org/wikipedia/commons/thumb/1/10/Tears_of_Steel_in_4k_-_Official_Blender_Foundation_release.webm/500px-Tears_of_Steel_in_4k_-_Official_Blender_Foundation_release.webm.jpg".into()),
            runtime: Some("12 min".into()),
            trailer_url: None,
            playable: true,
        },
    ]
}

/// Fast instant-play open movies + public-domain feature films from Internet Archive.
fn fetch_archive_movies(query: Option<&str>) -> Result<Vec<MediaItem>, String> {
    let items: Vec<MediaItem> = match query {
        Some(q) => {
            let needle = q.to_lowercase();
            blender_open_movies()
                .into_iter()
                .filter(|m| m.title.to_lowercase().contains(&needle))
                .collect()
        }
        None => blender_open_movies(),
    };
    let q_expr = match query {
        Some(q) => format!(
            "mediatype:movies AND collection:feature_films AND format:MPEG4 AND title:({})",
            q.replace('"', "")
        ),
        None => "mediatype:movies AND collection:feature_films AND format:MPEG4".to_string(),
    };
    let url = format!(
        "https://archive.org/advancedsearch.php?q={}&fl[]=identifier,title,year,avg_rating,description&sort[]=downloads+desc&rows=32&output=json",
        url_encode(&q_expr)
    );
    let text = agent()
        .get(&url)
        .call()
        .map_err(|e| format!("Free Movies API error: {e}"))?
        .into_body()
        .read_to_string()
        .map_err(|e| format!("Free Movies read error: {e}"))?;

    let val: Value = serde_json::from_str(&text).map_err(|e| format!("Archive JSON error: {e}"))?;
    let docs = val
        .get("response")
        .and_then(|r| r.get("docs"))
        .and_then(Value::as_array)
        .ok_or_else(|| "Unexpected Archive.org response".to_string())?;

    let blocked = [
        "sex",
        "porn",
        "erotic",
        "nudity",
        "nude",
        "adult",
        "hentai",
        "nsfw",
        "explicit",
        "molester",
        "abuse",
        "rape",
        "incest",
        "stag",
        "marijuana",
        "reefer madness",
        "cocaine",
        "heroin",
    ];
    let mut items = items;
    for d in docs {
        let Some(ident) = d.get("identifier").and_then(Value::as_str) else {
            continue;
        };
        let title = d
            .get("title")
            .and_then(|t| t.as_str().or_else(|| t.as_array().and_then(|a| a.first()).and_then(Value::as_str)))
            .unwrap_or(ident)
            .to_string();
        let lower = title.to_lowercase();
        let id_lower = ident.to_lowercase();
        if blocked.iter().any(|b| lower.contains(b) || id_lower.contains(b)) {
            continue;
        }
        let year = d
            .get("year")
            .and_then(|y| y.as_str().map(String::from).or_else(|| y.as_i64().map(|n| n.to_string())));
        let rating = d
            .get("avg_rating")
            .and_then(Value::as_f64)
            .map(|r| format!("{r:.1}"));
        let desc = d
            .get("description")
            .and_then(|x| x.as_str().or_else(|| x.as_array().and_then(|a| a.first()).and_then(Value::as_str)))
            .map(strip_html);

        items.push(MediaItem {
            id: format!("archive:{ident}"),
            source: "Archive.org".into(),
            title,
            kind: MediaKind::Movie,
            year,
            rating,
            poster_url: Some(format!("https://archive.org/services/img/{ident}")),
            description: desc,
            genres: vec!["Free Full Movie".into(), "MP4".into()],
            direct_stream_url: None, // Resolved on click via Archive metadata API
            referer: None,
            user_agent: None,
            addon_manifest_url: None,
            external_url: Some(format!("https://archive.org/details/{ident}")),
            backdrop_url: None,
            runtime: None,
            trailer_url: None,
            playable: true,
        });
        if items.len() >= 24 {
            break;
        }
    }
    Ok(items)
}

fn resolve_archive_streams(ident: &str, title: &str) -> Vec<StreamLink> {
    let url = format!("https://archive.org/metadata/{ident}");
    let Ok(resp) = agent().get(&url).call() else {
        return Vec::new();
    };
    let Ok(text) = resp.into_body().read_to_string() else {
        return Vec::new();
    };
    let Ok(val) = serde_json::from_str::<Value>(&text) else {
        return Vec::new();
    };
    let Some(files) = val.get("files").and_then(Value::as_array) else {
        return Vec::new();
    };

    let mut links = Vec::new();
    for f in files {
        let Some(name) = f.get("name").and_then(Value::as_str) else {
            continue;
        };
        if !name.to_lowercase().ends_with(".mp4") {
            continue;
        }
        let size_bytes: u64 = f
            .get("size")
            .and_then(|s| s.as_str().and_then(|v| v.parse().ok()).or_else(|| s.as_u64()))
            .unwrap_or(0);
        if size_bytes < 5_000_000 {
            continue;
        }
        let mb = size_bytes / (1024 * 1024);
        let format_label = f
            .get("format")
            .and_then(Value::as_str)
            .unwrap_or("MP4");
        let stream_url = format!(
            "https://archive.org/download/{}/{}",
            url_encode(ident),
            url_encode(name)
        );
        links.push(StreamLink {
            title: format!("{title} ({format_label} • {mb} MB)"),
            url: stream_url,
            source_name: "Archive.org".into(),
            quality: Some(format!("{mb} MB MP4")),
            referer: None,
            user_agent: None,
            headers: Vec::new(),
            is_live: false,
            is_external: false,
        });
    }
    // Prefer fast-start smaller MP4 first for instant playback, keeping HD option right below
    links.sort_by_key(|l| {
        if l.url.to_lowercase().contains("512kb") {
            0usize
        } else {
            1usize
        }
    });
    links.truncate(4);
    links
}

fn fetch_cinemeta_movies(query: Option<&str>) -> Result<Vec<MediaItem>, String> {
    let url = match query {
        Some(q) => format!(
            "https://cinemeta-catalogs.strem.io/top/catalog/movie/top/search={}.json",
            url_encode(q)
        ),
        None => "https://cinemeta-catalogs.strem.io/top/catalog/movie/top.json".to_string(),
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
        .take(36)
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
                    .map(String::from),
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
                backdrop_url: m.get("background").and_then(Value::as_str).map(String::from),
                runtime: m.get("runtime").and_then(Value::as_str).map(String::from),
                trailer_url: None,
                playable: false,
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
        .take(36)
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
                .map(|v| format!("{v:.1}"));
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
                backdrop_url: show
                    .get("image")
                    .and_then(|i| i.get("original"))
                    .and_then(Value::as_str)
                    .map(String::from),
                runtime: show
                    .get("runtime")
                    .and_then(Value::as_i64)
                    .map(|m| format!("{m} min")),
                trailer_url: None,
                playable: false,
            })
        })
        .collect();
    Ok(items)
}

/// Uses AniList GraphQL API (200 OK, reliable — Jikan timed out).
fn fetch_anilist_anime(query: Option<&str>) -> Result<Vec<MediaItem>, String> {
    let gql = match query {
        Some(q) => json!({
            "query": "query ($search: String) { Page(perPage: 24) { media(search: $search, type: ANIME, sort: POPULARITY_DESC) { id title { english romaji } seasonYear averageScore episodes genres description(asHtml: false) siteUrl coverImage { large } } } }",
            "variables": { "search": q }
        }),
        None => json!({
            "query": "{ Page(perPage: 24) { media(type: ANIME, sort: TRENDING_DESC) { id title { english romaji } seasonYear averageScore episodes genres description(asHtml: false) siteUrl coverImage { large } } } }"
        }),
    };

    let body = serde_json::to_string(&gql).map_err(|e| e.to_string())?;
    let text = agent()
        .post("https://graphql.anilist.co")
        .header("Content-Type", "application/json")
        .header("Accept", "application/json")
        .send(body.as_bytes())
        .map_err(|e| format!("Anime API error: {e}"))?
        .into_body()
        .read_to_string()
        .map_err(|e| format!("Anime read error: {e}"))?;

    let val: Value = serde_json::from_str(&text).map_err(|e| format!("AniList JSON error: {e}"))?;
    let arr = val
        .get("data")
        .and_then(|d| d.get("Page"))
        .and_then(|p| p.get("media"))
        .and_then(Value::as_array)
        .ok_or_else(|| "Unexpected AniList response".to_string())?;

    let items = arr
        .iter()
        .filter_map(|a| {
            let id = a.get("id").and_then(Value::as_i64)?;
            let title_obj = a.get("title")?;
            let title = title_obj
                .get("english")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .or_else(|| title_obj.get("romaji").and_then(Value::as_str))?;
            let poster = a
                .get("coverImage")
                .and_then(|c| c.get("large"))
                .and_then(Value::as_str)
                .map(String::from);
            let rating = a
                .get("averageScore")
                .and_then(Value::as_f64)
                .map(|v| format!("{:.1}", v / 10.0));
            let year = a.get("seasonYear").and_then(Value::as_i64).map(|y| y.to_string());
            let genres = a
                .get("genres")
                .and_then(Value::as_array)
                .map(|g| g.iter().filter_map(Value::as_str).map(String::from).collect())
                .unwrap_or_default();
            let desc = a.get("description").and_then(Value::as_str).map(strip_html);

            Some(MediaItem {
                id: format!("anilist:{id}"),
                source: "AniList".into(),
                title: title.into(),
                kind: MediaKind::Anime,
                year,
                rating,
                poster_url: poster,
                description: desc,
                genres,
                direct_stream_url: None,
                referer: None,
                user_agent: None,
                addon_manifest_url: None,
                external_url: a.get("siteUrl").and_then(Value::as_str).map(String::from),
                backdrop_url: None,
                runtime: a
                    .get("episodes")
                    .and_then(Value::as_i64)
                    .map(|e| format!("{e} eps")),
                trailer_url: None,
                playable: false,
            })
        })
        .collect();
    Ok(items)
}

pub struct DetailFetchResult {
    pub description: Option<String>,
    pub backdrop_url: Option<String>,
    pub runtime: Option<String>,
    pub trailer_url: Option<String>,
    pub episodes: Vec<EpisodeItem>,
    pub streams: Vec<StreamLink>,
    pub error: Option<String>,
}

pub fn fetch_details(item: &MediaItem, addons: &[HttpAddon]) -> DetailFetchResult {
    let mut description = item.description.clone();
    let mut backdrop_url = item.backdrop_url.clone();
    let mut runtime = item.runtime.clone();
    let mut trailer_url = item.trailer_url.clone();
    let mut episodes = Vec::new();
    let mut streams = Vec::new();
    let mut error = None;

    if let Some(direct) = &item.direct_stream_url {
        let is_live = item.kind == MediaKind::Live || direct.contains(".m3u8");
        streams.push(StreamLink {
            title: item.title.clone(),
            url: direct.clone(),
            source_name: item.source.clone(),
            quality: if is_live { Some("LIVE HLS".into()) } else { None },
            referer: item.referer.clone(),
            user_agent: item.user_agent.clone(),
            headers: Vec::new(),
            is_live,
            is_external: false,
        });
    }

    if let Some(ident) = item.id.strip_prefix("archive:") {
        let resolved = resolve_archive_streams(ident, &item.title);
        if resolved.is_empty() {
            error = Some("No MP4 files found on Archive.org for this entry.".into());
        } else {
            streams.extend(resolved);
        }
    } else if let Some(raw_id) = item.id.strip_prefix("tvmaze:") {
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
                                    poster_url: None,
                                    runtime_mins: None,
                                    rating: None,
                                    dub_status: None,
                                    date_ms: None,
                                })
                            })
                            .collect();
                    }
                }
            }
            Err(e) => error = Some(format!("Failed to load episodes: {e}")),
        }
    } else if let Some(raw_id) = item.id.strip_prefix("imdb:") {
        let meta_type = match item.kind {
            MediaKind::Series => "series",
            _ => "movie",
        };
        let url = format!("https://cinemeta-live.strem.io/meta/{meta_type}/{raw_id}.json");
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
                        if backdrop_url.is_none() {
                            backdrop_url = meta
                                .get("background")
                                .and_then(Value::as_str)
                                .map(String::from);
                        }
                        if runtime.is_none() {
                            runtime = meta
                                .get("runtime")
                                .and_then(Value::as_str)
                                .map(String::from);
                        }
                        if trailer_url.is_none() {
                            trailer_url = meta
                                .get("trailers")
                                .and_then(Value::as_array)
                                .and_then(|arr| arr.first())
                                .and_then(|t| t.get("source"))
                                .and_then(Value::as_str)
                                .map(|id| format!("https://www.youtube.com/watch?v={id}"));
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
                                        poster_url: None,
                                        runtime_mins: None,
                                        rating: None,
                                        dub_status: None,
                                        date_ms: None,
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

    DetailFetchResult {
        description,
        backdrop_url,
        runtime,
        trailer_url,
        episodes,
        streams,
        error,
    }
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
            let (stream_url, is_external) = if let Some(u) = s.get("url").and_then(Value::as_str) {
                (u, false)
            } else if let Some(ext) = s.get("externalUrl").and_then(Value::as_str) {
                (ext, true)
            } else {
                continue;
            };
            let title = s
                .get("title")
                .or_else(|| s.get("description"))
                .and_then(Value::as_str)
                .unwrap_or(if is_external { "Open official link" } else { "Stream" })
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
            let is_live = !is_external && stream_url.contains(".m3u8");
            let quality = s
                .get("name")
                .and_then(Value::as_str)
                .map(String::from)
                .or_else(|| is_external.then(|| "Official Store".into()));

            out.push(StreamLink {
                title,
                url: stream_url.into(),
                source_name: addon.name.clone(),
                quality,
                referer,
                user_agent,
                headers: Vec::new(),
                is_live,
                is_external,
            });
        }
    }
    out
}

pub fn download_stream_to_disk(id: String, title: String, url: String, sender: EventSender) {
    let dir: PathBuf = downloads_dir();
    if let Err(e) = fs::create_dir_all(&dir) {
        sender.send(AppEvent::DownloadFinished {
            id,
            result: Err(format!("Could not create downloads folder: {e}")),
        });
        return;
    }
    let clean: String = title
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == ' ' || *c == '-' || *c == '_')
        .take(48)
        .collect();
    let ext = if url.to_lowercase().contains(".mkv") {
        "mkv"
    } else if url.to_lowercase().contains(".webm") {
        "webm"
    } else {
        "mp4"
    };
    let filename = format!("{}.{}", clean.trim().replace(' ', "_"), ext);
    let dest = dir.join(if filename == format!(".{ext}") {
        format!("stream.{ext}")
    } else {
        filename
    });

    let dl_agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(600)))
        .user_agent("StreamAny-Desktop/0.1 (Rust)")
        .build()
        .into();

    let resp = match dl_agent.get(&url).call() {
        Ok(r) => r,
        Err(e) => {
            sender.send(AppEvent::DownloadFinished {
                id,
                result: Err(format!("Download failed: {e}")),
            });
            return;
        }
    };
    let total = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<u64>().ok());

    let mut file = match File::create(&dest) {
        Ok(f) => f,
        Err(e) => {
            sender.send(AppEvent::DownloadFinished {
                id,
                result: Err(format!("File create error: {e}")),
            });
            return;
        }
    };

    let mut reader = resp.into_body().into_reader();
    let mut buf = [0u8; 32 * 1024];
    let mut done: u64 = 0;
    let mut last_emit = Instant::now();

    loop {
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                if let Err(e) = file.write_all(&buf[..n]) {
                    sender.send(AppEvent::DownloadFinished {
                        id,
                        result: Err(format!("Write error: {e}")),
                    });
                    return;
                }
                done += n as u64;
                if last_emit.elapsed() > Duration::from_millis(250) {
                    sender.send(AppEvent::DownloadProgress {
                        id: id.clone(),
                        downloaded: done,
                        total,
                    });
                    last_emit = Instant::now();
                }
            }
            Err(e) => {
                sender.send(AppEvent::DownloadFinished {
                    id,
                    result: Err(format!("Read error: {e}")),
                });
                return;
            }
        }
    }

    sender.send(AppEvent::DownloadProgress {
        id: id.clone(),
        downloaded: done,
        total: total.or(Some(done)),
    });
    sender.send(AppEvent::DownloadFinished {
        id,
        result: Ok(dest.to_string_lossy().into_owned()),
    });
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
                rating: m.get("imdbRating").and_then(Value::as_str).map(String::from),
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
                backdrop_url: m.get("background").and_then(Value::as_str).map(String::from),
                runtime: m.get("runtime").and_then(Value::as_str).map(String::from),
                trailer_url: None,
                playable: true,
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
                description: Some(format!("Live stream from {name}")),
                genres,
                direct_stream_url: Some(line.into()),
                referer: cur_referer.take(),
                user_agent: cur_ua.take(),
                addon_manifest_url: None,
                external_url: None,
                backdrop_url: None,
                runtime: None,
                trailer_url: None,
                playable: true,
            });
            if entries.len() >= 1500 {
                break;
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
        assert!(e.playable);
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
