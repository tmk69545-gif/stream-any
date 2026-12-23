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
    Extensions,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeMode {
    #[default]
    PureDark,
    Amoled,
    Light,
    Dracula,
    SilentBlue,
}

impl ThemeMode {
    pub const ALL: [ThemeMode; 5] = [
        ThemeMode::PureDark,
        ThemeMode::Amoled,
        ThemeMode::Light,
        ThemeMode::Dracula,
        ThemeMode::SilentBlue,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ThemeMode::PureDark => "Pure Dark",
            ThemeMode::Amoled => "AMOLED Black",
            ThemeMode::Light => "Light",
            ThemeMode::Dracula => "Dracula",
            ThemeMode::SilentBlue => "Silent Blue",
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
    Auto,
    Mpv,
    Vlc,
    Ffplay,
    Browser,
    Custom,
}

impl PlayerPreference {
    pub const ALL: [PlayerPreference; 6] = [
        PlayerPreference::Auto,
        PlayerPreference::Mpv,
        PlayerPreference::Vlc,
        PlayerPreference::Ffplay,
        PlayerPreference::Browser,
        PlayerPreference::Custom,
    ];

    pub fn label(self) -> &'static str {
        match self {
            PlayerPreference::Auto => "Auto (mpv → vlc → ffplay)",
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
    Movies,
    Series,
    Anime,
    Streams,
    Addons,
}

impl ContentCategory {
    pub const ALL: [ContentCategory; 5] = [
        ContentCategory::Movies,
        ContentCategory::Series,
        ContentCategory::Anime,
        ContentCategory::Streams,
        ContentCategory::Addons,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ContentCategory::Movies => "Movies",
            ContentCategory::Series => "Series",
            ContentCategory::Anime => "Anime",
            ContentCategory::Streams => "M3U / Streams",
            ContentCategory::Addons => "HTTP Addons",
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
            MediaKind::Live => "Live / IPTV",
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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StreamLink {
    pub title: String,
    pub url: String,
    pub source_name: String,
    pub quality: Option<String>,
    pub referer: Option<String>,
    pub user_agent: Option<String>,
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
    pub theme: ThemeMode,
    pub accent: AccentPreset,
    pub player: PlayerPreference,
    pub custom_player_path: String,
    pub max_image_cache_mb: usize,
    pub show_guide_banner: bool,
    pub prefer_low_ram_cards: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Amoled,
            accent: AccentPreset::Sapphire,
            player: PlayerPreference::Auto,
            custom_player_path: String::new(),
            max_image_cache_mb: 32,
            show_guide_banner: true,
            prefer_low_ram_cards: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PersistedState {
    pub settings: AppSettings,
    pub library: Vec<LibraryEntry>,
    pub history: Vec<MediaItem>,
    pub custom_repos: Vec<RepositoryInfo>,
    pub removed_builtin_repo_urls: Vec<String>,
    pub playlists: Vec<M3uPlaylist>,
    pub addons: Vec<HttpAddon>,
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
    DetailsLoaded {
        item_id: String,
        description: Option<String>,
        episodes: Vec<EpisodeItem>,
        streams: Vec<StreamLink>,
        error: Option<String>,
    },
    StreamsLoaded {
        item_id: String,
        streams: Result<Vec<StreamLink>, String>,
    },
    RepoLoaded {
        repo_url: String,
        result: Result<RepoFetchResult, String>,
    },
    PluginDownloaded {
        plugin_name: String,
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
    #[allow(dead_code)]
    Toast(String),
}
