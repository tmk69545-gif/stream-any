use std::collections::HashMap;
use serde::{Deserialize, Serialize};

pub const APP_NAME: &str = "Stream Any";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const GITHUB_REPO: &str = "tmk69545-gif/stream-any";
pub const GITHUB_RELEASES_URL: &str = "https://github.com/tmk69545-gif/stream-any/releases";
pub const SUPPORT_UPI_ID: &str = "8271390895@ybl";
pub const SUPPORT_UPI_URI: &str = "upi://pay?pa=8271390895@ybl&pn=Stream+Any&cu=INR";
pub const MEGIX_REPO_URL: &str =
    "https://raw.githubusercontent.com/SaurabhKaperwan/CSX/builds/CS.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NavTab {
    Home,
    Search,
    Library,
    Downloads,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsPage {
    Root,
    General,
    Player,
    UiThemes,
    UpdatesStorage,
    Extensions,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum VideoQuality {
    Auto,
    P240,
    P360,
    #[default]
    P480,
    P720,
    P1080,
    P1440,
    P2160,
}

impl VideoQuality {
    pub const ALL: [VideoQuality; 8] = [
        VideoQuality::Auto,
        VideoQuality::P2160,
        VideoQuality::P1440,
        VideoQuality::P1080,
        VideoQuality::P720,
        VideoQuality::P480,
        VideoQuality::P360,
        VideoQuality::P240,
    ];

    pub fn label(self) -> &'static str {
        match self {
            VideoQuality::Auto => "Auto (Match Source)",
            VideoQuality::P2160 => "2160p (4K UHD)",
            VideoQuality::P1440 => "1440p (2K QHD)",
            VideoQuality::P1080 => "1080p (Full HD)",
            VideoQuality::P720 => "720p (HD)",
            VideoQuality::P480 => "480p (SD • Low RAM)",
            VideoQuality::P360 => "360p (Data Saver)",
            VideoQuality::P240 => "240p (Ultra Low)",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            VideoQuality::Auto => "Auto",
            VideoQuality::P2160 => "4K",
            VideoQuality::P1440 => "1440p",
            VideoQuality::P1080 => "1080p",
            VideoQuality::P720 => "720p",
            VideoQuality::P480 => "480p",
            VideoQuality::P360 => "360p",
            VideoQuality::P240 => "240p",
        }
    }

    pub fn ram_hint(self) -> &'static str {
        match self {
            VideoQuality::Auto => "Adapts to source",
            VideoQuality::P2160 => "~33 MB/frame",
            VideoQuality::P1440 => "~15 MB/frame",
            VideoQuality::P1080 => "~8.3 MB/frame",
            VideoQuality::P720 => "~3.7 MB/frame",
            VideoQuality::P480 => "~1.6 MB/frame",
            VideoQuality::P360 => "~0.9 MB/frame",
            VideoQuality::P240 => "~0.4 MB/frame",
        }
    }

    pub fn dimensions(self) -> (usize, usize) {
        match self {
            VideoQuality::Auto => (1280, 720),
            VideoQuality::P2160 => (3840, 2160),
            VideoQuality::P1440 => (2560, 1440),
            VideoQuality::P1080 => (1920, 1080),
            VideoQuality::P720 => (1280, 720),
            VideoQuality::P480 => (854, 480),
            VideoQuality::P360 => (640, 360),
            VideoQuality::P240 => (426, 240),
        }
    }

    pub fn effective_dimensions(self, stream_quality: Option<&str>) -> (usize, usize) {
        match self {
            VideoQuality::Auto => stream_quality
                .and_then(Self::from_label)
                .map(|q| q.dimensions())
                .unwrap_or((1280, 720)),
            other => other.dimensions(),
        }
    }

    pub fn from_label(raw: &str) -> Option<Self> {
        let s = raw.to_ascii_lowercase();
        if s.contains("2160") || s.contains("uhd") {
            Some(VideoQuality::P2160)
        } else if s.contains("1440") || s.contains("qhd") {
            Some(VideoQuality::P1440)
        } else if s.contains("1080") || s.contains("fhd") {
            Some(VideoQuality::P1080)
        } else if s.contains("720") {
            Some(VideoQuality::P720)
        } else if s.contains("480") {
            Some(VideoQuality::P480)
        } else if s.contains("360") {
            Some(VideoQuality::P360)
        } else if s.contains("240") || s.contains("144") {
            Some(VideoQuality::P240)
        } else if s.contains("4k") && !s.contains("ds4k") {
            Some(VideoQuality::P2160)
        } else if s.contains("2k") {
            Some(VideoQuality::P1440)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeMode {
    #[default]
    Amoled,
    PureDark,
    Light,
    Dracula,
    SilentBlue,
    Lavender,
}

impl ThemeMode {
    pub const ALL: [ThemeMode; 6] = [
        ThemeMode::Amoled,
        ThemeMode::PureDark,
        ThemeMode::Light,
        ThemeMode::Dracula,
        ThemeMode::SilentBlue,
        ThemeMode::Lavender,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ThemeMode::Amoled => "AMOLED Black",
            ThemeMode::PureDark => "Pure Dark",
            ThemeMode::Light => "Light",
            ThemeMode::Dracula => "Dracula",
            ThemeMode::SilentBlue => "Silent Blue",
            ThemeMode::Lavender => "Lavender Dreams",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AccentPreset {
    #[default]
    Sapphire,
    Ocean,
    Amber,
    Sakura,
    Amethyst,
    Crimson,
    Emerald,
    Cyan,
}

impl AccentPreset {
    pub const ALL: [AccentPreset; 8] = [
        AccentPreset::Sapphire,
        AccentPreset::Ocean,
        AccentPreset::Amber,
        AccentPreset::Sakura,
        AccentPreset::Amethyst,
        AccentPreset::Crimson,
        AccentPreset::Emerald,
        AccentPreset::Cyan,
    ];

    pub fn label(self) -> &'static str {
        match self {
            AccentPreset::Sapphire => "Midnight Sapphire",
            AccentPreset::Ocean => "Ocean Glass",
            AccentPreset::Amber => "Solar Amber",
            AccentPreset::Sakura => "Sakura Prism",
            AccentPreset::Amethyst => "Royal Amethyst",
            AccentPreset::Crimson => "Crimson Ember",
            AccentPreset::Emerald => "Glacier Teal",
            AccentPreset::Cyan => "Obsidian Cyan",
        }
    }

    pub fn rgb(self) -> [u8; 3] {
        match self {
            AccentPreset::Sapphire => [0x00, 0x91, 0xFF],
            AccentPreset::Ocean => [0x00, 0xB4, 0xD8],
            AccentPreset::Amber => [0xFF, 0x9F, 0x0A],
            AccentPreset::Sakura => [0xFF, 0x37, 0x5F],
            AccentPreset::Amethyst => [0xBF, 0x5A, 0xF2],
            AccentPreset::Crimson => [0xFF, 0x45, 0x3A],
            AccentPreset::Emerald => [0x30, 0xD1, 0x58],
            AccentPreset::Cyan => [0x38, 0xBD, 0xF8],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PlayerPreference {
    #[default]
    Builtin,
    Auto,
    Mpv,
    Vlc,
    Ffplay,
    Browser,
    Custom,
}

impl PlayerPreference {
    pub const ALL: [PlayerPreference; 7] = [
        PlayerPreference::Builtin,
        PlayerPreference::Auto,
        PlayerPreference::Mpv,
        PlayerPreference::Vlc,
        PlayerPreference::Ffplay,
        PlayerPreference::Browser,
        PlayerPreference::Custom,
    ];

    pub fn label(self) -> &'static str {
        match self {
            PlayerPreference::Builtin => "Built-in Player (In-App FFmpeg)",
            PlayerPreference::Auto => "External Auto (mpv → vlc → ffplay)",
            PlayerPreference::Mpv => "mpv",
            PlayerPreference::Vlc => "VLC",
            PlayerPreference::Ffplay => "ffplay",
            PlayerPreference::Browser => "System / Browser",
            PlayerPreference::Custom => "Custom binary",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum ContentCategory {
    #[default]
    FreeMovies,
    Movies,
    Series,
    Anime,
    Streams,
    Addons,
}

impl ContentCategory {
    pub const ALL: [ContentCategory; 6] = [
        ContentCategory::FreeMovies,
        ContentCategory::Movies,
        ContentCategory::Series,
        ContentCategory::Anime,
        ContentCategory::Streams,
        ContentCategory::Addons,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ContentCategory::FreeMovies => "Free Movies",
            ContentCategory::Movies => "Trending",
            ContentCategory::Series => "Series",
            ContentCategory::Anime => "Anime",
            ContentCategory::Streams => "Streams",
            ContentCategory::Addons => "Addons",
        }
    }

    pub fn row_title(self) -> &'static str {
        match self {
            ContentCategory::FreeMovies => "Watch Now — Free Feature Movies",
            ContentCategory::Movies => "Trending Movies",
            ContentCategory::Series => "Popular Series",
            ContentCategory::Anime => "Top Anime",
            ContentCategory::Streams => "Custom Streams",
            ContentCategory::Addons => "HTTP Addon Catalogs",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MediaKind {
    Movie,
    Series,
    Anime,
    Live,
    DirectStream,
}

impl MediaKind {
    pub fn label(self) -> &'static str {
        match self {
            MediaKind::Movie => "Movie",
            MediaKind::Series => "Series",
            MediaKind::Anime => "Anime",
            MediaKind::Live => "LIVE",
            MediaKind::DirectStream => "Stream",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MediaItem {
    pub id: String,
    pub source: String,
    pub title: String,
    pub kind: MediaKind,
    pub year: Option<String>,
    pub rating: Option<String>,
    pub poster_url: Option<String>,
    pub description: Option<String>,
    pub genres: Vec<String>,
    pub direct_stream_url: Option<String>,
    pub referer: Option<String>,
    pub user_agent: Option<String>,
    pub addon_manifest_url: Option<String>,
    pub external_url: Option<String>,
    #[serde(default)]
    pub backdrop_url: Option<String>,
    #[serde(default)]
    pub runtime: Option<String>,
    #[serde(default)]
    pub trailer_url: Option<String>,
    #[serde(default)]
    pub playable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SeasonInfo {
    pub season: u32,
    pub name: Option<String>,
    pub display_season: Option<u32>,
}

impl SeasonInfo {
    pub fn label(&self) -> String {
        let num = self.display_season.unwrap_or(self.season);
        match self.name.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(n) if self.display_season.is_none() && n.to_ascii_lowercase().starts_with("season") => {
                n.to_string()
            }
            Some(n) => format!("Season {num} • {n}"),
            None => format!("Season {num}"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ActorInfo {
    pub name: String,
    pub role: Option<String>,
    pub image_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EpisodeItem {
    pub id: String,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub title: String,
    pub summary: Option<String>,
    pub air_date: Option<String>,
    pub direct_url: Option<String>,
    #[serde(default)]
    pub poster_url: Option<String>,
    #[serde(default)]
    pub runtime_mins: Option<u32>,
    #[serde(default)]
    pub rating: Option<String>,
    #[serde(default)]
    pub dub_status: Option<String>,
    #[serde(default)]
    pub date_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StreamLink {
    pub title: String,
    pub url: String,
    pub source_name: String,
    pub quality: Option<String>,
    pub referer: Option<String>,
    pub user_agent: Option<String>,
    #[serde(default)]
    pub headers: Vec<(String, String)>,
    #[serde(default)]
    pub is_live: bool,
    #[serde(default)]
    pub is_external: bool,
}

impl StreamLink {
    /// Returns a normalized quality tag (e.g., "4K", "1080p", "720p", "480p", "360p", "240p")
    /// parsed from `quality`, `title`, or `url`.
    pub fn quality_tag(&self) -> Option<String> {
        if let Some(q) = self.quality.as_deref().filter(|s| !s.trim().is_empty()) {
            if let Some(parsed) = VideoQuality::from_label(q) {
                return Some(parsed.short_label().to_string());
            }
            return Some(q.trim().to_string());
        }
        VideoQuality::from_label(&self.title)
            .or_else(|| VideoQuality::from_label(&self.url))
            .map(|q| q.short_label().to_string())
    }

    /// Numeric rank for sorting quality filters (higher = sharper).
    pub fn quality_rank(tag: &str) -> u32 {
        match VideoQuality::from_label(tag) {
            Some(VideoQuality::P2160) => 2160,
            Some(VideoQuality::P1440) => 1440,
            Some(VideoQuality::P1080) => 1080,
            Some(VideoQuality::P720) => 720,
            Some(VideoQuality::P480) => 480,
            Some(VideoQuality::P360) => 360,
            Some(VideoQuality::P240) => 240,
            Some(VideoQuality::Auto) | None => tag
                .trim_end_matches(|c: char| !c.is_ascii_digit())
                .parse::<u32>()
                .unwrap_or(0),
        }
    }

    /// Concise container/protocol badge (HLS, MKV, MP4, WEBM, ZIP, DASH, MAGNET, TORRENT, or HTTP).
    pub fn format_badge(&self) -> &'static str {
        let low = self.url.to_ascii_lowercase();
        let path = low.split(['?', '#']).next().unwrap_or(&low);
        if low.starts_with("magnet:") {
            "MAGNET"
        } else if path.ends_with(".torrent") {
            "TORRENT"
        } else if path.ends_with(".zip") {
            "ZIP"
        } else if path.ends_with(".rar") || path.ends_with(".7z") || path.ends_with(".tar") || path.ends_with(".tar.gz") {
            "ARC"
        } else if self.is_live || path.contains(".m3u8") || low.contains(".m3u8") {
            "HLS"
        } else if path.contains(".mkv") {
            "MKV"
        } else if path.contains(".webm") {
            "WEBM"
        } else if path.contains(".mp4") {
            "MP4"
        } else if path.contains(".mpd") {
            "DASH"
        } else {
            "HTTP"
        }
    }

    /// True when the link points to a compressed archive (e.g. BollyFlix HubCloud `.mkv.zip`)
    /// which FFmpeg/ExoPlayer cannot demux directly over HTTP and must be downloaded instead.
    pub fn is_archive(&self) -> bool {
        let low = self.url.to_ascii_lowercase();
        let path = low.split(['?', '#']).next().unwrap_or(&low);
        path.ends_with(".zip")
            || path.ends_with(".rar")
            || path.ends_with(".7z")
            || path.ends_with(".tar")
            || path.ends_with(".tar.gz")
    }

    /// True when the link can be handed directly to the built-in streaming player.
    pub fn is_directly_streamable(&self) -> bool {
        !self.is_external && !self.is_archive()
    }
}

/// External subtitle track returned by a CloudStream `.cs3` plugin (`SubtitleFile`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SubtitleTrack {
    pub lang: String,
    pub url: String,
    #[serde(default)]
    pub headers: Vec<(String, String)>,
    #[serde(default)]
    pub referer: Option<String>,
}

/// Audio or subtitle stream discovered inside an MKV/MP4/HLS container via `ffprobe`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmbeddedTrack {
    pub relative_index: usize,
    pub codec: String,
    pub lang: Option<String>,
    pub title: Option<String>,
    pub channels: Option<u32>,
    pub is_default: bool,
}

impl EmbeddedTrack {
    pub fn is_text_subtitle(&self) -> bool {
        matches!(
            self.codec.to_ascii_lowercase().as_str(),
            "subrip" | "srt" | "ass" | "ssa" | "webvtt" | "mov_text" | "text" | "ttml"
        )
    }

    pub fn display_label(&self, kind: &str) -> String {
        let mut parts: Vec<String> = Vec::new();
        if let Some(t) = self.title.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            parts.push(t.to_string());
        }
        if let Some(l) = self.lang.as_deref().map(str::trim).filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("und")) {
            let pretty = pretty_lang_code(l);
            if !parts.iter().any(|p| p.to_ascii_lowercase().contains(&pretty.to_ascii_lowercase())) {
                parts.push(pretty);
            }
        }
        if parts.is_empty() {
            parts.push(format!("{kind} Track {}", self.relative_index + 1));
        }
        if !self.codec.is_empty() {
            parts.push(self.codec.to_ascii_uppercase());
        }
        if let Some(ch) = self.channels.filter(|&c| c > 0) {
            let ch_lbl = match ch {
                1 => "Mono".to_string(),
                2 => "2.0".to_string(),
                6 => "5.1".to_string(),
                8 => "7.1".to_string(),
                n => format!("{n}ch"),
            };
            parts.push(ch_lbl);
        }
        if self.is_default {
            parts.push("Default".to_string());
        }
        parts.join(" • ")
    }
}

fn pretty_lang_code(raw: &str) -> String {
    match raw.to_ascii_lowercase().as_str() {
        "hin" | "hi" => "Hindi".into(),
        "eng" | "en" => "English".into(),
        "jpn" | "ja" => "Japanese".into(),
        "tam" | "ta" => "Tamil".into(),
        "tel" | "te" => "Telugu".into(),
        "mal" | "ml" => "Malayalam".into(),
        "kan" | "kn" => "Kannada".into(),
        "ben" | "bn" => "Bengali".into(),
        "mar" | "mr" => "Marathi".into(),
        "pan" | "pa" => "Punjabi".into(),
        "urd" | "ur" => "Urdu".into(),
        "kor" | "ko" => "Korean".into(),
        "chi" | "zho" | "zh" => "Chinese".into(),
        "spa" | "es" => "Spanish".into(),
        "fre" | "fra" | "fr" => "French".into(),
        "ger" | "deu" | "de" => "German".into(),
        "ita" | "it" => "Italian".into(),
        "por" | "pt" => "Portuguese".into(),
        "rus" | "ru" => "Russian".into(),
        "ara" | "ar" => "Arabic".into(),
        "ind" | "id" => "Indonesian".into(),
        "tha" | "th" => "Thai".into(),
        "vie" | "vi" => "Vietnamese".into(),
        _ => raw.to_ascii_uppercase(),
    }
}

/// Optional DNS-over-HTTPS provider matching CloudStream APK's `RequestsHelper.kt` + `DohProviders.kt`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DnsProvider {
    #[default]
    System,
    Cloudflare,
    Google,
    AdGuard,
    Quad9,
}

impl DnsProvider {
    pub const ALL: [DnsProvider; 5] = [
        DnsProvider::System,
        DnsProvider::Cloudflare,
        DnsProvider::Google,
        DnsProvider::AdGuard,
        DnsProvider::Quad9,
    ];

    pub fn label(self) -> &'static str {
        match self {
            DnsProvider::System => "System DNS (Off)",
            DnsProvider::Cloudflare => "Cloudflare (1.1.1.1)",
            DnsProvider::Google => "Google (8.8.8.8)",
            DnsProvider::AdGuard => "AdGuard DoH",
            DnsProvider::Quad9 => "Quad9 (9.9.9.9)",
        }
    }

    pub fn cli_value(self) -> &'static str {
        match self {
            DnsProvider::System => "system",
            DnsProvider::Cloudflare => "cloudflare",
            DnsProvider::Google => "google",
            DnsProvider::AdGuard => "adguard",
            DnsProvider::Quad9 => "quad9",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LibraryStatus {
    Watching,
    PlanToWatch,
    Completed,
    Favorite,
}

impl LibraryStatus {
    pub const ALL: [LibraryStatus; 4] = [
        LibraryStatus::Watching,
        LibraryStatus::PlanToWatch,
        LibraryStatus::Completed,
        LibraryStatus::Favorite,
    ];

    pub fn label(self) -> &'static str {
        match self {
            LibraryStatus::Watching => "Watching",
            LibraryStatus::PlanToWatch => "Plan to Watch",
            LibraryStatus::Completed => "Completed",
            LibraryStatus::Favorite => "Favorite",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryEntry {
    pub item: MediaItem,
    pub status: LibraryStatus,
    pub saved_at_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadItem {
    pub id: String,
    pub title: String,
    pub url: String,
    pub path: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub finished: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepositoryInfo {
    pub name: String,
    pub url: String,
    pub description: String,
    pub icon_url: Option<String>,
    #[serde(default)]
    pub builtin: bool,
    #[serde(default)]
    pub preinstalled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledPlugin {
    pub internal_name: String,
    pub name: String,
    pub repo_url: String,
    pub url: String,
    pub version: Option<i64>,
    pub file_path: String,
    pub file_size: u64,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

fn default_video_cache_mb() -> usize {
    512
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginEntry {
    pub name: String,
    pub internal_name: String,
    pub url: String,
    pub version: Option<i64>,
    pub description: Option<String>,
    pub authors: Vec<String>,
    pub language: Option<String>,
    pub tv_types: Vec<String>,
    pub status: Option<i64>,
    pub file_size: Option<u64>,
    pub preinstalled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepoFetchResult {
    pub repo_url: String,
    pub display_name: Option<String>,
    pub description: Option<String>,
    pub plugins: Vec<PluginEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct M3uPlaylist {
    pub name: String,
    pub source: String,
    pub entries: Vec<MediaItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HttpAddon {
    pub id: String,
    pub name: String,
    pub manifest_url: String,
    pub base_url: String,
    pub description: String,
    pub version: String,
    pub types: Vec<String>,
    pub catalog_types: Vec<(String, String)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseInfo {
    pub tag_name: String,
    pub html_url: String,
    pub body: String,
    pub has_newer: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub profile_name: String,
    pub theme: ThemeMode,
    pub accent: AccentPreset,
    pub player: PlayerPreference,
    pub video_quality: VideoQuality,
    #[serde(default = "default_true")]
    pub auto_switch_servers: bool,
    #[serde(default)]
    pub dns_provider: DnsProvider,
    pub custom_player_path: String,
    pub max_image_cache_mb: usize,
    #[serde(default = "default_true")]
    pub video_cache_enabled: bool,
    #[serde(default = "default_video_cache_mb")]
    pub video_cache_mb: usize,
    pub show_guide_banner: bool,
    #[serde(default)]
    pub support_prompt_dismissed: bool,
    pub prefer_low_ram_cards: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            profile_name: "Stream Any".to_string(),
            theme: ThemeMode::Amoled,
            accent: AccentPreset::Sapphire,
            player: PlayerPreference::Builtin,
            video_quality: VideoQuality::P480,
            auto_switch_servers: true,
            dns_provider: DnsProvider::System,
            custom_player_path: String::new(),
            max_image_cache_mb: 32,
            video_cache_enabled: true,
            video_cache_mb: 512,
            show_guide_banner: true,
            support_prompt_dismissed: false,
            prefer_low_ram_cards: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HomeTypeFilter {
    #[default]
    All,
    Movie,
    Series,
    Anime,
    Live,
}

impl HomeTypeFilter {
    pub const ALL: [HomeTypeFilter; 5] = [
        HomeTypeFilter::All,
        HomeTypeFilter::Movie,
        HomeTypeFilter::Series,
        HomeTypeFilter::Anime,
        HomeTypeFilter::Live,
    ];

    pub fn label(self) -> &'static str {
        match self {
            HomeTypeFilter::All => "All Types",
            HomeTypeFilter::Movie => "Movies",
            HomeTypeFilter::Series => "Series",
            HomeTypeFilter::Anime => "Anime",
            HomeTypeFilter::Live => "Live",
        }
    }

    pub fn matches(self, kind: MediaKind) -> bool {
        match self {
            HomeTypeFilter::All => true,
            HomeTypeFilter::Movie => kind == MediaKind::Movie,
            HomeTypeFilter::Series => kind == MediaKind::Series,
            HomeTypeFilter::Anime => kind == MediaKind::Anime,
            HomeTypeFilter::Live => kind == MediaKind::Live,
        }
    }

    pub fn matches_item(self, item: &MediaItem) -> bool {
        if self == HomeTypeFilter::All {
            return true;
        }
        let sec = item.genres.first().map(String::as_str).unwrap_or("");
        let eff = infer_media_kind(item.kind, &item.title, sec, &item.source);
        self.matches(eff)
    }

    /// True when a provider `mainPage` section name belongs to this type filter.
    pub fn matches_section_name(self, section_name: &str) -> bool {
        let s = section_name.trim().to_ascii_lowercase();
        match self {
            HomeTypeFilter::All => true,
            HomeTypeFilter::Anime => s.contains("anime") || s.contains("ova") || s.contains("animated") || s.contains("engsub"),
            HomeTypeFilter::Live => s == "live" || s.contains("livestream") || s.contains("live tv"),
            HomeTypeFilter::Series => {
                s.contains("series")
                    || s.contains("drama")
                    || s.contains("show")
                    || s.contains("netflix")
                    || s.contains("prime")
                    || s.contains("hotstar")
                    || s.contains("mx original")
                    || s.contains("on-going")
            }
            HomeTypeFilter::Movie => s.contains("movie") || s.contains("bollywood") || s.contains("hollywood") || s == "home" || s == "trending",
        }
    }
}

/// Infers accurate `MediaKind` from plugin type + section name + title keywords.
/// Needed because many CloudStream `.cs3` plugins emit `type = "Movie"` (or null -> Movie)
/// even for Anime, Web Series, K-Drama, and YouTube Live items!
pub fn infer_media_kind(raw_kind: MediaKind, title: &str, section: &str, provider: &str) -> MediaKind {
    if raw_kind != MediaKind::Movie {
        return raw_kind;
    }
    let s = section.trim().to_ascii_lowercase();
    let t = title.trim().to_ascii_lowercase();
    let p = provider.trim().to_ascii_lowercase();

    // 1. Live streams
    if s == "live"
        || s.contains("livestream")
        || s.contains("live tv")
        || t.contains("[live]")
        || t.contains("(live)")
        || t.contains("live stream")
        || t.contains("24/7 live")
    {
        return MediaKind::Live;
    }

    // 2. Anime
    if s.contains("anime")
        || s.contains("ova")
        || s.contains("animated")
        || p.contains("anime")
        || t.contains(" anime ")
        || t.ends_with(" anime")
    {
        return MediaKind::Anime;
    }

    // 3. Explicit Movie markers override OTT section heuristics (e.g. Netflix Full Movie)
    let explicit_movie = t.contains("full movie") || t.contains("bollywood movie") || t.contains("hollywood movie");
    let has_season_marker = t.contains("season ")
        || t.contains("(season")
        || t.contains("web series")
        || t.contains("web-series")
        || t.contains("tv-show")
        || t.contains("tv show")
        || t.contains("k-drama")
        || t.contains("k drama")
        || t.contains("complete series")
        || t.contains("all episodes")
        || t.contains("ep added")
        || t.contains("e01")
        || t.contains("ep01")
        || contains_season_ep_code(&t);

    if has_season_marker && !explicit_movie {
        return MediaKind::Series;
    }

    if !explicit_movie
        && (s.contains("web series")
            || s.contains("web-series")
            || s.contains("korean series")
            || s.contains("k drama")
            || s.contains("k-drama")
            || s.contains("asian drama")
            || s.contains("tv series")
            || s.contains("tv show"))
    {
        return MediaKind::Series;
    }

    raw_kind
}

fn contains_season_ep_code(lower_title: &str) -> bool {
    let bytes = lower_title.as_bytes();
    for i in 0..bytes.len().saturating_sub(2) {
        let prev_ok = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
        if !prev_ok {
            continue;
        }
        // Matches s01..s09, s1e.., e01..e99 followed by separator or end
        if bytes[i] == b's' && bytes[i + 1].is_ascii_digit() {
            let j = if i + 2 < bytes.len() && bytes[i + 2].is_ascii_digit() {
                i + 3
            } else {
                i + 2
            };
            if j < bytes.len() && (bytes[j] == b'e' || bytes[j] == b' ') && j >= i + 3 {
                return true;
            }
            if j + 1 < bytes.len() && bytes[j] == b'e' && bytes[j + 1].is_ascii_digit() {
                return true;
            }
        }
        if bytes[i] == b'e' && i + 2 < bytes.len() && bytes[i + 1].is_ascii_digit() && bytes[i + 2].is_ascii_digit() {
            let after_ok = i + 3 >= bytes.len() || !bytes[i + 3].is_ascii_alphanumeric();
            if after_ok && (lower_title.contains("added") || lower_title.contains("ep")) {
                return true;
            }
        }
    }
    false
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct CachedHomeSection {
    pub provider: String,
    pub name: String,
    pub data: String,
    pub items: Vec<MediaItem>,
    pub has_next: bool,
    pub page: u32,
    pub updated_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct HomeCache {
    pub providers: Vec<crate::cs3_bridge::Cs3ProviderInfo>,
    pub sections: Vec<CachedHomeSection>,
    pub updated_at: u64,
    #[serde(default)]
    pub provider_latency_ms: HashMap<String, u64>,
    #[serde(default)]
    pub provider_failures: HashMap<String, u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PlaybackProgress {
    pub position_secs: f64,
    pub duration_secs: Option<f64>,
    pub episode_key: Option<String>,
    pub episode_label: Option<String>,
    pub updated_at_secs: u64,
}

impl PlaybackProgress {
    pub fn fraction(&self) -> Option<f32> {
        let dur = self.duration_secs.filter(|d| d.is_finite() && *d > 10.0)?;
        Some((self.position_secs / dur).clamp(0.0, 1.0) as f32)
    }

    pub fn is_resumable(&self) -> bool {
        if !self.position_secs.is_finite() || self.position_secs < 5.0 {
            return false;
        }
        match self.fraction() {
            Some(f) => f < 0.95,
            None => true,
        }
    }

    pub fn is_completed(&self) -> bool {
        self.fraction().map(|f| f >= 0.94).unwrap_or(false)
    }

    pub fn remaining_label(&self) -> Option<String> {
        let dur = self.duration_secs.filter(|d| d.is_finite() && *d > 10.0)?;
        let rem = (dur - self.position_secs).max(0.0) as u64;
        if rem < 60 {
            Some(format!("{rem}s left"))
        } else if rem < 3600 {
            Some(format!("{}m left", (rem + 30) / 60))
        } else {
            Some(format!("{}h {}m left", rem / 3600, (rem % 3600) / 60))
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PersistedState {
    pub settings: AppSettings,
    pub library: Vec<LibraryEntry>,
    pub history: Vec<MediaItem>,
    pub downloads: Vec<DownloadItem>,
    pub installed_plugins: Vec<InstalledPlugin>,
    pub custom_repos: Vec<RepositoryInfo>,
    pub removed_builtin_repo_urls: Vec<String>,
    pub playlists: Vec<M3uPlaylist>,
    pub addons: Vec<HttpAddon>,
    #[serde(default)]
    pub search_history: Vec<String>,
    #[serde(default)]
    pub watched_episodes: Vec<String>,
    #[serde(default)]
    pub last_watched_ep: HashMap<String, String>,
    #[serde(default)]
    pub playback_progress: HashMap<String, PlaybackProgress>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_video_qualities_and_auto_dimensions() {
        assert_eq!(VideoQuality::from_label("4K UHD"), Some(VideoQuality::P2160));
        assert_eq!(VideoQuality::from_label("2160p"), Some(VideoQuality::P2160));
        assert_eq!(VideoQuality::from_label("1440p QHD"), Some(VideoQuality::P1440));
        assert_eq!(VideoQuality::from_label("1080p.DS4K"), Some(VideoQuality::P1080));
        assert_eq!(VideoQuality::from_label("720p"), Some(VideoQuality::P720));
        assert_eq!(VideoQuality::from_label("480p"), Some(VideoQuality::P480));
        assert_eq!(VideoQuality::from_label("360p"), Some(VideoQuality::P360));
        assert_eq!(VideoQuality::from_label("240p"), Some(VideoQuality::P240));
        assert_eq!(VideoQuality::Auto.effective_dimensions(Some("1080p")), (1920, 1080));
        assert_eq!(VideoQuality::Auto.effective_dimensions(Some("4K")), (3840, 2160));
        assert_eq!(VideoQuality::Auto.effective_dimensions(None), (1280, 720));
    }

    #[test]
    fn stream_link_extracts_quality_and_format() {
        let link = StreamLink {
            title: "Hub-Cloud Dark.S02E01.1080p.WEB-DL.mkv".into(),
            url: "https://cdn.example/video.mkv".into(),
            source_name: "Hub-Cloud".into(),
            quality: None,
            referer: None,
            user_agent: None,
            headers: Vec::new(),
            is_live: false,
            is_external: false,
        };
        assert_eq!(link.quality_tag().as_deref(), Some("1080p"));
        assert_eq!(link.format_badge(), "MKV");
        assert!(StreamLink::quality_rank("4K") > StreamLink::quality_rank("1080p"));
        assert!(StreamLink::quality_rank("1080p") > StreamLink::quality_rank("720p"));
    }

    #[test]
    fn app_settings_defaults_auto_switch_servers_true() {
        let legacy_json = r#"{"profile_name":"Test","theme":"Amoled","accent":"Sapphire","player":"Builtin","video_quality":"P720","custom_player_path":"","max_image_cache_mb":32,"show_guide_banner":false,"prefer_low_ram_cards":false}"#;
        let parsed: AppSettings = serde_json::from_str(legacy_json).expect("legacy settings parse");
        assert!(parsed.auto_switch_servers);
        assert!(parsed.video_cache_enabled);
        assert_eq!(parsed.video_cache_mb, 512);
    }

    #[test]
    fn infers_accurate_media_kinds_from_sections_and_titles() {
        assert_eq!(
            infer_media_kind(MediaKind::Movie, "Solo Leveling", "Anime", "MoviesDrive"),
            MediaKind::Anime
        );
        assert_eq!(
            infer_media_kind(MediaKind::Movie, "Attack on Titan", "Anime Series", "VegaMovies"),
            MediaKind::Anime
        );
        assert_eq!(
            infer_media_kind(
                MediaKind::Movie,
                "Dark (Season 2) 2017 (S02 Ep04 Added) NETFLIX Series 1080p",
                "Home",
                "MoviesDrive"
            ),
            MediaKind::Series
        );
        assert_eq!(
            infer_media_kind(
                MediaKind::Movie,
                "The Great Indian Kapil Show (Season 5) Hindi TV-Show [E14 Added]",
                "Home",
                "Rogmovies"
            ),
            MediaKind::Series
        );
        assert_eq!(
            infer_media_kind(
                MediaKind::Movie,
                "Nakhrewaalii (2026) Netflix: Full Movie 1080p",
                "Netflix",
                "Rogmovies"
            ),
            MediaKind::Movie
        );
        assert_eq!(
            infer_media_kind(MediaKind::Movie, "Lofi Girl Radio", "Live", "YouTube"),
            MediaKind::Live
        );
    }

    #[test]
    fn stream_link_detects_zip_archives_and_badges() {
        let zip = StreamLink {
            title: "HubCloud [BollyFlix]".into(),
            url: "https://cloud-dl.example.workers.dev/abc/Show S01E01 [BollyFlix].mkv.zip?bytes=123".into(),
            source_name: "HubCloud".into(),
            quality: Some("1080p".into()),
            referer: None,
            user_agent: None,
            headers: Vec::new(),
            is_live: false,
            is_external: false,
        };
        assert!(zip.is_archive());
        assert!(!zip.is_directly_streamable());
        assert_eq!(zip.format_badge(), "ZIP");

        let mkv = StreamLink {
            url: "https://cdn.example/video.mkv?sig=xyz".into(),
            ..zip.clone()
        };
        assert!(!mkv.is_archive());
        assert!(mkv.is_directly_streamable());
        assert_eq!(mkv.format_badge(), "MKV");

        let mag = StreamLink {
            url: "magnet:?xt=urn:btih:abc".into(),
            is_external: true,
            ..zip
        };
        assert!(!mag.is_directly_streamable());
        assert_eq!(mag.format_badge(), "MAGNET");
        assert_eq!(DnsProvider::Cloudflare.cli_value(), "cloudflare");
    }

    #[test]
    fn playback_progress_reports_resumable_and_completed() {
        let p = PlaybackProgress {
            position_secs: 600.0,
            duration_secs: Some(3600.0),
            episode_key: Some("ep1".into()),
            episode_label: Some("S01E01".into()),
            updated_at_secs: 100,
        };
        assert!(p.is_resumable());
        assert!(!p.is_completed());
        assert!((p.fraction().unwrap() - (1.0 / 6.0)).abs() < 0.001);
        assert_eq!(p.remaining_label().as_deref(), Some("50m left"));

        let done = PlaybackProgress {
            position_secs: 3500.0,
            duration_secs: Some(3600.0),
            ..p
        };
        assert!(!done.is_resumable());
        assert!(done.is_completed());

        let fresh = PlaybackProgress {
            position_secs: 2.0,
            duration_secs: Some(3600.0),
            ..done
        };
        assert!(!fresh.is_resumable());
    }
}

#[derive(Debug)]
pub enum AppEvent {
    CatalogLoaded {
        category: ContentCategory,
        items: Result<Vec<MediaItem>, String>,
    },
    SearchLoaded {
        query: String,
        source: String,
        items: Result<Vec<MediaItem>, String>,
    },
    SearchProviderLoaded {
        search_id: u64,
        provider: String,
        page: u32,
        elapsed_ms: u64,
        items: Result<(Vec<MediaItem>, bool), String>,
    },
    DetailsLoaded {
        item_id: String,
        description: Option<String>,
        backdrop_url: Option<String>,
        runtime: Option<String>,
        trailer_url: Option<String>,
        year: Option<String>,
        rating: Option<String>,
        show_status: Option<String>,
        content_rating: Option<String>,
        coming_soon: bool,
        tags: Vec<String>,
        seasons: Vec<SeasonInfo>,
        actors: Vec<ActorInfo>,
        recommendations: Vec<MediaItem>,
        episodes: Vec<EpisodeItem>,
        streams: Vec<StreamLink>,
        subtitles: Vec<SubtitleTrack>,
        movie_data: Option<(String, String)>,
        error: Option<String>,
    },
    StreamsLoaded {
        item_id: String,
        streams: Result<Vec<StreamLink>, String>,
        subtitles: Vec<SubtitleTrack>,
    },
    SubtitleCuesLoaded {
        req_id: u64,
        label: String,
        result: Result<Vec<crate::subtitles::SubtitleCue>, String>,
    },
    RepoLoaded {
        repo_url: String,
        result: Result<RepoFetchResult, String>,
    },
    PluginDownloaded {
        plugin: PluginEntry,
        repo_url: String,
        result: Result<(String, u64), String>,
    },
    DownloadProgress {
        id: String,
        downloaded: u64,
        total: Option<u64>,
    },
    DownloadFinished {
        id: String,
        result: Result<String, String>,
    },
    PlaylistLoaded {
        result: Result<M3uPlaylist, String>,
    },
    AddonInstalled {
        result: Result<HttpAddon, String>,
    },
    UpdateChecked {
        result: Result<ReleaseInfo, String>,
    },
    ImageLoaded {
        url: String,
        width: usize,
        height: usize,
        rgba: Vec<u8>,
    },
    ImageFailed {
        url: String,
    },
    Cs3PluginLoaded {
        internal_name: String,
        result: Result<crate::cs3_bridge::Cs3LoadResult, String>,
        providers: Vec<crate::cs3_bridge::Cs3ProviderInfo>,
    },
    Cs3FeedLoaded {
        provider: String,
        elapsed_ms: u64,
        result: Result<Vec<MediaItem>, String>,
    },
    Cs3SectionLoaded {
        provider: String,
        section_data: String,
        section_name: String,
        page: u32,
        elapsed_ms: u64,
        result: Result<crate::cs3_bridge::Cs3HomeSection, String>,
    },
}
