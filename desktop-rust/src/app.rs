use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use egui::{
    Align, Align2, Area, Button, Color32, Context, CornerRadius, FontFamily, FontId, Frame, Id,
    Layout, Margin, Mesh, Order, Pos2, Rect, RichText, ScrollArea, Sense, Shadow, Stroke,
    StrokeKind, TextEdit, Vec2,
};
use qrcode::{Color as QrColor, QrCode};

use crate::builtin_player::{BuiltinPlayer, extract_embedded_subtitle};
use crate::cs3_bridge::{Cs3Bridge, Cs3ProviderInfo};
use crate::icons::{Icon, draw_icon, icon_widget};
use crate::images::ImageCache;
use crate::memory::{format_bytes, process_rss_bytes};
use crate::models::{
    APP_NAME, APP_VERSION, AccentPreset, ActorInfo, AppEvent, CachedHomeSection, ContentCategory,
    DnsProvider, DownloadItem, EpisodeItem, GITHUB_RELEASES_URL, HomeCache, HomeTypeFilter,
    InstalledPlugin, LibraryEntry, LibraryStatus, MEGIX_REPO_URL, MediaItem, MediaKind, NavTab,
    PersistedState, PlaybackProgress, PlayerPreference, ReleaseInfo, RepoFetchResult,
    RepositoryInfo, SUPPORT_UPI_ID, SUPPORT_UPI_URI, SeasonInfo, SettingsPage, StreamLink,
    SubtitleTrack, ThemeMode, VideoQuality, infer_media_kind,
};
use crate::player::{DetectedPlayers, launch_external_stream};
use crate::providers::{
    check_github_update, download_stream_to_disk, fetch_addon_streams,
};
use crate::repos::{
    builtin_repositories, delete_plugin_file, download_plugin_file, megix_preinstalled_plugins,
    scan_downloaded_plugins,
};
use crate::storage::{
    clear_disk_cache, clear_video_cache, disk_cache_bytes, downloads_dir, load_home_cache,
    load_state, now_unix_secs, save_home_cache, save_state, save_state_bytes_async,
    video_cache_bytes,
};
use crate::stream_proxy::VideoCacheConfig;
use crate::subtitles::{SubtitleCue, active_cue_text, fetch_external_subtitle};
use crate::theme::{
    APK_DUB_BLUE, APK_IMDB_GOLD, APK_ONGOING_RED, APK_SUB_PINK, APK_SUPPORT_PINK, APK_TEST_PASS,
    APK_TEST_WARN, APK_TYPE_PURPLE, Palette,
};
use crate::worker::WorkerPool;
use crate::yuv_gl::{AspectMode, YuvGlRenderer};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ExtTab {
    Repos,
    Installed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LibFilter {
    All,
    Status(LibraryStatus),
    History,
}

#[derive(Debug, Clone)]
enum SearchProviderState {
    Loading,
    Done,
    Error(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum EpisodeSortMode {
    #[default]
    NumberAsc,
    NumberDesc,
    RatingDesc,
    DateNewest,
}

impl EpisodeSortMode {
    fn next(self) -> Self {
        match self {
            EpisodeSortMode::NumberAsc => EpisodeSortMode::NumberDesc,
            EpisodeSortMode::NumberDesc => EpisodeSortMode::RatingDesc,
            EpisodeSortMode::RatingDesc => EpisodeSortMode::DateNewest,
            EpisodeSortMode::DateNewest => EpisodeSortMode::NumberAsc,
        }
    }

    fn label(self) -> &'static str {
        match self {
            EpisodeSortMode::NumberAsc => "Sort: 1 → N",
            EpisodeSortMode::NumberDesc => "Sort: N → 1",
            EpisodeSortMode::RatingDesc => "Sort: Top Rated",
            EpisodeSortMode::DateNewest => "Sort: Newest",
        }
    }
}

struct DetailState {
    item: MediaItem,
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
    loading: bool,
    error: Option<String>,
}

fn bold_text(s: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(s)
        .font(FontId::new(size, FontFamily::Name("bold".into())))
        .color(color)
}

fn med_text(s: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(s)
        .font(FontId::new(size, FontFamily::Name("medium".into())))
        .color(color)
}

pub struct StreamAnyApp {
    state: PersistedState,
    palette: Palette,
    tab: NavTab,
    settings_page: SettingsPage,
    home_filter: Option<ContentCategory>,
    ext_tab: ExtTab,
    lib_filter: LibFilter,

    rx: mpsc::Receiver<AppEvent>,
    pool: WorkerPool,
    images: ImageCache,
    players: DetectedPlayers,
    app_logo: Option<egui::TextureHandle>,

    catalogs: HashMap<ContentCategory, Vec<MediaItem>>,
    catalog_loading: HashMap<ContentCategory, bool>,
    catalog_errors: HashMap<ContentCategory, String>,

    search_query: String,
    search_source: String,
    search_results: Vec<MediaItem>,
    search_loading: bool,
    search_error: Option<String>,
    search_id: u64,
    search_provider_results: HashMap<String, Vec<MediaItem>>,
    search_provider_status: HashMap<String, SearchProviderState>,
    search_provider_page: HashMap<String, u32>,
    search_provider_has_next: HashMap<String, bool>,
    search_tv_filter: HomeTypeFilter,
    search_grouped: bool,
    settings_search: String,

    quick_url: String,
    quick_title: String,
    quick_referer: String,
    show_quick_bar: bool,

    repo_cache: HashMap<String, RepoFetchResult>,
    repo_loading: HashMap<String, bool>,
    repo_errors: HashMap<String, String>,
    open_repo_url: Option<String>,
    plugin_downloading: HashSet<String>,
    plugin_lang_filter: String,
    repo_filter: String,
    plugin_filter: String,
    custom_repo_name: String,
    custom_repo_url: String,
    show_source_picker: bool,

    addon_url_input: String,
    addon_busy: bool,

    cs3: Cs3Bridge,
    cs3_providers: Vec<Cs3ProviderInfo>,
    cs3_loaded_plugins: HashMap<String, Vec<String>>,
    cs3_load_errors: HashMap<String, String>,
    cs3_loading: HashSet<String>,
    cs3_home_rows: HashMap<String, Vec<MediaItem>>,
    cs3_home_loading: HashSet<String>,
    cs3_home_errors: HashMap<String, String>,
    cs3_sections: HashMap<(String, String), CachedHomeSection>,
    cs3_sections_loading: HashSet<(String, String)>,
    cs3_sections_errors: HashMap<(String, String), String>,
    home_cs3_filter: Option<String>,
    home_type_filter: HomeTypeFilter,
    home_genre_filter: Option<String>,
    home_expanded_section: Option<(String, String, String)>,
    home_cache_updated_at: u64,
    home_cache_dirty: bool,
    home_last_cache_save: Instant,
    provider_latency_ms: HashMap<String, u64>,
    provider_failures: HashMap<String, u32>,
    show_home_plugins_expanded: bool,
    hero_index: usize,
    hero_last_tick: Instant,
    cs3_active_provider: Option<String>,
    cs3_search_query: String,
    cs3_feed_items: Vec<MediaItem>,
    cs3_feed_loading: bool,
    cs3_feed_error: Option<String>,

    detail: Option<DetailState>,
    detail_quality_filter: Option<String>,
    detail_show_all_episodes: bool,
    detail_dub_filter: Option<String>,
    detail_season_filter: Option<u32>,
    detail_range_idx: usize,
    detail_ep_sort: EpisodeSortMode,
    detail_ep_search: String,
    auto_play_item: Option<MediaItem>,
    auto_resume_on_detail: bool,
    playing_item: Option<MediaItem>,
    playing_episode_key: Option<String>,
    playing_episode_label: Option<String>,
    playing_episodes_queue: Vec<(EpisodeItem, String)>,
    playing_episode_idx: usize,
    pending_episode_switch: bool,
    pending_resume_seek: Option<f64>,
    player_loading_next: Option<String>,
    auto_next_countdown_at: Option<Instant>,
    show_player_episodes: bool,
    show_player_subtitles: bool,
    show_player_audio: bool,
    player_subtitles: Vec<SubtitleTrack>,
    active_sub_key: Option<String>,
    active_sub_label: Option<String>,
    active_sub_cues: Vec<SubtitleCue>,
    sub_loading: bool,
    sub_error: Option<String>,
    sub_req_seq: u64,
    sub_offset_secs: f64,
    sub_font_size: f32,
    sub_filter: String,
    last_progress_save: Instant,
    player_queue: Vec<StreamLink>,
    player_queue_idx: usize,
    player_failed_servers: HashMap<String, String>,
    player_auto_tried: HashSet<String>,
    show_player_sources: bool,
    show_player_quality_menu: bool,
    show_player_speed_menu: bool,
    player_source_quality_filter: Option<String>,
    player_speed: f32,
    player_aspect: AspectMode,
    player_locked: bool,
    player_last_activity: Instant,
    seek_drag_secs: Option<f64>,
    yuv_renderer: Arc<Mutex<YuvGlRenderer>>,
    builtin_player: Option<BuiltinPlayer>,
    player_fullscreen: bool,
    last_fullscreen_cmd: Option<(bool, Instant)>,
    player_volume: f32,
    player_muted: bool,

    show_support: bool,
    support_tip_amount: Option<u32>,
    support_copied_at: Option<Instant>,
    show_guide_modal: bool,
    guide_step: usize,
    home_search_inline: String,
    lib_search_query: String,
    active_resume_secs: f64,
    nav_indicator_pos: f32,
    nav_indicator_vel: f32,
    main_scroll_y: f32,
    detail_scroll_y: f32,
    scroll_to_top_active: bool,
    page_enter_t: f32,
    last_shown_tab: NavTab,
    last_detail_id: Option<String>,
    last_hero_index: usize,
    hero_fade_t: f32,
    last_anim_time: Option<Instant>,
    last_anim_dt: f32,
    cached_storage: Option<(u64, u64, u64, Instant)>,
    editing_profile: bool,
    qr_matrix: Option<(usize, Vec<bool>)>,

    update_checking: bool,
    update_info: Option<ReleaseInfo>,
    update_error: Option<String>,

    rss_bytes: Option<u64>,
    last_rss_poll: Instant,

    toast: Option<(String, Instant)>,
    last_applied_theme: (ThemeMode, AccentPreset),
    dirty_save: bool,
}

impl StreamAnyApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut state = load_state();
        if state.settings.profile_name.trim().is_empty() {
            state.settings.profile_name = "Stream Any".into();
        }
        // Sync any already-downloaded `.cs3` files in ~/Downloads/StreamAny/cs3-plugins/
        for disk in scan_downloaded_plugins() {
            if !state.installed_plugins.iter().any(|p| p.internal_name.eq_ignore_ascii_case(&disk.internal_name)) {
                state.installed_plugins.push(disk);
            }
        }
        state.installed_plugins.retain(|p| std::path::Path::new(&p.file_path).exists());
        let palette = Palette::build(state.settings.theme, state.settings.accent);
        palette.apply_to_egui(&cc.egui_ctx);

        let (tx, rx) = mpsc::channel();
        let pool = WorkerPool::new(4, tx, cc.egui_ctx.clone());
        let images = ImageCache::new(state.settings.max_image_cache_mb);
        let players = DetectedPlayers::detect();

        let app_logo = load_logo_texture(&cc.egui_ctx);
        let qr_matrix = build_qr_matrix(SUPPORT_UPI_URI);

        let mut repo_cache = HashMap::new();
        repo_cache.insert(
            MEGIX_REPO_URL.to_string(),
            RepoFetchResult {
                repo_url: MEGIX_REPO_URL.to_string(),
                display_name: Some("Megix Repo(Hindi & English)".into()),
                description: Some("Pre-installed catalog (5 bundled Android .cs3 plugins).".into()),
                plugins: megix_preinstalled_plugins(),
            },
        );

        let home_cache = load_home_cache();
        let cached_providers = home_cache.providers.clone();
        let mut cs3_home_rows: HashMap<String, Vec<MediaItem>> = HashMap::new();
        let mut cs3_sections: HashMap<(String, String), CachedHomeSection> = HashMap::new();
        for sec in home_cache.sections {
            if !sec.items.is_empty() {
                let row = cs3_home_rows.entry(sec.provider.clone()).or_default();
                for it in &sec.items {
                    if !row.iter().any(|x| x.id == it.id) {
                        row.push(it.clone());
                    }
                }
            }
            cs3_sections.insert((sec.provider.clone(), sec.data.clone()), sec);
        }
        let home_cache_updated_at = home_cache.updated_at;
        let provider_latency_ms = home_cache.provider_latency_ms;
        let provider_failures = home_cache.provider_failures;

        let show_guide_modal = state.settings.show_guide_banner;
        let show_support = !show_guide_modal && !state.settings.support_prompt_dismissed;
        let last_applied_theme = (state.settings.theme, state.settings.accent);

        let mut app = Self {
            state,
            palette,
            tab: NavTab::Home,
            settings_page: SettingsPage::Root,
            home_filter: None,
            ext_tab: ExtTab::Repos,
            lib_filter: LibFilter::All,
            rx,
            pool,
            images,
            players,
            app_logo,
            catalogs: HashMap::new(),
            catalog_loading: HashMap::new(),
            catalog_errors: HashMap::new(),
            search_query: String::new(),
            search_source: "all".into(),
            search_results: Vec::new(),
            search_loading: false,
            search_error: None,
            search_id: 0,
            search_provider_results: HashMap::new(),
            search_provider_status: HashMap::new(),
            search_provider_page: HashMap::new(),
            search_provider_has_next: HashMap::new(),
            search_tv_filter: HomeTypeFilter::All,
            search_grouped: true,
            settings_search: String::new(),
            quick_url: String::new(),
            quick_title: String::new(),
            quick_referer: String::new(),
            show_quick_bar: false,
            repo_cache,
            repo_loading: HashMap::new(),
            repo_errors: HashMap::new(),
            open_repo_url: None,
            plugin_downloading: HashSet::new(),
            plugin_lang_filter: "All".into(),
            repo_filter: String::new(),
            plugin_filter: String::new(),
            custom_repo_name: String::new(),
            custom_repo_url: String::new(),
            show_source_picker: false,
            addon_url_input: String::new(),
            addon_busy: false,
            cs3: Cs3Bridge::new(),
            cs3_providers: cached_providers,
            cs3_loaded_plugins: HashMap::new(),
            cs3_load_errors: HashMap::new(),
            cs3_loading: HashSet::new(),
            cs3_home_rows,
            cs3_home_loading: HashSet::new(),
            cs3_home_errors: HashMap::new(),
            cs3_sections,
            cs3_sections_loading: HashSet::new(),
            cs3_sections_errors: HashMap::new(),
            home_cs3_filter: None,
            home_type_filter: HomeTypeFilter::All,
            home_genre_filter: None,
            home_expanded_section: None,
            home_cache_updated_at,
            home_cache_dirty: false,
            home_last_cache_save: Instant::now(),
            provider_latency_ms,
            provider_failures,
            show_home_plugins_expanded: false,
            hero_index: 0,
            hero_last_tick: Instant::now(),
            cs3_active_provider: None,
            cs3_search_query: String::new(),
            cs3_feed_items: Vec::new(),
            cs3_feed_loading: false,
            cs3_feed_error: None,
            detail: None,
            detail_quality_filter: None,
            detail_show_all_episodes: false,
            detail_dub_filter: None,
            detail_season_filter: None,
            detail_range_idx: 0,
            detail_ep_sort: EpisodeSortMode::NumberAsc,
            detail_ep_search: String::new(),
            auto_play_item: None,
            auto_resume_on_detail: false,
            playing_item: None,
            playing_episode_key: None,
            playing_episode_label: None,
            playing_episodes_queue: Vec::new(),
            playing_episode_idx: 0,
            pending_episode_switch: false,
            pending_resume_seek: None,
            player_loading_next: None,
            auto_next_countdown_at: None,
            show_player_episodes: false,
            show_player_subtitles: false,
            show_player_audio: false,
            player_subtitles: Vec::new(),
            active_sub_key: None,
            active_sub_label: None,
            active_sub_cues: Vec::new(),
            sub_loading: false,
            sub_error: None,
            sub_req_seq: 0,
            sub_offset_secs: 0.0,
            sub_font_size: 22.0,
            sub_filter: String::new(),
            last_progress_save: Instant::now(),
            player_queue: Vec::new(),
            player_queue_idx: 0,
            player_failed_servers: HashMap::new(),
            player_auto_tried: HashSet::new(),
            show_player_sources: false,
            show_player_quality_menu: false,
            show_player_speed_menu: false,
            player_source_quality_filter: None,
            player_speed: 1.0,
            player_aspect: AspectMode::Fit,
            player_locked: false,
            player_last_activity: Instant::now(),
            seek_drag_secs: None,
            yuv_renderer: Arc::new(Mutex::new(YuvGlRenderer::new())),
            builtin_player: None,
            player_fullscreen: false,
            last_fullscreen_cmd: None,
            player_volume: 1.0,
            player_muted: false,
            show_support,
            support_tip_amount: None,
            support_copied_at: None,
            show_guide_modal,
            guide_step: 0,
            home_search_inline: String::new(),
            lib_search_query: String::new(),
            active_resume_secs: 0.0,
            nav_indicator_pos: 0.0,
            nav_indicator_vel: 0.0,
            main_scroll_y: 0.0,
            detail_scroll_y: 0.0,
            scroll_to_top_active: false,
            page_enter_t: 1.0,
            last_shown_tab: NavTab::Home,
            last_detail_id: None,
            last_hero_index: 0,
            hero_fade_t: 1.0,
            last_anim_time: None,
            last_anim_dt: 1.0 / 60.0,
            cached_storage: None,
            editing_profile: false,
            qr_matrix,
            update_checking: false,
            update_info: None,
            update_error: None,
            rss_bytes: process_rss_bytes(),
            last_rss_poll: Instant::now(),
            toast: None,
            last_applied_theme,
            dirty_save: false,
        };

        // Apply persisted DNS-over-HTTPS preference before starting cs3-host.
        let _ = app.cs3.set_dns(app.state.settings.dns_provider.cli_value());
        // Auto-load all enabled CloudStream .cs3 plugins on startup (no IPTV / non-CS catalogs!)
        app.auto_load_enabled_cs3();
        app
    }

    fn auto_load_enabled_cs3(&mut self) {
        if !Cs3Bridge::is_available() {
            return;
        }
        let targets: Vec<(String, String)> = self
            .state
            .installed_plugins
            .iter()
            .filter(|p| p.enabled && !self.cs3_loaded_plugins.contains_key(&p.internal_name) && !self.cs3_loading.contains(&p.internal_name))
            .map(|p| (p.internal_name.clone(), p.file_path.clone()))
            .collect();
        if targets.is_empty() {
            return;
        }
        for (iname, _) in &targets {
            self.cs3_loading.insert(iname.clone());
            self.cs3_load_errors.remove(iname);
        }
        let cs3 = self.cs3.clone();
        self.pool.spawn(move |sender| {
            for (iname, path) in targets {
                let result = cs3.load_plugin(&path);
                let providers = cs3.list_providers().unwrap_or_default();
                sender.send(AppEvent::Cs3PluginLoaded {
                    internal_name: iname,
                    result,
                    providers,
                });
            }
        });
    }

    fn load_home_for_provider(&mut self, provider: String) {
        self.load_home_for_provider_force(provider, true);
    }

    fn load_home_for_provider_force(&mut self, provider: String, force: bool) {
        let now = now_unix_secs();
        const CACHE_TTL_SECS: u64 = 1800; // 30 minutes stale-while-revalidate

        let pages = self
            .cs3_providers
            .iter()
            .find(|p| p.name == provider)
            .map(|p| p.main_pages.clone())
            .unwrap_or_default();

        if pages.is_empty() {
            let key = (provider.clone(), String::new());
            if !force {
                if let Some(cached) = self.cs3_sections.get(&key) {
                    if !cached.items.is_empty() && now.saturating_sub(cached.updated_at) < CACHE_TTL_SECS {
                        return;
                    }
                }
            }
            self.cs3_home_loading.insert(provider.clone());
            self.cs3_home_errors.remove(&provider);
            self.load_section_page(provider, String::new(), "Featured".to_string(), 1);
            return;
        }

        // Load up to 6 genre/category sections per provider automatically (remaining chips load on click!)
        let to_fetch: Vec<(String, String)> = pages
            .into_iter()
            .take(6)
            .filter(|mp| {
                if force {
                    return true;
                }
                let key = (provider.clone(), mp.data.clone());
                match self.cs3_sections.get(&key) {
                    Some(c) if !c.items.is_empty() && now.saturating_sub(c.updated_at) < CACHE_TTL_SECS => false,
                    _ => true,
                }
            })
            .map(|mp| (mp.data, mp.name))
            .collect();

        if to_fetch.is_empty() {
            return;
        }
        self.cs3_home_loading.insert(provider.clone());
        self.cs3_home_errors.remove(&provider);
        for (data, name) in to_fetch {
            self.load_section_page(provider.clone(), data, name, 1);
        }
    }

    fn load_section_page(&mut self, provider: String, section_data: String, section_name: String, page: u32) {
        let key = (provider.clone(), section_data.clone());
        if self.cs3_sections_loading.contains(&key) {
            return;
        }
        self.cs3_sections_loading.insert(key.clone());
        self.cs3_sections_errors.remove(&key);
        let cs3 = self.cs3.clone();
        self.pool.spawn(move |sender| {
            let t0 = Instant::now();
            let result = cs3.get_home_section(&provider, &section_data, &section_name, page);
            let elapsed_ms = t0.elapsed().as_millis().min(u64::MAX as u128) as u64;
            sender.send(AppEvent::Cs3SectionLoaded {
                provider,
                section_data,
                section_name,
                page,
                elapsed_ms,
                result,
            });
        });
    }

    fn record_provider_latency(&mut self, provider: &str, ok: bool, elapsed_ms: u64) {
        if ok {
            self.provider_failures.remove(provider);
            let ms = elapsed_ms.max(1);
            let next = match self.provider_latency_ms.get(provider).copied() {
                Some(prev) if prev > 0 => (prev.saturating_mul(3) + ms.saturating_mul(2)) / 5,
                _ => ms,
            };
            self.provider_latency_ms.insert(provider.to_string(), next);
        } else {
            let fails = self.provider_failures.entry(provider.to_string()).or_insert(0);
            *fails = fails.saturating_add(1).min(10);
            let penalty = elapsed_ms.max(8_000);
            let next = match self.provider_latency_ms.get(provider).copied() {
                Some(prev) if prev > 0 => prev.max(penalty),
                _ => penalty,
            };
            self.provider_latency_ms.insert(provider.to_string(), next);
        }
        self.home_cache_dirty = true;
    }

    /// Returns providers automatically ranked fastest-first (failing/timed-out providers sink last).
    fn sorted_providers(&self) -> Vec<Cs3ProviderInfo> {
        let mut out = self.cs3_providers.clone();
        out.sort_by(|a, b| {
            provider_sort_key(&a.name, &self.provider_latency_ms, &self.provider_failures)
                .cmp(&provider_sort_key(&b.name, &self.provider_latency_ms, &self.provider_failures))
        });
        out
    }

    fn sort_provider_names(&self, names: &mut [String]) {
        names.sort_by(|a, b| {
            provider_sort_key(a, &self.provider_latency_ms, &self.provider_failures)
                .cmp(&provider_sort_key(b, &self.provider_latency_ms, &self.provider_failures))
        });
    }

    fn provider_speed_badge(&self, name: &str) -> Option<(String, Color32)> {
        let fails = self.provider_failures.get(name).copied().unwrap_or(0);
        if fails > 0 {
            return Some((format!("FAIL {fails}×"), APK_ONGOING_RED));
        }
        let ms = self.provider_latency_ms.get(name).copied()?;
        if ms == 0 {
            return None;
        }
        let lbl = if ms < 1000 {
            format!("{ms}ms")
        } else {
            format!("{:.1}s", ms as f32 / 1000.0)
        };
        let color = if ms <= 1200 {
            APK_TEST_PASS
        } else if ms <= 3500 {
            APK_TEST_WARN
        } else {
            APK_ONGOING_RED
        };
        Some((lbl, color))
    }

    fn set_fullscreen(&mut self, ctx: &Context, on: bool) {
        self.player_fullscreen = on;
        self.last_fullscreen_cmd = Some((on, Instant::now()));
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(on));
        ctx.request_repaint();
    }

    fn sync_fullscreen_state(&mut self, ctx: &Context) {
        // Ignore stale compositor readings briefly while Wayland finishes async fullscreen transition.
        if let Some((_, at)) = self.last_fullscreen_cmd {
            if at.elapsed() < Duration::from_millis(450) {
                return;
            }
        }
        if let Some(actual) = ctx.input(|i| i.viewport().fullscreen) {
            if actual != self.player_fullscreen {
                self.player_fullscreen = actual;
                self.last_fullscreen_cmd = None;
            }
        }
    }

    fn flush_home_cache(&mut self) {
        let mut sections: Vec<CachedHomeSection> = self.cs3_sections.values().cloned().collect();
        sections.sort_by(|a, b| (&a.provider, &a.name).cmp(&(&b.provider, &b.name)));
        let cache = HomeCache {
            providers: self.cs3_providers.clone(),
            sections,
            updated_at: self.home_cache_updated_at,
            provider_latency_ms: self.provider_latency_ms.clone(),
            provider_failures: self.provider_failures.clone(),
        };
        let _ = save_home_cache(&cache);
        self.home_cache_dirty = false;
        self.home_last_cache_save = Instant::now();
    }

    fn all_repositories(&self) -> Vec<RepositoryInfo> {
        let mut out: Vec<RepositoryInfo> = builtin_repositories()
            .into_iter()
            .filter(|r| !self.state.removed_builtin_repo_urls.contains(&r.url))
            .collect();
        for custom in &self.state.custom_repos {
            if !out.iter().any(|r| r.url == custom.url) {
                out.push(custom.clone());
            }
        }
        out
    }

    fn notify(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    fn load_category(&mut self, _cat: ContentCategory, _force: bool) {
        // Non-CloudStream built-in catalogs removed; Home uses CloudStream .cs3 providers only.
    }

    fn video_cache_config(&self) -> VideoCacheConfig {
        VideoCacheConfig {
            enabled: self.state.settings.video_cache_enabled,
            max_bytes: (self.state.settings.video_cache_mb.clamp(64, 2048) as u64) * 1024 * 1024,
        }
    }

    fn run_search(&mut self) {
        let q = self.search_query.trim().to_string();
        if q.is_empty() {
            return;
        }
        let targets: Vec<String> = if self.search_source == "all" {
            self.cs3_providers.iter().map(|p| p.name.clone()).collect()
        } else {
            vec![self.search_source.clone()]
        };
        if targets.is_empty() {
            self.search_error = Some("No CloudStream providers loaded yet. Load a .cs3 plugin from Extensions first.".into());
            self.search_results.clear();
            self.search_provider_results.clear();
            self.search_provider_status.clear();
            return;
        }
        // Save non-empty search queries to persistent history (exact fragment_search.xml behavior)
        self.state.search_history.retain(|h| !h.eq_ignore_ascii_case(&q));
        self.state.search_history.insert(0, q.clone());
        self.state.search_history.truncate(16);
        self.dirty_save = true;

        self.search_id = self.search_id.wrapping_add(1);
        let sid = self.search_id;
        self.search_loading = true;
        self.search_error = None;
        self.search_results.clear();
        self.search_provider_results.clear();
        self.search_provider_status.clear();
        self.search_provider_page.clear();
        self.search_provider_has_next.clear();

        for prov in targets {
            self.search_provider_status.insert(prov.clone(), SearchProviderState::Loading);
            let cs3 = self.cs3.clone();
            let q_c = q.clone();
            self.pool.spawn(move |sender| {
                let t0 = Instant::now();
                let items = cs3.search_page(&prov, &q_c, 1);
                let elapsed_ms = t0.elapsed().as_millis().min(u64::MAX as u128) as u64;
                sender.send(AppEvent::SearchProviderLoaded {
                    search_id: sid,
                    provider: prov,
                    page: 1,
                    elapsed_ms,
                    items,
                });
            });
        }
    }

    fn load_more_search_provider(&mut self, provider: String) {
        let q = self.search_query.trim().to_string();
        if q.is_empty() {
            return;
        }
        let next_page = self.search_provider_page.get(&provider).copied().unwrap_or(1) + 1;
        let sid = self.search_id;
        self.search_provider_status.insert(provider.clone(), SearchProviderState::Loading);
        let cs3 = self.cs3.clone();
        self.pool.spawn(move |sender| {
            let t0 = Instant::now();
            let items = cs3.search_page(&provider, &q, next_page);
            let elapsed_ms = t0.elapsed().as_millis().min(u64::MAX as u128) as u64;
            sender.send(AppEvent::SearchProviderLoaded {
                search_id: sid,
                provider,
                page: next_page,
                elapsed_ms,
                items,
            });
        });
    }

    /// Round-robin interleave across providers ordered fastest-first (APK bundleSearch()).
    fn bundle_search_results(&self) -> Vec<MediaItem> {
        let mut lists: Vec<&Vec<MediaItem>> = Vec::new();
        for p in self.sorted_providers() {
            if let Some(items) = self.search_provider_results.get(&p.name) {
                if !items.is_empty() {
                    lists.push(items);
                }
            }
        }
        for (k, v) in &self.search_provider_results {
            if !self.cs3_providers.iter().any(|p| &p.name == k) && !v.is_empty() {
                lists.push(v);
            }
        }
        bundle_interleaved(&lists)
    }

    fn open_detail(&mut self, item: MediaItem) {
        self.open_detail_with_resume(item, false);
    }

    fn open_detail_with_resume(&mut self, item: MediaItem, auto_resume: bool) {
        self.auto_resume_on_detail = auto_resume;
        if auto_resume {
            self.auto_play_item = Some(item.clone());
        } else {
            self.auto_play_item = None;
        }
        self.pending_resume_seek = None;
        let initial_streams = item
            .direct_stream_url
            .clone()
            .map(|url| {
                let is_live = item.kind == MediaKind::Live || url.contains(".m3u8");
                vec![StreamLink {
                    title: item.title.clone(),
                    url,
                    source_name: item.source.clone(),
                    quality: if is_live { Some("LIVE HLS".into()) } else { None },
                    referer: item.referer.clone(),
                    user_agent: item.user_agent.clone(),
                    headers: Vec::new(),
                    is_live,
                    is_external: false,
                }]
            })
            .unwrap_or_default();

        self.detail_quality_filter = None;
        self.detail_show_all_episodes = false;
        self.detail_dub_filter = None;
        self.detail_season_filter = None;
        self.detail_range_idx = 0;
        self.detail_ep_sort = EpisodeSortMode::NumberAsc;
        self.detail_ep_search.clear();
        self.detail = Some(DetailState {
            description: item.description.clone(),
            backdrop_url: item.backdrop_url.clone(),
            runtime: item.runtime.clone(),
            trailer_url: item.trailer_url.clone(),
            year: item.year.clone(),
            rating: item.rating.clone(),
            show_status: None,
            content_rating: None,
            coming_soon: false,
            tags: item.genres.clone(),
            seasons: Vec::new(),
            actors: Vec::new(),
            recommendations: Vec::new(),
            item: item.clone(),
            episodes: Vec::new(),
            streams: initial_streams,
            subtitles: Vec::new(),
            movie_data: None,
            loading: true,
            error: None,
        });

        let cs3 = self.cs3.clone();
        let id = item.id.clone();
        self.pool.spawn(move |sender| {
            if let Some(rest) = item.id.strip_prefix("cs3:") {
                if let Some((provider, item_url)) = rest.split_once('|') {
                    match cs3.load_item(provider, item_url) {
                        Ok(res) => {
                            sender.send(AppEvent::DetailsLoaded {
                                item_id: id,
                                description: res.description.or(item.description),
                                backdrop_url: res.backdrop_url.or(item.backdrop_url),
                                runtime: res.runtime.or(item.runtime),
                                trailer_url: None,
                                year: res.year.or(item.year),
                                rating: res.rating.or(item.rating),
                                show_status: res.show_status,
                                content_rating: res.content_rating,
                                coming_soon: res.coming_soon,
                                tags: if res.tags.is_empty() { item.genres } else { res.tags },
                                seasons: res.seasons,
                                actors: res.actors,
                                recommendations: res.recommendations,
                                episodes: res.episodes,
                                streams: res.streams,
                                subtitles: res.subtitles,
                                movie_data: res.movie_data,
                                error: res.error,
                            });
                        }
                        Err(e) => {
                            sender.send(AppEvent::DetailsLoaded {
                                item_id: id,
                                description: item.description,
                                backdrop_url: item.backdrop_url,
                                runtime: item.runtime,
                                trailer_url: None,
                                year: item.year,
                                rating: item.rating,
                                show_status: None,
                                content_rating: None,
                                coming_soon: false,
                                tags: item.genres,
                                seasons: Vec::new(),
                                actors: Vec::new(),
                                recommendations: Vec::new(),
                                episodes: Vec::new(),
                                streams: Vec::new(),
                                subtitles: Vec::new(),
                                movie_data: None,
                                error: Some(e),
                            });
                        }
                    }
                    return;
                }
            }
            sender.send(AppEvent::DetailsLoaded {
                item_id: id,
                description: item.description,
                backdrop_url: item.backdrop_url,
                runtime: item.runtime,
                trailer_url: None,
                year: item.year,
                rating: item.rating,
                show_status: None,
                content_rating: None,
                coming_soon: false,
                tags: item.genres,
                seasons: Vec::new(),
                actors: Vec::new(),
                recommendations: Vec::new(),
                episodes: Vec::new(),
                streams: Vec::new(),
                subtitles: Vec::new(),
                movie_data: None,
                error: Some("Open this item from a loaded CloudStream provider.".into()),
            });
        });
    }

    fn resume_position_for(&self, item_id: &str, ep_key: Option<&str>) -> f64 {
        if let Some(ek) = ep_key {
            if let Some(p) = self.state.playback_progress.get(ek) {
                if p.is_resumable() {
                    return p.position_secs;
                }
            }
            return 0.0;
        }
        if let Some(p) = self.state.playback_progress.get(item_id) {
            if p.is_resumable() && p.episode_key.is_none() {
                return p.position_secs;
            }
        }
        0.0
    }

    fn record_playback_progress(&mut self, force: bool) {
        let Some(p) = &self.builtin_player else {
            return;
        };
        if p.link.is_live || !p.has_played_frame() || p.error.is_some() {
            return;
        }
        let pos = p.position_secs;
        let dur = p.duration_secs;
        if !pos.is_finite() || pos < 3.0 {
            return;
        }
        if !force && self.last_progress_save.elapsed() < Duration::from_secs(10) {
            return;
        }
        let Some(item) = self.playing_item.clone() else {
            return;
        };
        let ep_key = self.playing_episode_key.clone();
        let ep_label = self.playing_episode_label.clone();
        let now = now_unix_secs();
        let prog = PlaybackProgress {
            position_secs: pos,
            duration_secs: dur,
            episode_key: ep_key.clone(),
            episode_label: ep_label.clone(),
            updated_at_secs: now,
        };
        let completed = prog.is_completed();
        self.state.playback_progress.insert(item.id.clone(), prog.clone());
        if let Some(ek) = &ep_key {
            self.state.playback_progress.insert(ek.clone(), prog);
            self.state.last_watched_ep.insert(item.id.clone(), ek.clone());
            if completed && !self.state.watched_episodes.iter().any(|w| w == ek) {
                self.state.watched_episodes.push(ek.clone());
            }
        }
        self.push_history(item);
        self.last_progress_save = Instant::now();
        self.dirty_save = true;
    }

    fn build_dub_scoped_ep_queue(&self, item_id: &str, episodes: &[EpisodeItem]) -> Vec<(EpisodeItem, String)> {
        let dubs = collect_dub_statuses(episodes);
        let target_dub = self.detail_dub_filter.as_deref().or_else(|| {
            if dubs.iter().any(|x| x.eq_ignore_ascii_case("Subbed")) {
                Some("Subbed")
            } else {
                dubs.first().map(String::as_str)
            }
        });
        let mut q: Vec<(EpisodeItem, String)> = episodes
            .iter()
            .filter(|e| {
                if dubs.len() <= 1 {
                    return true;
                }
                match target_dub {
                    Some(df) => e
                        .dub_status
                        .as_deref()
                        .map(|x| x.eq_ignore_ascii_case(df))
                        .unwrap_or(false),
                    None => true,
                }
            })
            .cloned()
            .map(|e| {
                let k = episode_watch_key(item_id, &e);
                (e, k)
            })
            .collect();
        q.sort_by_key(|(e, _)| (e.season.unwrap_or(0), e.episode.unwrap_or(u32::MAX)));
        q
    }

    fn start_episode_switch(&mut self, target_idx: usize, force_start_over: bool) {
        let Some((ep, ep_key)) = self.playing_episodes_queue.get(target_idx).cloned() else {
            return;
        };
        let Some(rest) = ep.direct_url.as_deref().and_then(|u| u.strip_prefix("cs3link:")) else {
            self.notify("Episode has no playable CloudStream link.");
            return;
        };
        let Some((prov, data)) = rest.split_once('|') else {
            return;
        };
        self.record_playback_progress(true);
        let item_id = self
            .playing_item
            .as_ref()
            .map(|i| i.id.clone())
            .or_else(|| self.detail.as_ref().map(|d| d.item.id.clone()))
            .unwrap_or_default();
        let ep_badge = format_episode_badge(&ep);
        self.playing_episode_idx = target_idx;
        self.playing_episode_key = Some(ep_key.clone());
        self.playing_episode_label = Some(ep_badge.clone());
        self.pending_episode_switch = true;
        self.auto_next_countdown_at = None;
        self.show_player_episodes = false;
        self.player_loading_next = Some(format!("Loading {ep_badge} • {}…", truncate_chars(&ep.title, 32)));
        let resume_target = if force_start_over {
            0.0
        } else {
            self.resume_position_for(&item_id, Some(&ep_key))
        };
        self.active_resume_secs = resume_target;
        self.pending_resume_seek = Some(resume_target);
        if !item_id.is_empty() {
            self.state.last_watched_ep.insert(item_id.clone(), ep_key.clone());
            self.dirty_save = true;
        }
        if let Some(p) = &mut self.builtin_player {
            p.pause_keeping_proxy();
        }
        let cs3 = self.cs3.clone();
        let prov_s = prov.to_string();
        let data_s = data.to_string();
        self.pool.spawn(move |sender| {
            match cs3.load_links_with_subs(&prov_s, &data_s) {
                Ok((streams, subtitles)) => {
                    sender.send(AppEvent::StreamsLoaded {
                        item_id,
                        streams: Ok(streams),
                        subtitles,
                    });
                }
                Err(e) => {
                    sender.send(AppEvent::StreamsLoaded {
                        item_id,
                        streams: Err(e),
                        subtitles: Vec::new(),
                    });
                }
            }
        });
    }

    fn restart_builtin_keeping_proxy(
        &mut self,
        ctx: &Context,
        seek_to: f64,
        speed: f32,
        quality: VideoQuality,
        audio_idx_override: Option<usize>,
    ) {
        let Some(old) = self.builtin_player.as_mut() else {
            return;
        };
        let link = old.link.clone();
        let reused_proxy = old.take_proxy();
        let known_dur = old.duration_secs;
        let known_res = old.native_res.clone();
        let audio_idx = audio_idx_override.unwrap_or(old.audio_track_idx);
        let known_audio = old.audio_tracks.clone();
        let known_subs = old.embedded_subs.clone();
        old.stop_decoder_only();
        self.last_progress_save = Instant::now();
        let cache_cfg = self.video_cache_config();
        self.builtin_player = Some(BuiltinPlayer::start_with_proxy(
            link,
            quality,
            seek_to,
            speed,
            self.player_muted,
            self.player_volume,
            cache_cfg,
            Arc::clone(&self.yuv_renderer),
            ctx.clone(),
            reused_proxy,
            known_dur,
            known_res,
            audio_idx,
            known_audio,
            known_subs,
        ));
    }

    fn load_external_subtitle_track(&mut self, idx: usize) {
        let Some(track) = self.player_subtitles.get(idx).cloned() else {
            return;
        };
        self.sub_req_seq = self.sub_req_seq.wrapping_add(1);
        let req_id = self.sub_req_seq;
        self.active_sub_key = Some(format!("ext:{idx}"));
        self.active_sub_label = Some(track.lang.clone());
        self.active_sub_cues.clear();
        self.sub_loading = true;
        self.sub_error = None;
        let label = track.lang.clone();
        self.pool.spawn(move |sender| {
            let result = fetch_external_subtitle(&track.url, &track.headers, track.referer.as_deref());
            sender.send(AppEvent::SubtitleCuesLoaded { req_id, label, result });
        });
    }

    fn load_embedded_subtitle_track(&mut self, rel_idx: usize, label: String) {
        let Some(proxy_url) = self.builtin_player.as_ref().and_then(|p| p.local_proxy_url()) else {
            self.sub_error = Some("Local stream proxy unavailable for embedded subtitle extraction.".into());
            return;
        };
        self.sub_req_seq = self.sub_req_seq.wrapping_add(1);
        let req_id = self.sub_req_seq;
        self.active_sub_key = Some(format!("emb:{rel_idx}"));
        self.active_sub_label = Some(label.clone());
        self.active_sub_cues.clear();
        self.sub_loading = true;
        self.sub_error = None;
        self.pool.spawn(move |sender| {
            let result = extract_embedded_subtitle(&proxy_url, rel_idx);
            sender.send(AppEvent::SubtitleCuesLoaded { req_id, label, result });
        });
    }

    fn clear_active_subtitle(&mut self) {
        self.sub_req_seq = self.sub_req_seq.wrapping_add(1);
        self.active_sub_key = None;
        self.active_sub_label = None;
        self.active_sub_cues.clear();
        self.sub_loading = false;
        self.sub_error = None;
    }

    fn start_playback(&mut self, ctx: &Context, link: StreamLink, record_item: Option<&MediaItem>) {
        let mut active_item = record_item.cloned();
        if active_item.is_none() {
            active_item = self.detail.as_ref().map(|d| d.item.clone());
        }
        if let Some(item) = active_item.clone() {
            self.push_history(item.clone());
            self.playing_item = Some(item);
        }
        let explicit_seek = self.pending_resume_seek.take();
        let seek_secs = if link.is_live {
            0.0
        } else if let Some(s) = explicit_seek {
            s
        } else if let Some(item) = &self.playing_item {
            self.resume_position_for(&item.id, self.playing_episode_key.as_deref())
        } else {
            0.0
        };
        self.active_resume_secs = seek_secs;
        self.show_player_sources = false;
        self.show_player_quality_menu = false;
        self.show_player_episodes = false;
        self.show_player_subtitles = false;
        self.show_player_audio = false;
        self.player_loading_next = None;
        self.auto_next_countdown_at = None;
        self.pending_episode_switch = false;
        self.clear_active_subtitle();
        if let Some(d) = &self.detail {
            self.player_subtitles = d.subtitles.clone();
            if let Some(pos) = d.streams.iter().position(|s| s.url == link.url) {
                let same_queue = self.player_queue.len() == d.streams.len()
                    && self.player_queue.iter().zip(d.streams.iter()).all(|(a, b)| a.url == b.url);
                if !same_queue {
                    self.player_failed_servers.clear();
                    self.player_auto_tried.clear();
                    self.player_source_quality_filter = None;
                }
                self.player_queue = d.streams.clone();
                self.player_queue_idx = pos;
            } else if !self.player_queue.iter().any(|s| s.url == link.url) {
                self.player_failed_servers.clear();
                self.player_auto_tried.clear();
                self.player_source_quality_filter = None;
                self.player_queue = vec![link.clone()];
                self.player_queue_idx = 0;
            }
        } else if !self.player_queue.iter().any(|s| s.url == link.url) {
            self.player_failed_servers.clear();
            self.player_auto_tried.clear();
            self.player_source_quality_filter = None;
            self.player_queue = vec![link.clone()];
            self.player_queue_idx = 0;
        }
        if link.is_external {
            match open::that(&link.url) {
                Ok(_) => self.notify(format!("Opened {} in browser", link.source_name)),
                Err(e) => self.notify(format!("Could not open link: {e}")),
            }
            return;
        }
        match self.state.settings.player {
            PlayerPreference::Builtin => {
                if let Some(old) = &mut self.builtin_player {
                    old.stop();
                }
                self.player_last_activity = Instant::now();
                self.seek_drag_secs = None;
                self.show_player_speed_menu = false;
                self.last_progress_save = Instant::now();
                let cache_cfg = self.video_cache_config();
                if seek_secs >= 5.0 {
                    self.notify(format!("Resuming at {}", format_player_time(seek_secs)));
                }
                self.builtin_player = Some(BuiltinPlayer::start(
                    link,
                    self.state.settings.video_quality,
                    seek_secs,
                    self.player_speed,
                    self.player_muted,
                    self.player_volume,
                    cache_cfg,
                    Arc::clone(&self.yuv_renderer),
                    ctx.clone(),
                ));
            }
            pref => match launch_external_stream(
                &link,
                pref,
                &self.state.settings.custom_player_path,
                &self.players,
            ) {
                Ok(msg) => self.notify(msg),
                Err(err) => self.notify(err),
            },
        }
    }

    fn start_external(&mut self, link: &StreamLink) {
        match launch_external_stream(
            link,
            PlayerPreference::Auto,
            &self.state.settings.custom_player_path,
            &self.players,
        ) {
            Ok(msg) => self.notify(msg),
            Err(err) => self.notify(err),
        }
    }

    fn start_download(&mut self, title: String, url: String) {
        let id = format!("dl:{}:{}", now_unix_secs(), self.state.downloads.len());
        self.state.downloads.insert(
            0,
            DownloadItem {
                id: id.clone(),
                title: title.clone(),
                url: url.clone(),
                path: String::new(),
                downloaded_bytes: 0,
                total_bytes: None,
                finished: false,
                error: None,
            },
        );
        self.dirty_save = true;
        self.notify(format!("Downloading {title}…"));
        self.pool.spawn(move |sender| {
            download_stream_to_disk(id, title, url, sender);
        });
    }

    fn push_history(&mut self, item: MediaItem) {
        self.state.history.retain(|h| h.id != item.id);
        self.state.history.insert(0, item);
        self.state.history.truncate(80);
        self.dirty_save = true;
    }

    fn library_status_for(&self, id: &str) -> Option<LibraryStatus> {
        self.state
            .library
            .iter()
            .find(|e| e.item.id == id)
            .map(|e| e.status)
    }

    fn set_library_status(&mut self, item: MediaItem, status: LibraryStatus) {
        if let Some(entry) = self.state.library.iter_mut().find(|e| e.item.id == item.id) {
            if entry.status == status {
                let id = item.id;
                self.state.library.retain(|e| e.item.id != id);
                self.notify("Removed from Library");
            } else {
                entry.status = status;
                entry.saved_at_secs = now_unix_secs();
                self.notify(format!("Moved to {}", status.label()));
            }
        } else {
            self.state.library.insert(
                0,
                LibraryEntry {
                    item,
                    status,
                    saved_at_secs: now_unix_secs(),
                },
            );
            self.notify(format!("Saved to {}", status.label()));
        }
        self.dirty_save = true;
    }

    fn trigger_fetch_repo(&mut self, repo_url: String) {
        if *self.repo_loading.get(&repo_url).unwrap_or(&false) {
            return;
        }
        self.repo_loading.insert(repo_url.clone(), true);
        self.repo_errors.remove(&repo_url);
        self.pool.spawn(move |sender| {
            let result = crate::repos::fetch_repository(&repo_url);
            sender.send(AppEvent::RepoLoaded { repo_url, result });
        });
    }

    fn featured_items(&self) -> Vec<MediaItem> {
        let mut out = Vec::new();
        let pf = self.home_cs3_filter.as_deref();
        let gf = self.home_genre_filter.as_deref();
        let tf = self.home_type_filter;

        // First collect from matching sections when a genre or provider filter is active
        let ordered = self.sorted_providers();
        if pf.is_some() || gf.is_some() {
            for p in &ordered {
                if let Some(target_p) = pf {
                    if p.name != target_p {
                        continue;
                    }
                }
                for sec in self.cs3_sections.values() {
                    if sec.provider != p.name {
                        continue;
                    }
                    if let Some(target_g) = gf {
                        if !sec.name.eq_ignore_ascii_case(target_g) {
                            continue;
                        }
                    }
                    for it in sec.items.iter().filter(|it| tf.matches_item(it)).take(4) {
                        if !out.iter().any(|x: &MediaItem| x.id == it.id) {
                            out.push(it.clone());
                        }
                        if out.len() >= 8 {
                            return out;
                        }
                    }
                }
            }
            return out;
        }

        // Default "All Providers" Home: pick top items from fastest providers first
        for p in &ordered {
            if let Some(rows) = self.cs3_home_rows.get(&p.name) {
                for it in rows.iter().filter(|it| tf.matches_item(it)).take(2) {
                    if !out.iter().any(|x: &MediaItem| x.id == it.id) {
                        out.push(it.clone());
                    }
                    if out.len() >= 8 {
                        return out;
                    }
                }
            }
        }
        out
    }

    fn all_home_genres(&self) -> Vec<String> {
        let mut genres = Vec::new();
        for p in &self.cs3_providers {
            if let Some(pf) = self.home_cs3_filter.as_deref() {
                if p.name != pf {
                    continue;
                }
            }
            for mp in &p.main_pages {
                let n = mp.name.trim();
                if !n.is_empty() && !genres.iter().any(|g: &String| g.eq_ignore_ascii_case(n)) {
                    genres.push(n.to_string());
                }
            }
        }
        for sec in self.cs3_sections.values() {
            if let Some(pf) = self.home_cs3_filter.as_deref() {
                if sec.provider != pf {
                    continue;
                }
            }
            let n = sec.name.trim();
            if !n.is_empty() && !genres.iter().any(|g: &String| g.eq_ignore_ascii_case(n)) {
                genres.push(n.to_string());
            }
        }
        // Hide redundant lone "Home" / "Featured" chip when no distinct genre/category exists
        if genres.len() == 1
            && (genres[0].eq_ignore_ascii_case("home") || genres[0].eq_ignore_ascii_case("featured"))
        {
            genres.clear();
        }
        genres
    }

    fn all_loaded_home_items(&self) -> Vec<MediaItem> {
        let mut out = Vec::new();
        for rows in self.cs3_home_rows.values() {
            for it in rows {
                if !out.iter().any(|x: &MediaItem| x.id == it.id) {
                    out.push(it.clone());
                }
            }
        }
        out
    }

    fn drain_events(&mut self, ctx: &Context) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                AppEvent::CatalogLoaded { category, items } => {
                    self.catalog_loading.insert(category, false);
                    match items {
                        Ok(list) => {
                            self.catalogs.insert(category, list);
                            self.catalog_errors.remove(&category);
                        }
                        Err(e) => {
                            self.catalog_errors.insert(category, e);
                        }
                    }
                }
                AppEvent::SearchLoaded {
                    query,
                    source,
                    items,
                } => {
                    if query == self.search_query.trim() && source == self.search_source {
                        self.search_loading = false;
                        match items {
                            Ok(list) => {
                                self.search_results = list;
                                self.search_error = None;
                            }
                            Err(e) => {
                                self.search_error = Some(e);
                            }
                        }
                    }
                }
                AppEvent::SearchProviderLoaded {
                    search_id,
                    provider,
                    page,
                    elapsed_ms,
                    items,
                } => {
                    self.record_provider_latency(&provider, items.is_ok(), elapsed_ms);
                    if search_id == self.search_id {
                        match items {
                            Ok((list, has_next)) => {
                                self.search_provider_status.insert(provider.clone(), SearchProviderState::Done);
                                self.search_provider_page.insert(provider.clone(), page);
                                self.search_provider_has_next.insert(provider.clone(), has_next);
                                if page > 1 {
                                    let entry = self.search_provider_results.entry(provider).or_default();
                                    for it in list {
                                        if !entry.iter().any(|x| x.id == it.id) {
                                            entry.push(it);
                                        }
                                    }
                                } else {
                                    self.search_provider_results.insert(provider, list);
                                }
                            }
                            Err(e) => {
                                self.search_provider_status
                                    .insert(provider, SearchProviderState::Error(e));
                            }
                        }
                        self.search_results = self.bundle_search_results();
                        self.search_loading = self
                            .search_provider_status
                            .values()
                            .any(|s| matches!(s, SearchProviderState::Loading));
                        if !self.search_loading && self.search_results.is_empty() {
                            self.search_error = self.search_provider_status.iter().find_map(|(p, st)| {
                                if let SearchProviderState::Error(e) = st {
                                    Some(format!("{p}: {e}"))
                                } else {
                                    None
                                }
                            });
                        } else {
                            self.search_error = None;
                        }
                    }
                }
                AppEvent::DetailsLoaded {
                    item_id,
                    description,
                    backdrop_url,
                    runtime,
                    trailer_url,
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
                    movie_data,
                    error,
                } => {
                    let last_ep_key = self.state.last_watched_ep.get(&item_id).cloned();
                    if let Some(d) = &mut self.detail {
                        if d.item.id == item_id {
                            d.loading = false;
                            if description.is_some() {
                                d.description = description;
                            }
                            if backdrop_url.is_some() {
                                d.backdrop_url = backdrop_url;
                            }
                            if runtime.is_some() {
                                d.runtime = runtime;
                            }
                            if trailer_url.is_some() {
                                d.trailer_url = trailer_url;
                            }
                            if year.is_some() {
                                d.year = year;
                            }
                            if rating.is_some() {
                                d.rating = rating;
                            }
                            d.show_status = show_status;
                            d.content_rating = content_rating;
                            d.coming_soon = coming_soon;
                            if !tags.is_empty() {
                                d.tags = tags;
                            }
                            d.seasons = seasons;
                            d.actors = actors;
                            d.recommendations = recommendations;
                            d.episodes = episodes;
                            if movie_data.is_some() {
                                d.movie_data = movie_data;
                            }
                            if !streams.is_empty() {
                                d.streams = streams;
                            }
                            if !subtitles.is_empty() {
                                d.subtitles = subtitles;
                            }
                            let has_err = error.is_some();
                            d.error = error;

                            // Auto-select dub track (prefer Subbed) so Anime never duplicates Ep 1.
                            let dubs = collect_dub_statuses(&d.episodes);
                            let chosen_dub = if !dubs.is_empty() {
                                if dubs.iter().any(|x| x.eq_ignore_ascii_case("Subbed")) {
                                    Some("Subbed".to_string())
                                } else {
                                    Some(dubs[0].clone())
                                }
                            } else {
                                None
                            };
                            let ep_snapshot = d.episodes.clone();
                            let stream_snapshot = d.streams.clone();
                            let pending_item = d.item.clone();
                            self.detail_dub_filter = chosen_dub.clone();

                            // Auto-select last watched season or Season 1 when multiple seasons exist.
                            let scoped: Vec<&EpisodeItem> = ep_snapshot
                                .iter()
                                .filter(|e| {
                                    chosen_dub
                                        .as_deref()
                                        .map(|df| e.dub_status.as_deref().map(|x| x.eq_ignore_ascii_case(df)).unwrap_or(false))
                                        .unwrap_or(true)
                                })
                                .collect();
                            let avail_seasons = collect_season_numbers(&scoped);
                            if avail_seasons.len() > 1 {
                                let resume_season = last_ep_key.as_deref().and_then(|k| {
                                    ep_snapshot
                                        .iter()
                                        .find(|e| episode_watch_key(&item_id, e) == k)
                                        .and_then(|e| e.season)
                                });
                                self.detail_season_filter = resume_season
                                    .filter(|s| avail_seasons.contains(s))
                                    .or_else(|| Some(avail_seasons[0]));
                            } else {
                                self.detail_season_filter = None;
                            }
                            self.detail_range_idx = 0;

                            // If opened via Continue Watching, auto-resume the saved movie or episode right where left off!
                            if self.auto_resume_on_detail && !has_err {
                                self.auto_resume_on_detail = false;
                                let want_movie = !stream_snapshot.is_empty();
                                let want_series = !want_movie && !ep_snapshot.is_empty();
                                if want_movie {
                                    let pick = stream_snapshot
                                        .iter()
                                        .find(|s| s.is_directly_streamable())
                                        .or_else(|| stream_snapshot.first())
                                        .cloned();
                                    if let Some(first) = pick {
                                        let resume_at = self.resume_position_for(&item_id, None);
                                        self.playing_episode_key = None;
                                        self.playing_episode_label = None;
                                        self.playing_episodes_queue.clear();
                                        self.pending_resume_seek = Some(resume_at);
                                        self.auto_play_item = None;
                                        self.start_playback(ctx, first, Some(&pending_item));
                                    }
                                } else if want_series {
                                    let ep_queue = self.build_dub_scoped_ep_queue(&item_id, &ep_snapshot);
                                    let target_idx = last_ep_key
                                        .as_deref()
                                        .and_then(|rk| ep_queue.iter().position(|(_, k)| k == rk))
                                        .unwrap_or(0);
                                    if let Some((ep, ep_k)) = ep_queue.get(target_idx).cloned() {
                                        if let Some(rest) = ep.direct_url.as_deref().and_then(|u| u.strip_prefix("cs3link:")) {
                                            if let Some((prov, data)) = rest.split_once('|') {
                                                self.playing_item = Some(pending_item.clone());
                                                self.playing_episodes_queue = ep_queue;
                                                self.playing_episode_idx = target_idx;
                                                self.playing_episode_key = Some(ep_k.clone());
                                                self.playing_episode_label = Some(format_episode_badge(&ep));
                                                self.pending_resume_seek = Some(self.resume_position_for(&item_id, Some(&ep_k)));
                                                self.auto_play_item = Some(pending_item);
                                                if let Some(det) = &mut self.detail {
                                                    det.loading = true;
                                                }
                                                let cs3 = self.cs3.clone();
                                                let prov_s = prov.to_string();
                                                let data_s = data.to_string();
                                                self.pool.spawn(move |sender| {
                                                    match cs3.load_links_with_subs(&prov_s, &data_s) {
                                                        Ok((streams, subtitles)) => {
                                                            sender.send(AppEvent::StreamsLoaded {
                                                                item_id,
                                                                streams: Ok(streams),
                                                                subtitles,
                                                            });
                                                        }
                                                        Err(e) => {
                                                            sender.send(AppEvent::StreamsLoaded {
                                                                item_id,
                                                                streams: Err(e),
                                                                subtitles: Vec::new(),
                                                            });
                                                        }
                                                    }
                                                });
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                AppEvent::StreamsLoaded {
                    item_id,
                    streams,
                    subtitles,
                } => {
                    let mut launch_first: Option<(StreamLink, MediaItem)> = None;
                    let is_ep_switch = self.pending_episode_switch;
                    if let Some(d) = &mut self.detail {
                        if d.item.id == item_id {
                            d.loading = false;
                            match streams {
                                Ok(list) => {
                                    if list.is_empty() {
                                        let msg = "No playable stream links returned for this entry.".to_string();
                                        d.error = Some(msg.clone());
                                        self.notify(msg);
                                        self.auto_play_item = None;
                                        self.pending_episode_switch = false;
                                        self.player_loading_next = None;
                                    } else {
                                        d.error = None;
                                        d.subtitles = subtitles.clone();
                                        self.player_subtitles = subtitles;
                                        let want_auto = is_ep_switch || self.auto_play_item.is_some();
                                        if want_auto {
                                            let media_item = self
                                                .auto_play_item
                                                .take()
                                                .filter(|p| p.id == item_id)
                                                .or_else(|| self.playing_item.clone())
                                                .unwrap_or_else(|| d.item.clone());
                                            let pick = list
                                                .iter()
                                                .find(|s| s.is_directly_streamable())
                                                .or_else(|| list.first())
                                                .cloned();
                                            if let Some(first) = pick {
                                                launch_first = Some((first, media_item));
                                            }
                                        }
                                        d.streams = list;
                                    }
                                }
                                Err(e) => {
                                    d.error = Some(e.clone());
                                    self.auto_play_item = None;
                                    self.pending_episode_switch = false;
                                    self.player_loading_next = None;
                                    self.notify(e);
                                }
                            }
                        }
                    }
                    if let Some((link, media_item)) = launch_first {
                        self.player_failed_servers.clear();
                        self.player_auto_tried.clear();
                        self.start_playback(ctx, link, Some(&media_item));
                    }
                }
                AppEvent::SubtitleCuesLoaded {
                    req_id,
                    label,
                    result,
                } => {
                    if req_id == self.sub_req_seq {
                        self.sub_loading = false;
                        match result {
                            Ok(cues) => {
                                let count = cues.len();
                                self.active_sub_cues = cues;
                                self.sub_error = None;
                                self.notify(format!("Subtitle loaded: {label} ({count} cues)"));
                            }
                            Err(e) => {
                                self.active_sub_cues.clear();
                                self.sub_error = Some(e.clone());
                                self.notify(e);
                            }
                        }
                    }
                }
                AppEvent::RepoLoaded { repo_url, result } => {
                    self.repo_loading.insert(repo_url.clone(), false);
                    match result {
                        Ok(data) => {
                            let count = data.plugins.len();
                            self.repo_cache.insert(repo_url, data);
                            self.notify(format!("Loaded {count} plugin(s)"));
                        }
                        Err(e) => {
                            self.repo_errors.insert(repo_url, e);
                        }
                    }
                }
                AppEvent::PluginDownloaded {
                    plugin,
                    repo_url,
                    result,
                } => {
                    self.plugin_downloading.remove(&plugin.internal_name);
                    match result {
                        Ok((path, size)) => {
                            let label = plugin.name.clone();
                            let iname = plugin.internal_name.clone();
                            let path_clone = path.clone();
                            self.state.installed_plugins.retain(|p| {
                                !p.internal_name.eq_ignore_ascii_case(&plugin.internal_name)
                            });
                            self.state.installed_plugins.insert(
                                0,
                                InstalledPlugin {
                                    internal_name: plugin.internal_name,
                                    name: plugin.name,
                                    repo_url,
                                    url: plugin.url,
                                    version: plugin.version,
                                    file_path: path,
                                    file_size: size,
                                    enabled: true,
                                },
                            );
                            self.dirty_save = true;
                            // Auto-load newly downloaded .cs3 plugin immediately so it shows up on Home/Search
                            if Cs3Bridge::is_available() && !self.cs3_loading.contains(&iname) {
                                self.cs3_loading.insert(iname.clone());
                                self.cs3_load_errors.remove(&iname);
                                let cs3 = self.cs3.clone();
                                self.pool.spawn(move |sender| {
                                    let load_res = cs3.load_plugin(&path_clone);
                                    let providers = cs3.list_providers().unwrap_or_default();
                                    sender.send(AppEvent::Cs3PluginLoaded {
                                        internal_name: iname,
                                        result: load_res,
                                        providers,
                                    });
                                });
                            }
                            self.notify(format!("Downloaded & loading {label} ({})", format_bytes(size)));
                        }
                        Err(e) => self.notify(format!("Download failed: {e}")),
                    }
                }
                AppEvent::DownloadProgress {
                    id,
                    downloaded,
                    total,
                } => {
                    if let Some(item) = self.state.downloads.iter_mut().find(|d| d.id == id) {
                        item.downloaded_bytes = downloaded;
                        item.total_bytes = total;
                    }
                }
                AppEvent::DownloadFinished { id, result } => {
                    let mut msg = None;
                    if let Some(item) = self.state.downloads.iter_mut().find(|d| d.id == id) {
                        item.finished = true;
                        match result {
                            Ok(path) => {
                                item.path = path;
                                msg = Some(format!("Downloaded {}", item.title));
                            }
                            Err(e) => {
                                item.error = Some(e.clone());
                                msg = Some(e);
                            }
                        }
                        self.dirty_save = true;
                    }
                    if let Some(m) = msg {
                        self.notify(m);
                    }
                }
                AppEvent::PlaylistLoaded { result } => {
                    match result {
                        Ok(pl) => {
                            let count = pl.entries.len();
                            let name = pl.name.clone();
                            self.state.playlists.retain(|p| p.source != pl.source);
                            self.state.playlists.insert(0, pl);
                            self.dirty_save = true;
                            self.catalogs.remove(&ContentCategory::Streams);
                            self.notify(format!("Imported {count} stream(s) from {name}"));
                        }
                        Err(e) => self.notify(e),
                    }
                }
                AppEvent::AddonInstalled { result } => {
                    self.addon_busy = false;
                    match result {
                        Ok(addon) => {
                            let name = addon.name.clone();
                            self.state.addons.retain(|a| a.manifest_url != addon.manifest_url);
                            self.state.addons.insert(0, addon);
                            self.addon_url_input.clear();
                            self.dirty_save = true;
                            self.catalogs.remove(&ContentCategory::Addons);
                            self.notify(format!("Installed HTTP addon: {name}"));
                        }
                        Err(e) => self.notify(e),
                    }
                }
                AppEvent::UpdateChecked { result } => {
                    self.update_checking = false;
                    match result {
                        Ok(info) => {
                            self.update_info = Some(info);
                            self.update_error = None;
                        }
                        Err(e) => self.update_error = Some(e),
                    }
                }
                AppEvent::ImageLoaded {
                    url,
                    width,
                    height,
                    rgba,
                } => {
                    self.images.insert_loaded(ctx, url, width, height, rgba);
                }
                AppEvent::ImageFailed { url } => {
                    self.images.mark_failed(&url);
                }
                AppEvent::Cs3PluginLoaded {
                    internal_name,
                    result,
                    providers,
                } => {
                    self.cs3_loading.remove(&internal_name);
                    if !providers.is_empty() {
                        self.cs3_providers = providers;
                    }
                    match result {
                        Ok(info) => {
                            self.cs3_load_errors.remove(&internal_name);
                            let provs = info.providers.clone();
                            let label = if provs.is_empty() {
                                format!("Loaded {} (no MainAPI registered)", info.name)
                            } else {
                                format!("Loaded {} → {}", info.name, provs.join(", "))
                            };
                            self.cs3_loaded_plugins.insert(internal_name, provs.clone());
                            for p in provs {
                                if !self.cs3_home_loading.contains(&p) {
                                    self.load_home_for_provider_force(p, false);
                                }
                            }
                            self.home_cache_dirty = true;
                            self.notify(label);
                        }
                        Err(e) => {
                            self.cs3_load_errors.insert(internal_name.clone(), e.clone());
                            self.notify(format!("Failed loading {internal_name}: {e}"));
                        }
                    }
                }
                AppEvent::Cs3SectionLoaded {
                    provider,
                    section_data,
                    section_name,
                    page,
                    elapsed_ms,
                    result,
                } => {
                    self.record_provider_latency(&provider, result.is_ok(), elapsed_ms);
                    let key = (provider.clone(), section_data.clone());
                    self.cs3_sections_loading.remove(&key);
                    let still_loading_prov = self
                        .cs3_sections_loading
                        .iter()
                        .any(|(p, _)| p == &provider);
                    if !still_loading_prov {
                        self.cs3_home_loading.remove(&provider);
                    }
                    match result {
                        Ok(sec) => {
                            self.cs3_sections_errors.remove(&key);
                            self.cs3_home_errors.remove(&provider);
                            let now = now_unix_secs();
                            let merged = if page > 1 {
                                let mut prev = self
                                    .cs3_sections
                                    .get(&key)
                                    .cloned()
                                    .unwrap_or(CachedHomeSection {
                                        provider: provider.clone(),
                                        name: sec.name.clone(),
                                        data: section_data.clone(),
                                        items: Vec::new(),
                                        has_next: sec.has_next,
                                        page,
                                        updated_at: now,
                                    });
                                for it in &sec.items {
                                    if !prev.items.iter().any(|x| x.id == it.id) {
                                        prev.items.push(it.clone());
                                    }
                                }
                                prev.has_next = sec.has_next;
                                prev.page = page;
                                prev.updated_at = now;
                                prev
                            } else {
                                CachedHomeSection {
                                    provider: provider.clone(),
                                    name: if sec.name.is_empty() { section_name } else { sec.name },
                                    data: section_data,
                                    items: sec.items,
                                    has_next: sec.has_next,
                                    page: 1,
                                    updated_at: now,
                                }
                            };
                            let row = self.cs3_home_rows.entry(provider).or_default();
                            for it in &merged.items {
                                if !row.iter().any(|x| x.id == it.id) {
                                    row.push(it.clone());
                                }
                            }
                            self.cs3_sections.insert(key, merged);
                            self.home_cache_updated_at = now;
                            self.home_cache_dirty = true;
                        }
                        Err(e) => {
                            self.cs3_sections_errors.insert(key, e.clone());
                            if !self.cs3_home_rows.contains_key(&provider) {
                                self.cs3_home_errors.insert(provider, e);
                            }
                        }
                    }
                }
                AppEvent::Cs3FeedLoaded {
                    provider,
                    elapsed_ms,
                    result,
                } => {
                    self.record_provider_latency(&provider, result.is_ok(), elapsed_ms);
                    self.cs3_home_loading.remove(&provider);
                    match &result {
                        Ok(items) => {
                            self.cs3_home_rows.insert(provider.clone(), items.clone());
                            self.cs3_home_errors.remove(&provider);
                        }
                        Err(e) => {
                            self.cs3_home_errors.insert(provider.clone(), e.clone());
                        }
                    }
                    if self.cs3_active_provider.as_deref() == Some(provider.as_str()) {
                        self.cs3_feed_loading = false;
                        match result {
                            Ok(items) => {
                                self.cs3_feed_items = items;
                                self.cs3_feed_error = None;
                            }
                            Err(e) => {
                                self.cs3_feed_error = Some(e);
                            }
                        }
                    }
                }
            }
        }
    }

    fn sync_theme(&mut self, ctx: &Context) {
        let key = (self.state.settings.theme, self.state.settings.accent);
        if key != self.last_applied_theme {
            self.palette = Palette::build(key.0, key.1);
            self.palette.apply_to_egui(ctx);
            self.last_applied_theme = key;
        }
    }

    // =====================================================================
    // HOME SCREEN (exact APK HomeFragment.kt: Hero Carousel, Genres, Types,
    // Continue Watching, My List, Cached Rows, Shimmer, Load More, Random)
    // =====================================================================
    fn render_home(&mut self, ui: &mut egui::Ui, ctx: &Context) {
        let pal = self.palette;

        // Cinematic Hero Carousel with floating top Liquid Glass bar
        self.render_hero_banner(ui, ctx);
        ui.add_space(10.0);

        // Quick Play URL drawer
        if self.show_quick_bar {
            Frame::new()
                .inner_margin(Margin::symmetric(20, 0))
                .show(ui, |ui| {
                    self.render_quick_play_bar(ui, ctx);
                });
            ui.add_space(10.0);
        }

        // Row 1: CloudStream Provider Pills + Cache Status + Refresh All
        Frame::new()
            .inner_margin(Margin::symmetric(20, 0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let right_w = 210.0_f32;
                    let scroll_w = (ui.available_width() - right_w).max(160.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(scroll_w, 38.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ScrollArea::horizontal()
                                .id_salt("home_cat_pills")
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 8.0;
                                        let all_active = self.home_cs3_filter.is_none() && self.home_expanded_section.is_none();
                                        if glass_pill_btn(ui, "All Providers", None, pal, all_active) {
                                            self.home_cs3_filter = None;
                                            self.home_expanded_section = None;
                                            self.home_genre_filter = None;
                                        }
                                        let provs = self.sorted_providers();
                                        for p in provs {
                                            let active = self.home_cs3_filter.as_deref() == Some(p.name.as_str());
                                            let tip = self
                                                .provider_speed_badge(&p.name)
                                                .map(|(lbl, _)| format!("{} • {lbl}", p.name))
                                                .unwrap_or_else(|| p.name.clone());
                                            let resp = glass_pill_btn_resp(ui, &p.name, None, pal, active);
                                            if resp.on_hover_text(tip).clicked() {
                                                self.home_cs3_filter = Some(p.name.clone());
                                                self.home_expanded_section = None;
                                                self.home_genre_filter = None;
                                                self.load_home_for_provider_force(p.name, false);
                                            }
                                        }
                                        if glass_pill_btn(
                                            ui,
                                            &format!("Repos ({})", self.all_repositories().len()),
                                            Some(Icon::Extensions),
                                            pal,
                                            false,
                                        ) {
                                            self.tab = NavTab::Settings;
                                            self.settings_page = SettingsPage::Extensions;
                                            self.ext_tab = ExtTab::Repos;
                                        }
                                    });
                                });
                        },
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if glass_circle_icon_btn(ui, Icon::Refresh, 32.0, pal, false) {
                            let names: Vec<String> = self.cs3_providers.iter().map(|p| p.name.clone()).collect();
                            for n in names {
                                self.load_home_for_provider_force(n, true);
                            }
                            self.notify("Refreshing all Home categories…");
                        }
                        if self.home_cache_updated_at > 0 {
                            let age_s = now_unix_secs().saturating_sub(self.home_cache_updated_at);
                            let lbl = if age_s < 60 {
                                "CACHED • JUST NOW".to_string()
                            } else if age_s < 3600 {
                                format!("CACHED • {}M AGO", age_s / 60)
                            } else {
                                format!("CACHED • {}H AGO", age_s / 3600)
                            };
                            pill_badge(ui, &lbl, pal.elevated, pal.muted);
                        }
                    });
                });
            });
        ui.add_space(8.0);

        // Row 2: Type Filter Chips (exact tvtypes_chips_scroll.xml)
        Frame::new()
            .inner_margin(Margin::symmetric(20, 0))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                    for tf in HomeTypeFilter::ALL {
                        let active = self.home_type_filter == tf;
                        if glass_pill_btn(ui, tf.label(), None, pal, active) {
                            self.home_type_filter = tf;
                            self.home_expanded_section = None;
                            // Auto-load any uncached provider mainPages matching this type filter!
                            if tf != HomeTypeFilter::All {
                                let mut to_load: Vec<(String, String, String)> = Vec::new();
                                for p in self.sorted_providers() {
                                    if let Some(pf) = self.home_cs3_filter.as_deref() {
                                        if p.name != pf {
                                            continue;
                                        }
                                    }
                                    for mp in &p.main_pages {
                                        if tf.matches_section_name(&mp.name) {
                                            let key = (p.name.clone(), mp.data.clone());
                                            if !self.cs3_sections.contains_key(&key) {
                                                to_load.push((p.name.clone(), mp.data.clone(), mp.name.clone()));
                                            }
                                        }
                                    }
                                }
                                // If current single provider has no matching sections at all, keep filter active
                                // and let the user switch to All Providers in one click from the empty card.
                                for (prov, data, name) in to_load.into_iter().take(6) {
                                    self.load_section_page(prov, data, name, 1);
                                }
                            }
                        }
                    }
                });
            });
        ui.add_space(8.0);

        // Row 3: Dynamic Genre / Category Chips from loaded providers' real mainPages!
        let genres = self.all_home_genres();
        if !genres.is_empty() {
            Frame::new()
                .inner_margin(Margin::symmetric(20, 0))
                .show(ui, |ui| {
                    ScrollArea::horizontal()
                        .id_salt("home_genre_chips")
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                if glass_pill_btn(ui, "All Genres", None, pal, self.home_genre_filter.is_none()) {
                                    self.home_genre_filter = None;
                                    self.home_expanded_section = None;
                                }
                                for g in &genres {
                                    let active = self
                                        .home_genre_filter
                                        .as_deref()
                                        .map(|x| x.eq_ignore_ascii_case(g))
                                        .unwrap_or(false);
                                    if glass_pill_btn(ui, g, None, pal, active) {
                                        self.home_genre_filter = Some(g.clone());
                                        self.home_expanded_section = None;
                                        // On-demand fetch any matching uncached provider mainPage!
                                        let matches: Vec<(String, String, String)> = self
                                            .cs3_providers
                                            .iter()
                                            .filter(|p| {
                                                self.home_cs3_filter
                                                    .as_deref()
                                                    .map(|pf| pf == p.name)
                                                    .unwrap_or(true)
                                            })
                                            .flat_map(|p| {
                                                p.main_pages
                                                    .iter()
                                                    .filter(|mp| mp.name.eq_ignore_ascii_case(g))
                                                    .map(|mp| (p.name.clone(), mp.data.clone(), mp.name.clone()))
                                                    .collect::<Vec<_>>()
                                            })
                                            .collect();
                                        for (prov, data, name) in matches {
                                            if !self.cs3_sections.contains_key(&(prov.clone(), data.clone())) {
                                                self.load_section_page(prov, data, name, 1);
                                            }
                                        }
                                    }
                                }
                            });
                        });
                });
            ui.add_space(12.0);
        }

        // Expanded Section Grid View (with Load More pagination!)
        if let Some((exp_prov, exp_data, exp_name)) = self.home_expanded_section.clone() {
            let key = (exp_prov.clone(), exp_data.clone());
            let sec_opt = self.cs3_sections.get(&key).cloned();
            let loading = self.cs3_sections_loading.contains(&key);
            let err = self.cs3_sections_errors.get(&key).cloned();
            Frame::new()
                .inner_margin(Margin::symmetric(20, 0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if glass_circle_icon_btn(ui, Icon::Back, 32.0, pal, false) {
                            self.home_expanded_section = None;
                        }
                        ui.add_space(6.0);
                        ui.label(bold_text(format!("{exp_prov} • {exp_name}"), 19.0, pal.text));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if glass_circle_icon_btn(ui, Icon::Refresh, 32.0, pal, false) {
                                self.load_section_page(exp_prov.clone(), exp_data.clone(), exp_name.clone(), 1);
                            }
                        });
                    });
                    ui.add_space(10.0);
                    if let Some(sec) = sec_opt {
                        let filtered: Vec<MediaItem> = sec
                            .items
                            .iter()
                            .filter(|it| self.home_type_filter.matches_item(it))
                            .cloned()
                            .collect();
                        if filtered.is_empty() && !loading {
                            empty_card(ui, pal, "No items match this type filter in this category.");
                        } else {
                            self.render_media_grid(ui, &filtered);
                        }
                        ui.add_space(10.0);
                        if loading {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(RichText::new("Loading more titles…").color(pal.muted));
                            });
                        } else if sec.has_next {
                            ui.vertical_centered(|ui| {
                                if glass_pill_btn(
                                    ui,
                                    &format!("Load More (Page {})", sec.page + 1),
                                    Some(Icon::Plus),
                                    pal,
                                    true,
                                ) {
                                    self.load_section_page(
                                        exp_prov.clone(),
                                        exp_data.clone(),
                                        exp_name.clone(),
                                        sec.page + 1,
                                    );
                                }
                            });
                        }
                    } else if loading {
                        self.render_shimmer_row(ui, ctx, 6);
                    } else if let Some(e) = err {
                        ui.colored_label(APK_ONGOING_RED, e);
                    }
                });
            ui.add_space(20.0);
            return;
        }

        // Personal Rows matching APK HomeFragment.kt (Continue Watching + My List)
        if self.home_cs3_filter.is_none() && self.home_genre_filter.is_none() {
            let cw: Vec<MediaItem> = self
                .state
                .history
                .iter()
                .filter(|it| self.home_type_filter.matches_item(it))
                .take(15)
                .cloned()
                .collect();
            if !cw.is_empty() {
                self.render_local_home_row(ui, "Continue Watching", "HISTORY", &cw, LibFilter::History);
                ui.add_space(16.0);
            }
            let bm: Vec<MediaItem> = self
                .state
                .library
                .iter()
                .filter(|e| self.home_type_filter.matches_item(&e.item))
                .take(15)
                .map(|e| e.item.clone())
                .collect();
            if !bm.is_empty() {
                self.render_local_home_row(ui, "My List & Favorites", "BOOKMARKS", &bm, LibFilter::All);
                ui.add_space(16.0);
            }
        }

        // Genre / Category Carousels across loaded providers (auto-sorted fastest first!)
        let section_entries: Vec<(String, String, String)> = {
            let mut list: Vec<(String, String, String)> = Vec::new();
            for p in self.sorted_providers() {
                if let Some(pf) = self.home_cs3_filter.as_deref() {
                    if p.name != pf {
                        continue;
                    }
                }
                if p.main_pages.is_empty() {
                    if self.home_genre_filter.is_none() {
                        list.push((p.name.clone(), String::new(), "Featured".to_string()));
                    }
                } else {
                    for mp in p.main_pages.iter().take(12) {
                        if let Some(gf) = self.home_genre_filter.as_deref() {
                            if !mp.name.eq_ignore_ascii_case(gf) {
                                continue;
                            }
                        }
                        let key = (p.name.clone(), mp.data.clone());
                        if self.cs3_sections.contains_key(&key)
                            || self.cs3_sections_loading.contains(&key)
                            || self.home_genre_filter.is_some()
                            || self.home_cs3_filter.is_some()
                        {
                            list.push((p.name.clone(), mp.data.clone(), mp.name.clone()));
                        }
                    }
                }
            }
            // Fallback for cached sections whose provider isn't loaded yet
            for sec in self.cs3_sections.values() {
                if let Some(pf) = self.home_cs3_filter.as_deref() {
                    if sec.provider != pf {
                        continue;
                    }
                }
                if let Some(gf) = self.home_genre_filter.as_deref() {
                    if !sec.name.eq_ignore_ascii_case(gf) {
                        continue;
                    }
                }
                if !list.iter().any(|(p, d, _)| p == &sec.provider && d == &sec.data) {
                    list.push((sec.provider.clone(), sec.data.clone(), sec.name.clone()));
                }
            }
            list
        };

        let mut shown_any = false;
        for (prov, data, name) in section_entries {
            if self.render_cs3_section_row(ui, ctx, &prov, &data, &name) {
                shown_any = true;
                ui.add_space(16.0);
            }
        }

        if !shown_any && self.cs3_providers.iter().any(|p| self.cs3_home_loading.contains(&p.name)) {
            Frame::new()
                .inner_margin(Margin::symmetric(20, 0))
                .show(ui, |ui| {
                    ui.label(bold_text("Loading CloudStream categories…", 16.0, pal.text));
                    ui.add_space(8.0);
                    self.render_shimmer_row(ui, ctx, 6);
                });
            ui.add_space(16.0);
        } else if !shown_any && !self.cs3_providers.is_empty() {
            // Clear, actionable empty-filter state instead of dropping straight into plugins list
            let prov_txt = self.home_cs3_filter.as_deref().unwrap_or("loaded providers");
            let type_txt = self.home_type_filter.label();
            let genre_txt = self.home_genre_filter.as_deref();
            let msg = match (self.home_type_filter != HomeTypeFilter::All, genre_txt) {
                (true, Some(g)) => format!("No {type_txt} titles found under \"{g}\" in {prov_txt}."),
                (true, None) => format!("No {type_txt} titles found in {prov_txt} yet."),
                (false, Some(g)) => format!("No titles found under \"{g}\" in {prov_txt}."),
                (false, None) => format!("No titles loaded from {prov_txt} yet."),
            };
            Frame::new()
                .inner_margin(Margin::symmetric(20, 0))
                .show(ui, |ui| {
                    settings_card(ui, pal, "No Matching Titles", |ui| {
                        ui.label(RichText::new(msg).size(13.0).color(pal.muted));
                        ui.add_space(10.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                            if self.home_type_filter != HomeTypeFilter::All
                                && glass_pill_btn(ui, "Show All Types", None, pal, true)
                            {
                                self.home_type_filter = HomeTypeFilter::All;
                            }
                            if self.home_genre_filter.is_some()
                                && glass_pill_btn(ui, "Show All Genres", None, pal, false)
                            {
                                self.home_genre_filter = None;
                            }
                            if self.home_cs3_filter.is_some()
                                && glass_pill_btn(ui, "Show All Providers", None, pal, false)
                            {
                                self.home_cs3_filter = None;
                                self.home_genre_filter = None;
                            }
                            if glass_pill_btn(ui, "Refresh", Some(Icon::Refresh), pal, false) {
                                if let Some(p) = self.home_cs3_filter.clone() {
                                    self.load_home_for_provider_force(p, true);
                                } else {
                                    let names: Vec<String> = self.cs3_providers.iter().map(|p| p.name.clone()).collect();
                                    for n in names {
                                        self.load_home_for_provider_force(n, true);
                                    }
                                }
                            }
                        });
                    });
                });
            ui.add_space(16.0);
        }

        // Compact collapsible CloudStream plugins summary when providers are active
        // (auto-expanded when 0 providers loaded so onboarding is obvious!).
        Frame::new()
            .inner_margin(Margin::symmetric(20, 0))
            .show(ui, |ui| {
                self.render_home_cs3_plugins_card(ui);
            });
        ui.add_space(48.0);
    }

    fn render_local_home_row(
        &mut self,
        ui: &mut egui::Ui,
        title: &str,
        badge: &str,
        items: &[MediaItem],
        jump_filter: LibFilter,
    ) {
        let pal = self.palette;
        Frame::new()
            .inner_margin(Margin::symmetric(20, 0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(bold_text(title, 17.5, pal.text));
                    pill_badge(ui, badge, pal.accent.gamma_multiply(0.18), pal.accent);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(Button::new(med_text("See all", 12.0, pal.accent)).frame(false))
                            .clicked()
                        {
                            self.lib_filter = jump_filter;
                            self.tab = NavTab::Library;
                        }
                    });
                });
                ui.add_space(8.0);
                ScrollArea::horizontal()
                    .id_salt(("local_row", title))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 12.0;
                            let is_continue = jump_filter == LibFilter::History;
                            for item in items {
                                if self.render_poster_card(ui, item, 152.0, 224.0) {
                                    self.open_detail_with_resume(item.clone(), is_continue);
                                }
                            }
                        });
                    });
            });
    }

    fn render_shimmer_row(&self, ui: &mut egui::Ui, ctx: &Context, count: usize) {
        let pal = self.palette;
        let t = ui.input(|i| i.time) as f32;
        let pulse = 0.5 + 0.5 * (t * 3.0).sin();
        let fill = pal.surface.lerp_to_gamma(pal.elevated, pulse * 0.85);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            for _ in 0..count {
                let (r, _) = ui.allocate_exact_size(Vec2::new(152.0, 224.0), Sense::hover());
                ui.painter().rect_filled(r, CornerRadius::same(14), fill);
                ui.painter().rect_stroke(r, CornerRadius::same(14), Stroke::new(0.7, pal.hairline), StrokeKind::Inside);
            }
        });
        ctx.request_repaint_after(Duration::from_millis(120));
    }

    fn render_cs3_section_row(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &Context,
        prov_name: &str,
        section_data: &str,
        section_name: &str,
    ) -> bool {
        let pal = self.palette;
        let key = (prov_name.to_string(), section_data.to_string());
        let loading = self.cs3_sections_loading.contains(&key);
        let err = self.cs3_sections_errors.get(&key).cloned();
        let (has_sec, match_count, has_next, cur_page) = match self.cs3_sections.get(&key) {
            Some(s) => (
                true,
                s.items.iter().filter(|it| self.home_type_filter.matches_item(it)).count(),
                s.has_next,
                s.page,
            ),
            None => (false, 0, false, 1),
        };

        if has_sec && match_count == 0 && self.home_type_filter != HomeTypeFilter::All {
            return false;
        }

        // Vertically cull off-screen Home sections so 45+ hidden carousels never clone items,
        // lay out horizontal ScrollAreas, or draw fade meshes every frame!
        let approx_h = if match_count > 0 || loading { 268.0 } else { 64.0 };
        let cull_rect = Rect::from_min_size(ui.cursor().min, Vec2::new(ui.available_width(), approx_h));
        if !ui.is_rect_visible(cull_rect.expand(180.0)) {
            ui.allocate_space(Vec2::new(ui.available_width(), approx_h));
            return true;
        }

        let filtered: Vec<MediaItem> = self
            .cs3_sections
            .get(&key)
            .map(|s| {
                s.items
                    .iter()
                    .filter(|it| self.home_type_filter.matches_item(it))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();

        let heading = if section_name.eq_ignore_ascii_case("Featured") || section_name.is_empty() {
            prov_name.to_string()
        } else {
            format!("{section_name}")
        };

        Frame::new()
            .inner_margin(Margin::symmetric(20, 0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(bold_text(&heading, 17.5, pal.text));
                    pill_badge(
                        ui,
                        prov_name,
                        pal.accent.gamma_multiply(0.18),
                        pal.accent,
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if glass_circle_icon_btn(ui, Icon::Refresh, 28.0, pal, false) {
                            self.load_section_page(
                                prov_name.to_string(),
                                section_data.to_string(),
                                section_name.to_string(),
                                1,
                            );
                        }
                        if has_next && !loading && glass_pill_btn(ui, "+ More", None, pal, false) {
                            self.load_section_page(
                                prov_name.to_string(),
                                section_data.to_string(),
                                section_name.to_string(),
                                cur_page + 1,
                            );
                        }
                        if ui
                            .add(Button::new(med_text("See all", 12.0, pal.accent)).frame(false))
                            .clicked()
                        {
                            self.home_expanded_section = Some((
                                prov_name.to_string(),
                                section_data.to_string(),
                                section_name.to_string(),
                            ));
                            if !has_sec && !loading {
                                self.load_section_page(
                                    prov_name.to_string(),
                                    section_data.to_string(),
                                    section_name.to_string(),
                                    1,
                                );
                            }
                        }
                    });
                });
                ui.add_space(8.0);
                if loading && filtered.is_empty() {
                    self.render_shimmer_row(ui, ctx, 6);
                } else if let Some(e) = err.filter(|_| filtered.is_empty()) {
                    ui.colored_label(APK_ONGOING_RED, e);
                } else if filtered.is_empty() {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Not loaded yet — click Refresh or Load.").size(12.0).color(pal.muted));
                        if glass_pill_btn(ui, "Load", None, pal, true) {
                            self.load_section_page(
                                prov_name.to_string(),
                                section_data.to_string(),
                                section_name.to_string(),
                                1,
                            );
                        }
                    });
                } else {
                    ScrollArea::horizontal()
                        .id_salt(("cs3_sec", prov_name, section_data))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 12.0;
                                for item in &filtered {
                                    if self.render_poster_card(ui, item, 152.0, 224.0) {
                                        self.open_detail(item.clone());
                                    }
                                }
                            });
                        });
                }
            });
        true
    }

    fn render_home_cs3_plugins_card(&mut self, ui: &mut egui::Ui) {
        let pal = self.palette;
        let host_ok = Cs3Bridge::is_available();
        let mut load_one: Option<(String, String)> = None;
        let mut open_repos = false;
        let mut open_installed = false;
        let mut load_all = false;
        let mut browse_prov: Option<String> = None;

        let total_dl = self.state.installed_plugins.len();
        let loaded_cnt = self.cs3_loaded_plugins.len();
        let err_cnt = self.cs3_load_errors.len();
        let expanded = self.show_home_plugins_expanded || self.cs3_providers.is_empty();

        if !expanded {
            Frame::new()
                .fill(pal.card)
                .stroke(Stroke::new(0.85, pal.card_outer_rim))
                .corner_radius(CornerRadius::same(18))
                .inner_margin(Margin::symmetric(16, 11))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        icon_widget(ui, Icon::Extensions, 16.0, pal.accent, true);
                        ui.add_space(6.0);
                        ui.label(bold_text(
                            format!(
                                "{total_dl} Plugin(s) • {loaded_cnt} Loaded • {} Provider(s)",
                                self.cs3_providers.len()
                            ),
                            13.0,
                            pal.text,
                        ));
                        if err_cnt > 0 {
                            pill_badge(
                                ui,
                                &format!("{err_cnt} Issue{}", if err_cnt == 1 { "" } else { "s" }),
                                Color32::from_rgb(0xFF, 0x45, 0x3A).gamma_multiply(0.22),
                                Color32::from_rgb(0xFF, 0x69, 0x61),
                            );
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            if glass_pill_btn(ui, "Manage", Some(Icon::Folder), pal, false) {
                                open_installed = true;
                            }
                            if glass_pill_btn(ui, "Show Plugins", None, pal, false) {
                                self.show_home_plugins_expanded = true;
                            }
                        });
                    });
                });
            if open_installed {
                self.tab = NavTab::Settings;
                self.settings_page = SettingsPage::Extensions;
                self.ext_tab = ExtTab::Installed;
            }
            return;
        }

        settings_card(
            ui,
            pal,
            &format!(
                "Installed CloudStream Plugins ({}) • {} Active Provider(s)",
                total_dl,
                self.cs3_providers.len()
            ),
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if glass_pill_btn(ui, &format!("Browse Repos ({})", self.all_repositories().len()), Some(Icon::Extensions), pal, true) {
                        open_repos = true;
                    }
                    if glass_pill_btn(ui, "Manage Installed", Some(Icon::Folder), pal, false) {
                        open_installed = true;
                    }
                    if host_ok && self.cs3_loading.is_empty() && !self.state.installed_plugins.is_empty() {
                        if glass_pill_btn(ui, "Load All Enabled", Some(Icon::Refresh), pal, false) {
                            load_all = true;
                        }
                    }
                    if !self.cs3_providers.is_empty() && glass_pill_btn(ui, "Collapse", None, pal, false) {
                        self.show_home_plugins_expanded = false;
                    }
                });
                if !host_ok {
                    ui.add_space(6.0);
                    ui.colored_label(
                        Color32::from_rgb(0xFF, 0x9F, 0x0A),
                        format!("cs3-host status: {}", self.cs3.status_label()),
                    );
                }
                ui.add_space(8.0);
                if self.state.installed_plugins.is_empty() {
                    ui.label(
                        RichText::new("No .cs3 plugins downloaded yet. Click Browse Repos above to install CloudStream extensions.")
                            .size(12.0)
                            .color(pal.muted),
                    );
                } else {
                    for p in &self.state.installed_plugins {
                        let loaded_provs = self.cs3_loaded_plugins.get(&p.internal_name).cloned();
                        let is_loading = self.cs3_loading.contains(&p.internal_name);
                        let load_err = self.cs3_load_errors.get(&p.internal_name).cloned();
                        Frame::new()
                            .fill(pal.elevated)
                            .stroke(Stroke::new(0.75, pal.border))
                            .corner_radius(CornerRadius::same(12))
                            .inner_margin(Margin::symmetric(12, 8))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.horizontal_wrapped(|ui| {
                                            ui.label(bold_text(&p.name, 13.5, pal.text));
                                            if loaded_provs.is_some() {
                                                pill_badge(
                                                    ui,
                                                    "LOADED",
                                                    Color32::from_rgb(0x34, 0xC7, 0x59).gamma_multiply(0.22),
                                                    Color32::from_rgb(0x4C, 0xE0, 0x72),
                                                );
                                            } else if is_loading {
                                                pill_badge(ui, "LOADING", pal.accent.gamma_multiply(0.22), pal.accent);
                                            } else if load_err.is_some() {
                                                pill_badge(
                                                    ui,
                                                    "FAILED",
                                                    Color32::from_rgb(0xFF, 0x45, 0x3A).gamma_multiply(0.22),
                                                    Color32::from_rgb(0xFF, 0x69, 0x61),
                                                );
                                            }
                                        });
                                        if let Some(err) = load_err {
                                            ui.label(
                                                RichText::new(truncate_chars(&err, 140))
                                                    .size(11.0)
                                                    .color(Color32::from_rgb(0xFF, 0x69, 0x61)),
                                            );
                                        }
                                    });
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if let Some(provs) = loaded_provs {
                                            if let Some(first) = provs.first() {
                                                if glass_pill_btn(ui, "Open", Some(Icon::Play), pal, true) {
                                                    browse_prov = Some(first.clone());
                                                }
                                            }
                                        } else if is_loading {
                                            ui.spinner();
                                        } else if host_ok && glass_pill_btn(ui, "Load", Some(Icon::Refresh), pal, true) {
                                            load_one = Some((p.internal_name.clone(), p.file_path.clone()));
                                        }
                                    });
                                });
                            });
                        ui.add_space(5.0);
                    }
                }
            },
        );

        if open_repos {
            self.tab = NavTab::Settings;
            self.settings_page = SettingsPage::Extensions;
            self.ext_tab = ExtTab::Repos;
        } else if open_installed {
            self.tab = NavTab::Settings;
            self.settings_page = SettingsPage::Extensions;
            self.ext_tab = ExtTab::Installed;
        } else if load_all {
            self.auto_load_enabled_cs3();
        } else if let Some(prov) = browse_prov {
            self.home_cs3_filter = Some(prov.clone());
            if !self.cs3_home_rows.contains_key(&prov) {
                self.load_home_for_provider(prov);
            }
        } else if let Some((iname, path)) = load_one {
            self.cs3_loading.insert(iname.clone());
            self.cs3_load_errors.remove(&iname);
            let cs3 = self.cs3.clone();
            self.pool.spawn(move |sender| {
                let result = cs3.load_plugin(&path);
                let providers = cs3.list_providers().unwrap_or_default();
                sender.send(AppEvent::Cs3PluginLoaded {
                    internal_name: iname,
                    result,
                    providers,
                });
            });
        }
    }

    fn render_hero_banner(&mut self, ui: &mut egui::Ui, ctx: &Context) {
        let pal = self.palette;
        let width = ui.available_width();
        let height = 380.0_f32;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());

        let featured_list = self.featured_items();
        if !featured_list.is_empty() {
            if self.hero_index >= featured_list.len() {
                self.hero_index = 0;
            }
            let hovered = ui.rect_contains_pointer(rect);
            if !hovered && featured_list.len() > 1 && self.hero_last_tick.elapsed() >= Duration::from_secs(7) {
                self.hero_index = (self.hero_index + 1) % featured_list.len();
                self.hero_last_tick = Instant::now();
            }
            if featured_list.len() > 1 {
                ctx.request_repaint_after(Duration::from_secs(1));
            }
        }
        if self.hero_index != self.last_hero_index {
            self.last_hero_index = self.hero_index;
            self.hero_fade_t = 0.0;
        }
        if self.hero_fade_t < 1.0 {
            self.hero_fade_t = (self.hero_fade_t + self.last_anim_dt / 0.38).min(1.0);
            ctx.request_repaint();
        }
        let hero_ease = ease_out_cubic(self.hero_fade_t);
        let scroll_parallax = (self.main_scroll_y * 0.36).clamp(0.0, 128.0);
        let scroll_fade = (self.main_scroll_y / 380.0).clamp(0.0, 1.0);
        let featured = featured_list.get(self.hero_index).cloned();
        let painter = ui.painter();

        // Full-bleed aspect-cover backdrop with clipped scroll-linked parallax & cross-fade!
        painter.rect_filled(rect, CornerRadius::ZERO, pal.surface);
        if let Some(item) = &featured {
            if !self.state.settings.prefer_low_ram_cards {
                if let Some(url) = item.backdrop_url.as_deref().or(item.poster_url.as_deref()) {
                    if let Some((tex, fade)) = self.images.get_or_fetch_with_alpha(url, &self.pool) {
                        let a = (215.0 * fade * (0.28 + 0.72 * hero_ease)).round() as u8;
                        let bg_rect = rect.translate(Vec2::new(0.0, scroll_parallax));
                        let clipped = painter.with_clip_rect(rect);
                        draw_cover_image(&clipped, tex, bg_rect, a);
                        if fade < 0.999 {
                            ctx.request_repaint();
                        }
                    }
                }
            }
        }
        if scroll_fade > 0.01 {
            painter.rect_filled(
                rect,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(pal.bg.r(), pal.bg.g(), pal.bg.b(), (scroll_fade * 110.0).round() as u8),
            );
        }

        // Smooth multi-stop horizontal + vertical scrims blending seamlessly into theme bg
        draw_vertical_gradient(
            painter,
            Rect::from_min_max(Pos2::new(rect.min.x, rect.min.y), Pos2::new(rect.max.x, rect.min.y + 94.0)),
            Color32::from_rgba_unmultiplied(pal.bg.r(), pal.bg.g(), pal.bg.b(), 185),
            Color32::TRANSPARENT,
        );
        let mid_x = rect.min.x + width * 0.44;
        draw_horizontal_gradient(
            painter,
            Rect::from_min_max(rect.min, Pos2::new(mid_x, rect.max.y)),
            Color32::from_rgba_unmultiplied(pal.bg.r(), pal.bg.g(), pal.bg.b(), 238),
            Color32::from_rgba_unmultiplied(pal.bg.r(), pal.bg.g(), pal.bg.b(), 145),
        );
        draw_horizontal_gradient(
            painter,
            Rect::from_min_max(Pos2::new(mid_x, rect.min.y), rect.max),
            Color32::from_rgba_unmultiplied(pal.bg.r(), pal.bg.g(), pal.bg.b(), 145),
            Color32::from_rgba_unmultiplied(pal.bg.r(), pal.bg.g(), pal.bg.b(), 28),
        );
        draw_vertical_gradient(
            painter,
            Rect::from_min_max(Pos2::new(rect.min.x, rect.max.y - 205.0), rect.max),
            Color32::TRANSPARENT,
            pal.bg,
        );

        // Floating top optical Liquid Glass bar matching fragment_home_head.xml:
        // [ Logo + Stream Any ]   [ Inline Search Capsule ]   [ ♥ ] [ Profile Avatar ]
        let header_rect = Rect::from_min_size(rect.min + Vec2::new(16.0, 14.0), Vec2::new(width - 32.0, 42.0));
        let mut header_ui = ui.new_child(egui::UiBuilder::new().max_rect(header_rect).layout(Layout::left_to_right(Align::Center)));
        let mut run_inline_search = false;
        header_ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            // Left brand glass capsule
            glass_capsule_frame(pal, Margin::symmetric(10, 6)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if let Some(logo) = &self.app_logo {
                        ui.add(
                            egui::Image::new(logo)
                                .fit_to_exact_size(Vec2::splat(22.0))
                                .corner_radius(CornerRadius::same(6)),
                        );
                    }
                    ui.label(bold_text(APP_NAME, 14.0, Color32::WHITE));
                });
            });

            // Inline Search pill (matches home_search in fragment_home_head.xml)
            let right_reserve = 338.0_f32;
            let search_w = (ui.available_width() - right_reserve).clamp(130.0, 340.0);
            Frame::new()
                .fill(pal.glass_clear_fill)
                .stroke(Stroke::new(1.0, pal.glass_outer_rim.gamma_multiply(0.82)))
                .corner_radius(CornerRadius::same(99))
                .inner_margin(Margin::symmetric(12, 6))
                .show(ui, |ui| {
                    ui.set_width(search_w);
                    ui.horizontal(|ui| {
                        let (si_r, si_resp) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::click());
                        draw_icon(ui.painter(), si_r.center(), 15.0, Icon::Search, Color32::WHITE.gamma_multiply(0.9), false);
                        if si_resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if si_resp.clicked() {
                            run_inline_search = true;
                        }
                        let sr = ui.add(
                            TextEdit::singleline(&mut self.home_search_inline)
                                .frame(Frame::NONE)
                                .hint_text(RichText::new("Search movies, series…").color(Color32::WHITE.gamma_multiply(0.75)))
                                .text_color(Color32::WHITE)
                                .desired_width((search_w - 30.0).max(60.0)),
                        );
                        if sr.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            run_inline_search = true;
                        }
                    });
                });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 7.0;
                // Profile avatar orb (matches home_head_profile_card)
                let (av_r, av_resp) = ui.allocate_exact_size(Vec2::splat(38.0), Sense::click());
                ui.painter().circle_filled(av_r.center(), 19.0, pal.glass_clear_fill);
                ui.painter().circle_stroke(av_r.center(), 19.0, Stroke::new(1.1, pal.glass_outer_rim.gamma_multiply(0.9)));
                if let Some(logo) = &self.app_logo {
                    ui.painter().image(logo.id(), av_r.shrink(4.0), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                } else {
                    draw_icon(ui.painter(), av_r.center(), 18.0, Icon::User, Color32::WHITE, false);
                }
                if av_resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if av_resp.clicked() {
                    self.tab = NavTab::Settings;
                    self.settings_page = SettingsPage::Root;
                }

                // Support pill (heart + label so users can never miss it!)
                let sup_resp = Frame::new()
                    .fill(APK_SUPPORT_PINK.gamma_multiply(0.24))
                    .stroke(Stroke::new(1.1, APK_SUPPORT_PINK.gamma_multiply(0.75)))
                    .corner_radius(CornerRadius::same(99))
                    .inner_margin(Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            icon_widget(ui, Icon::Heart, 14.5, APK_SUPPORT_PINK, true);
                            ui.label(bold_text("Support", 11.8, Color32::WHITE));
                        });
                    })
                    .response
                    .interact(Sense::click())
                    .on_hover_text("Support Stream Any via UPI / QR");
                if sup_resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if sup_resp.clicked() {
                    self.show_support = true;
                }

                // Help / App Guide button
                if glass_circle_icon_btn_resp(ui, Icon::Info, 36.0, pal, false)
                    .on_hover_text("Help & App Guide")
                    .clicked()
                {
                    self.guide_step = 0;
                    self.show_guide_modal = true;
                }

                // Source Picker orb
                if glass_circle_icon_btn(ui, Icon::Extensions, 36.0, pal, false) {
                    self.show_source_picker = true;
                }
                if glass_pill_btn(ui, "Quick Play", Some(Icon::Bolt), pal, self.show_quick_bar) {
                    self.show_quick_bar = !self.show_quick_bar;
                }
                if let Some(rss) = self.rss_bytes {
                    glass_capsule_frame(pal, Margin::symmetric(10, 6)).show(ui, |ui| {
                        ui.label(med_text(format!("RAM {}", format_bytes(rss)), 11.0, Color32::WHITE.gamma_multiply(0.92)));
                    });
                }
            });
        });
        if run_inline_search && !self.home_search_inline.trim().is_empty() {
            self.search_query = self.home_search_inline.trim().to_string();
            self.home_search_inline.clear();
            self.search_source = "all".to_string();
            self.tab = NavTab::Search;
            self.run_search();
        }

        // Hero content lower-left with subtle cross-fade & scroll parallax drift
        let hero_shift_y = (1.0 - hero_ease) * 10.0 + scroll_parallax * 0.18;
        let content_rect = Rect::from_min_max(
            Pos2::new(rect.min.x + 28.0, rect.max.y - 230.0 + hero_shift_y),
            Pos2::new(rect.min.x + (width * 0.62).max(380.0), rect.max.y - 12.0),
        );
        let mut hero_ui = ui.new_child(egui::UiBuilder::new().max_rect(content_rect).layout(Layout::top_down(Align::LEFT)));
        let content_alpha = (0.28 + 0.72 * hero_ease) * (1.0 - scroll_fade * 0.35);
        hero_ui.multiply_opacity(content_alpha.clamp(0.15, 1.0));

        if let Some(item) = featured {
            let (clean_title, release_tags) = clean_display_title(&item.title);
            hero_ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                pill_badge(
                    ui,
                    item.kind.label(),
                    Color32::from_rgba_unmultiplied(255, 255, 255, 36),
                    Color32::WHITE,
                );
                pill_badge(
                    ui,
                    &item.source,
                    pal.accent.gamma_multiply(0.32),
                    Color32::WHITE,
                );
                if let Some(y) = &item.year {
                    pill_badge(ui, y, Color32::from_rgba_unmultiplied(255, 255, 255, 28), Color32::WHITE);
                }
                if let Some(r) = &item.rating {
                    star_badge(ui, r, Color32::from_rgba_unmultiplied(255, 196, 0, 48), Color32::from_rgb(255, 214, 10));
                }
                if item.direct_stream_url.is_some() {
                    pill_badge(
                        ui,
                        "STREAM READY",
                        Color32::from_rgb(0x34, 0xC7, 0x59).gamma_multiply(0.28),
                        Color32::from_rgb(0x52, 0xE5, 0x7A),
                    );
                }
            });
            hero_ui.add_space(8.0);
            hero_ui.add(
                egui::Label::new(bold_text(truncate_chars(&clean_title, 72), 28.0, pal.text)).wrap(),
            );
            if let Some(tags) = release_tags {
                hero_ui.add_space(4.0);
                hero_ui.label(
                    RichText::new(truncate_chars(&tags, 110))
                        .size(12.0)
                        .color(pal.text.gamma_multiply(0.76)),
                );
            } else if let Some(desc) = &item.description {
                hero_ui.add_space(4.0);
                let short = truncate_chars(desc, 140);
                hero_ui.label(
                    RichText::new(short)
                        .size(12.5)
                        .color(pal.text.gamma_multiply(0.76)),
                );
            }
            hero_ui.add_space(14.0);
            hero_ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                // [ + My List ] clear-glass pill (matching home_preview_bookmark)
                let saved = self.library_status_for(&item.id).is_some();
                if glass_pill_btn(
                    ui,
                    if saved { "Saved" } else { "My List" },
                    Some(if saved { Icon::Check } else { Icon::Plus }),
                    pal,
                    saved,
                ) {
                    self.set_library_status(item.clone(), LibraryStatus::PlanToWatch);
                }

                // [ ▶ Play ] pure white primary pill (matching @style/WhiteButton home_preview_play)
                let watch_btn = Button::new(bold_text("   Play", 13.5, Color32::BLACK))
                    .fill(Color32::WHITE)
                    .corner_radius(CornerRadius::same(99))
                    .min_size(Vec2::new(128.0, 40.0));
                let resp = ui.add(watch_btn);
                draw_icon(
                    ui.painter(),
                    Pos2::new(resp.rect.min.x + 28.0, resp.rect.center().y),
                    14.0,
                    Icon::Play,
                    Color32::BLACK,
                    true,
                );
                if resp.clicked() {
                    if let Some(url) = &item.direct_stream_url {
                        let link = StreamLink {
                            title: item.title.clone(),
                            url: url.clone(),
                            source_name: item.source.clone(),
                            quality: None,
                            referer: item.referer.clone(),
                            user_agent: item.user_agent.clone(),
                            headers: Vec::new(),
                            is_live: item.kind == MediaKind::Live,
                            is_external: false,
                        };
                        self.start_playback(ctx, link, Some(&item));
                    } else {
                        self.open_detail(item.clone());
                    }
                }

                // [ ⓘ Info ] clear-glass pill (matching home_preview_info)
                if glass_pill_btn(ui, "Info", Some(Icon::Info), pal, false) {
                    self.open_detail(item.clone());
                }
            });
            // Hero Carousel Dots + Prev/Next controls (matches ViewPager2 in fragment_home_head.xml)
            if featured_list.len() > 1 {
                let dots_rect = Rect::from_min_size(
                    Pos2::new(rect.max.x - 190.0, rect.max.y - 44.0),
                    Vec2::new(170.0, 26.0),
                );
                let mut dots_ui = ui.new_child(egui::UiBuilder::new().max_rect(dots_rect));
                dots_ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if glass_circle_icon_btn(ui, Icon::ChevronRight, 24.0, pal, false) {
                        self.hero_index = (self.hero_index + 1) % featured_list.len();
                        self.hero_last_tick = Instant::now();
                    }
                    for i in (0..featured_list.len()).rev() {
                        let active = i == self.hero_index;
                        let dw = if active { 20.0 } else { 7.0 };
                        let (dr, dr_resp) = ui.allocate_exact_size(Vec2::new(dw, 7.0), Sense::click());
                        ui.painter().rect_filled(
                            dr,
                            CornerRadius::same(99),
                            if active {
                                Color32::WHITE
                            } else {
                                Color32::from_rgba_unmultiplied(255, 255, 255, 110)
                            },
                        );
                        if dr_resp.clicked() {
                            self.hero_index = i;
                            self.hero_last_tick = Instant::now();
                        }
                    }
                });
            }
        } else {
            hero_ui.label(bold_text("Stream Any • CloudStream", 28.0, pal.text));
            hero_ui.add_space(6.0);
            hero_ui.horizontal(|ui| {
                if !self.cs3_loading.is_empty() {
                    ui.spinner();
                    ui.label(
                        RichText::new(format!(
                            "Loading {} CloudStream plugin(s)…",
                            self.cs3_loading.len()
                        ))
                        .color(pal.muted),
                    );
                } else if self.cs3_providers.is_empty() {
                    ui.label(
                        RichText::new(
                            "CloudStream-only mode — open Repos below to install or load .cs3 providers.",
                        )
                        .color(pal.muted),
                    );
                } else {
                    ui.label(
                        RichText::new(format!(
                            "{} CloudStream provider(s) active",
                            self.cs3_providers.len()
                        ))
                        .color(Color32::from_rgb(0x4C, 0xE0, 0x72)),
                    );
                }
            });
            hero_ui.add_space(12.0);
            hero_ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                if glass_pill_btn(
                    ui,
                    &format!("Repos ({})", self.all_repositories().len()),
                    Some(Icon::Extensions),
                    pal,
                    true,
                ) {
                    self.tab = NavTab::Settings;
                    self.settings_page = SettingsPage::Extensions;
                    self.ext_tab = ExtTab::Repos;
                }
                if glass_pill_btn(
                    ui,
                    &format!("Installed ({})", self.state.installed_plugins.len()),
                    Some(Icon::Folder),
                    pal,
                    false,
                ) {
                    self.tab = NavTab::Settings;
                    self.settings_page = SettingsPage::Extensions;
                    self.ext_tab = ExtTab::Installed;
                }
            });
        }
    }

    fn render_carousel_row(&mut self, ui: &mut egui::Ui, cat: ContentCategory) {
        let pal = self.palette;
        let items = self.catalogs.get(&cat).cloned().unwrap_or_default();
        let loading = *self.catalog_loading.get(&cat).unwrap_or(&false);
        let err = self.catalog_errors.get(&cat).cloned();

        Frame::new()
            .inner_margin(Margin::symmetric(20, 0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(bold_text(cat.row_title(), 17.5, pal.text));
                    if cat == ContentCategory::FreeMovies {
                        pill_badge(
                            ui,
                            "INSTANT PLAY",
                            Color32::from_rgb(0x34, 0xC7, 0x59).gamma_multiply(0.20),
                            Color32::from_rgb(0x4C, 0xE0, 0x72),
                        );
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(Button::new(med_text("See all", 12.0, pal.accent)).frame(false))
                            .clicked()
                        {
                            self.home_filter = Some(cat);
                        }
                    });
                });
                ui.add_space(8.0);

                if loading && items.is_empty() {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new("Loading…").size(12.5).color(pal.muted));
                    });
                    return;
                }
                if let Some(e) = err {
                    ui.label(RichText::new(e).size(12.0).color(Color32::from_rgb(0xFF, 0x69, 0x61)));
                    return;
                }
                if items.is_empty() {
                    return;
                }

                ScrollArea::horizontal()
                    .id_salt(format!("carousel_{:?}", cat))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 12.0;
                            for item in items.iter().take(18) {
                                if self.render_poster_card(ui, item, 148.0, 210.0) {
                                    self.open_detail(item.clone());
                                }
                            }
                        });
                    });
            });
    }

    fn render_quick_play_bar(&mut self, ui: &mut egui::Ui, ctx: &Context) {
        let pal = self.palette;
        Frame::new()
            .fill(pal.card)
            .stroke(Stroke::new(0.75, pal.border))
            .corner_radius(CornerRadius::same(18))
            .inner_margin(Margin::symmetric(16, 12))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    icon_widget(ui, Icon::Bolt, 16.0, pal.accent, true);
                    ui.label(bold_text("Quick Play Stream:", 13.0, pal.text));
                    ui.add(
                        TextEdit::singleline(&mut self.quick_url)
                            .hint_text("https://.../video.mp4 or .m3u8")
                            .desired_width(300.0),
                    );
                    ui.add(
                        TextEdit::singleline(&mut self.quick_title)
                            .hint_text("Title (optional)")
                            .desired_width(140.0),
                    );
                    ui.add(
                        TextEdit::singleline(&mut self.quick_referer)
                            .hint_text("Referer header")
                            .desired_width(150.0),
                    );
                    if ui
                        .add(
                            Button::new(bold_text("Play Now", 12.5, Color32::WHITE))
                                .fill(pal.accent)
                                .corner_radius(CornerRadius::same(99)),
                        )
                        .clicked()
                    {
                        let url = self.quick_url.trim().to_string();
                        if !url.is_empty() {
                            let title = if self.quick_title.trim().is_empty() {
                                "Direct Stream".to_string()
                            } else {
                                self.quick_title.trim().to_string()
                            };
                            let referer = if self.quick_referer.trim().is_empty() {
                                None
                            } else {
                                Some(self.quick_referer.trim().to_string())
                            };
                            let item = MediaItem {
                                id: format!("direct:{url}"),
                                source: "Direct URL".into(),
                                title: title.clone(),
                                kind: MediaKind::DirectStream,
                                year: None,
                                rating: None,
                                poster_url: None,
                                description: Some(format!("Direct stream URL: {url}")),
                                genres: vec!["Direct".into()],
                                direct_stream_url: Some(url.clone()),
                                referer: referer.clone(),
                                user_agent: None,
                                addon_manifest_url: None,
                                external_url: None,
                                backdrop_url: None,
                                runtime: None,
                                trailer_url: None,
                                playable: true,
                            };
                            let link = StreamLink {
                                title,
                                url: url.clone(),
                                source_name: "Direct URL".into(),
                                quality: None,
                                referer,
                                user_agent: None,
                                headers: Vec::new(),
                                is_live: url.contains(".m3u8"),
                                is_external: false,
                            };
                            self.start_playback(ctx, link, Some(&item));
                        }
                    }
                });
            });
    }

    // =====================================================================
    // SEARCH SCREEN (APK SearchFragment.kt: parallel progressive search,
    // per-provider status chips, tvTypes filter, Grouped Rows vs Grid,
    // round-robin bundleSearch, + More pagination, persistent history)
    // =====================================================================
    fn render_search(&mut self, ui: &mut egui::Ui) {
        let pal = self.palette;
        // APK liquid_glass_header_bar.xml top search container
        glass_header_frame(pal, Margin::symmetric(20, 16)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(bold_text("Search", 24.0, pal.text));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if glass_pill_btn(ui, "Grid", None, pal, !self.search_grouped) {
                        self.search_grouped = false;
                    }
                    if glass_pill_btn(ui, "Grouped", None, pal, self.search_grouped) {
                        self.search_grouped = true;
                    }
                });
            });
            ui.add_space(10.0);

            let search_focused = ui.ctx().memory(|m| m.has_focus(Id::unique("main_search_input")));
            let focus_t = ease_out_cubic(ui.ctx().animate_bool_with_time(
                Id::unique("main_search_focus_anim"),
                search_focused,
                0.16,
            ));
            let s_stroke = Stroke::new(
                0.95 + 0.85 * focus_t,
                pal.card_outer_rim.lerp_to_gamma(pal.accent, focus_t),
            );
            Frame::new()
                .fill(pal.card)
                .stroke(s_stroke)
                .corner_radius(CornerRadius::same(99))
                .inner_margin(Margin::symmetric(14, 8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (si_r, si_resp) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
                        draw_icon(
                            ui.painter(),
                            si_r.center(),
                            17.0,
                            Icon::Search,
                            pal.muted.lerp_to_gamma(pal.accent, focus_t),
                            false,
                        );
                        if si_resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        let resp = ui.add(
                            TextEdit::singleline(&mut self.search_query)
                                .id(Id::unique("main_search_input"))
                                .frame(Frame::NONE)
                                .hint_text("Search loaded CloudStream providers…")
                                .desired_width((ui.available_width() - 140.0).max(160.0)),
                        );
                        if !self.search_query.is_empty() && glass_circle_icon_btn(ui, Icon::Close, 26.0, pal, false) {
                            self.search_id = self.search_id.wrapping_add(1);
                            self.search_query.clear();
                            self.search_results.clear();
                            self.search_provider_results.clear();
                            self.search_provider_status.clear();
                            self.search_provider_page.clear();
                            self.search_provider_has_next.clear();
                            self.search_loading = false;
                            self.search_error = None;
                        }
                        let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if enter
                            || si_resp.clicked()
                            || ui
                                .add(
                                    Button::new(bold_text("Search", 12.5, Color32::WHITE))
                                        .fill(pal.accent)
                                        .corner_radius(CornerRadius::same(99))
                                        .min_size(Vec2::new(76.0, 30.0)),
                                )
                                .clicked()
                        {
                            self.run_search();
                        }
                    });
                });

            ui.add_space(10.0);
            // Row 1: Provider chips
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(7.0, 6.0);
                let selected_all = self.search_source == "all";
                if glass_pill_btn(ui, "All Providers", None, pal, selected_all) {
                    self.search_source = "all".into();
                    if !self.search_query.trim().is_empty() {
                        self.run_search();
                    }
                }
                let prov_names: Vec<String> = self.sorted_providers().into_iter().map(|p| p.name).collect();
                for name in prov_names {
                    let selected = self.search_source == name;
                    let cnt = self.search_provider_results.get(&name).map(|v| v.len());
                    let lbl = match (cnt, self.search_provider_status.get(&name)) {
                        (Some(c), Some(SearchProviderState::Done)) if !self.search_query.trim().is_empty() => {
                            format!("{name} ({c})")
                        }
                        (_, Some(SearchProviderState::Loading)) => format!("{name} …"),
                        _ => name.clone(),
                    };
                    if glass_pill_btn(ui, &lbl, None, pal, selected) {
                        self.search_source = name;
                        if !self.search_query.trim().is_empty() {
                            self.run_search();
                        }
                    }
                }
            });
            ui.add_space(7.0);
            // Row 2: tvTypes filter chips (matching fragment_search.xml tvtypes_chips_scroll)
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                for tf in HomeTypeFilter::ALL {
                    if glass_pill_btn(ui, tf.label(), None, pal, self.search_tv_filter == tf) {
                        self.search_tv_filter = tf;
                    }
                }
            });
        });

        Frame::new()
            .inner_margin(Margin::symmetric(20, 14))
            .show(ui, |ui| {
                // Live per-provider status strip while searching or after results arrive
                if !self.search_provider_status.is_empty() {
                    let mut focus_prov: Option<String> = None;
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                        let mut keys: Vec<String> = self.search_provider_status.keys().cloned().collect();
                        self.sort_provider_names(&mut keys);
                        for prov in keys {
                            match self.search_provider_status.get(&prov) {
                                Some(SearchProviderState::Loading) => {
                                    pill_badge(
                                        ui,
                                        &format!("{prov}: searching…"),
                                        pal.accent.gamma_multiply(0.18),
                                        pal.accent,
                                    );
                                }
                                Some(SearchProviderState::Done) => {
                                    let c = self.search_provider_results.get(&prov).map(|v| v.len()).unwrap_or(0);
                                    let (bg, fg) = if c > 0 {
                                        (APK_TEST_PASS.gamma_multiply(0.20), APK_TEST_PASS)
                                    } else {
                                        (pal.elevated, pal.muted)
                                    };
                                    let resp = ui
                                        .add(
                                            Button::new(med_text(format!("{prov}: {c}"), 10.5, fg))
                                                .fill(bg)
                                                .corner_radius(CornerRadius::same(99))
                                                .min_size(Vec2::new(0.0, 22.0)),
                                        );
                                    if resp.clicked() && c > 0 {
                                        focus_prov = Some(prov);
                                    }
                                }
                                Some(SearchProviderState::Error(err)) => {
                                    let badge = short_error_badge(err);
                                    ui.add(
                                        Button::new(med_text(format!("{prov}: {badge}"), 10.5, APK_ONGOING_RED))
                                            .fill(APK_ONGOING_RED.gamma_multiply(0.18))
                                            .corner_radius(CornerRadius::same(99))
                                            .min_size(Vec2::new(0.0, 22.0)),
                                    )
                                    .on_hover_text(err);
                                }
                                None => {}
                            }
                        }
                    });
                    if let Some(p) = focus_prov {
                        self.search_source = p;
                        self.search_grouped = false;
                    }
                    ui.add_space(10.0);
                }

                if self.search_loading {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        let pending = self
                            .search_provider_status
                            .values()
                            .filter(|s| matches!(s, SearchProviderState::Loading))
                            .count();
                        ui.label(
                            RichText::new(format!(
                                "Searching {pending} provider{} in parallel… results appear live as they arrive.",
                                if pending == 1 { "" } else { "s" }
                            ))
                            .color(pal.muted),
                        );
                    });
                    ui.add_space(10.0);
                }

                if let Some(err) = &self.search_error {
                    ui.colored_label(APK_ONGOING_RED, err);
                    ui.add_space(6.0);
                }

                let filtered_all: Vec<MediaItem> = self
                    .search_results
                    .iter()
                    .filter(|it| self.search_tv_filter.matches_item(it))
                    .cloned()
                    .collect();

                if filtered_all.is_empty() {
                    if self.search_loading {
                        let ctx = ui.ctx().clone();
                        self.render_shimmer_row(ui, &ctx, 6);
                        return;
                    }
                    if !self.search_results.is_empty() && self.search_tv_filter != HomeTypeFilter::All {
                        settings_card(ui, pal, "No Matching Types", |ui| {
                            ui.label(
                                RichText::new(format!(
                                    "Found {} result(s), none match {}.",
                                    self.search_results.len(),
                                    self.search_tv_filter.label()
                                ))
                                .color(pal.muted),
                            );
                            ui.add_space(8.0);
                            if glass_pill_btn(ui, "Show All Types", None, pal, true) {
                                self.search_tv_filter = HomeTypeFilter::All;
                            }
                        });
                        return;
                    }
                    if !self.state.search_history.is_empty() {
                        let mut pick_q: Option<String> = None;
                        let mut del_q: Option<String> = None;
                        let mut clear_all = false;
                        settings_card(ui, pal, "Recent Searches", |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Tap any recent query to search again.").size(12.0).color(pal.muted));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if glass_pill_btn(ui, "Clear All", Some(Icon::Trash), pal, false) {
                                        clear_all = true;
                                    }
                                });
                            });
                            ui.add_space(8.0);
                            for h in &self.state.search_history {
                                let row = Frame::new()
                                    .fill(pal.elevated)
                                    .stroke(Stroke::new(0.6, pal.hairline))
                                    .corner_radius(CornerRadius::same(12))
                                    .inner_margin(Margin::symmetric(12, 8))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.horizontal(|ui| {
                                            icon_widget(ui, Icon::Search, 14.0, pal.muted, false);
                                            ui.add_space(6.0);
                                            ui.label(med_text(h, 13.0, pal.text));
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                if glass_circle_icon_btn(ui, Icon::Close, 22.0, pal, false) {
                                                    del_q = Some(h.clone());
                                                }
                                            });
                                        });
                                    })
                                    .response
                                    .interact(Sense::click());
                                if row.clicked() {
                                    pick_q = Some(h.clone());
                                }
                                ui.add_space(5.0);
                            }
                        });
                        if clear_all {
                            self.state.search_history.clear();
                            self.dirty_save = true;
                        } else if let Some(dq) = del_q {
                            self.state.search_history.retain(|x| x != &dq);
                            self.dirty_save = true;
                        } else if let Some(pq) = pick_q {
                            self.search_query = pq;
                            self.run_search();
                        }
                        return;
                    }
                    empty_card(
                        ui,
                        pal,
                        if self.cs3_providers.is_empty() {
                            "No CloudStream providers loaded yet. Go to Home or Settings → Extensions → Installed to load a .cs3 plugin."
                        } else {
                            "Type a title and press Enter to search across your loaded CloudStream providers in parallel."
                        },
                    );
                    return;
                }

                if self.search_grouped {
                    // APK search_master_recycler: one horizontal row per provider with + More pagination
                    let mut load_more_for: Option<String> = None;
                    let mut view_grid_for: Option<String> = None;
                    let ordered_provs: Vec<String> = {
                        let mut v: Vec<String> = self
                            .sorted_providers()
                            .into_iter()
                            .map(|p| p.name)
                            .filter(|n| self.search_provider_results.contains_key(n))
                            .collect();
                        for k in self.search_provider_results.keys() {
                            if !v.contains(k) {
                                v.push(k.clone());
                            }
                        }
                        v
                    };
                    for prov in ordered_provs {
                        let Some(raw_list) = self.search_provider_results.get(&prov).cloned() else {
                            continue;
                        };
                        let list: Vec<MediaItem> = raw_list
                            .into_iter()
                            .filter(|it| self.search_tv_filter.matches_item(it))
                            .collect();
                        if list.is_empty() {
                            continue;
                        }
                        let has_next = self.search_provider_has_next.get(&prov).copied().unwrap_or(false);
                        let busy = matches!(self.search_provider_status.get(&prov), Some(SearchProviderState::Loading));
                        ui.horizontal(|ui| {
                            ui.label(bold_text(&prov, 17.0, pal.text));
                            pill_badge(
                                ui,
                                &format!("{} hit{}", list.len(), if list.len() == 1 { "" } else { "s" }),
                                pal.accent.gamma_multiply(0.18),
                                pal.accent,
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                if busy {
                                    ui.spinner();
                                } else if has_next && glass_pill_btn(ui, "+ More", None, pal, false) {
                                    load_more_for = Some(prov.clone());
                                }
                                if ui
                                    .add(Button::new(med_text("Grid", 12.0, pal.accent)).frame(false))
                                    .clicked()
                                {
                                    view_grid_for = Some(prov.clone());
                                }
                            });
                        });
                        ui.add_space(8.0);
                        ScrollArea::horizontal()
                            .id_salt(("search_prov_row", &prov))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 12.0;
                                    for item in &list {
                                        if self.render_poster_card(ui, item, 152.0, 224.0) {
                                            self.open_detail(item.clone());
                                        }
                                    }
                                });
                            });
                        ui.add_space(16.0);
                    }
                    if let Some(p) = load_more_for {
                        self.load_more_search_provider(p);
                    } else if let Some(p) = view_grid_for {
                        self.search_source = p;
                        self.search_grouped = false;
                    }
                } else {
                    self.render_media_grid(ui, &filtered_all);
                }
            });
    }

    // =====================================================================
    // LIBRARY SCREEN (matches fragment_library.xml with floating bottom tab pill)
    // =====================================================================
    fn render_library(&mut self, ui: &mut egui::Ui) {
        let pal = self.palette;
        glass_header_frame(pal, Margin::symmetric(20, 16)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(bold_text("Library", 24.0, pal.text));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if self.lib_filter == LibFilter::History && !self.state.history.is_empty() {
                        if glass_pill_btn(ui, "Clear History", Some(Icon::Trash), pal, false) {
                            self.state.history.clear();
                            self.dirty_save = true;
                        }
                    }
                });
            });
            ui.add_space(10.0);
            Frame::new()
                .fill(pal.card)
                .stroke(Stroke::new(0.85, pal.card_outer_rim))
                .corner_radius(CornerRadius::same(99))
                .inner_margin(Margin::symmetric(14, 7))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        icon_widget(ui, Icon::Search, 16.0, pal.muted, false);
                        ui.add(
                            TextEdit::singleline(&mut self.lib_search_query)
                                .frame(Frame::NONE)
                                .hint_text("Filter saved library titles…")
                                .desired_width((ui.available_width() - 40.0).max(120.0)),
                        );
                        if !self.lib_search_query.is_empty() && glass_circle_icon_btn(ui, Icon::Close, 22.0, pal, false) {
                            self.lib_search_query.clear();
                        }
                    });
                });
        });

        Frame::new()
            .inner_margin(Margin::symmetric(20, 14))
            .show(ui, |ui| {
                let q = self.lib_search_query.trim().to_ascii_lowercase();
                let items: Vec<MediaItem> = match self.lib_filter {
                    LibFilter::All => self.state.library.iter().map(|e| e.item.clone()).collect(),
                    LibFilter::Status(s) => self
                        .state
                        .library
                        .iter()
                        .filter(|e| e.status == s)
                        .map(|e| e.item.clone())
                        .collect(),
                    LibFilter::History => self.state.history.clone(),
                }
                .into_iter()
                .filter(|it| q.is_empty() || it.title.to_ascii_lowercase().contains(&q))
                .collect();
                if items.is_empty() {
                    empty_card(
                        ui,
                        pal,
                        "Your Library is empty. Open any title and tap My List / Favorite / Watching.",
                    );
                } else if self.lib_filter == LibFilter::History {
                    let card_w = 158.0_f32;
                    let spacing = 14.0_f32;
                    let avail = ui.available_width();
                    let cols = ((avail + spacing) / (card_w + spacing)).floor().max(2.0) as usize;
                    let actual_w = ((avail - spacing * (cols as f32 - 1.0)) / cols as f32).max(125.0);
                    let poster_h = actual_w * 1.40;
                    for row in items.chunks(cols) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(spacing, spacing);
                            for item in row {
                                if self.render_poster_card(ui, item, actual_w, poster_h) {
                                    self.open_detail_with_resume(item.clone(), true);
                                }
                            }
                        });
                        ui.add_space(16.0);
                    }
                } else {
                    self.render_media_grid(ui, &items);
                }
                ui.add_space(56.0);
            });
    }

    /// Floating bottom-left Random FAB + bottom-right Provider Source FAB (fragment_home.xml!)
    fn render_home_source_fab(&mut self, ctx: &Context) {
        if self.tab != NavTab::Home || self.detail.is_some() || self.builtin_player.is_some() {
            return;
        }
        let pal = self.palette;
        let has_items = !self.cs3_sections.is_empty() || !self.cs3_home_rows.is_empty();
        if has_items {
            Area::new(Id::unique("home_random_fab"))
                .anchor(Align2::LEFT_BOTTOM, Vec2::new(22.0, -88.0))
                .order(Order::Foreground)
                .show(ctx, |ui| {
                    if frosted_fab_btn(ui, "Random", Some(Icon::Play), pal) {
                        let all_items = self.all_loaded_home_items();
                        if !all_items.is_empty() {
                            let idx = (now_unix_secs() as usize + self.hero_index) % all_items.len();
                            let pick = all_items[idx].clone();
                            self.open_detail(pick);
                        }
                    }
                });
        }
        let label = self
            .home_cs3_filter
            .clone()
            .unwrap_or_else(|| "Source".to_string());
        Area::new(Id::unique("home_source_fab"))
            .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-22.0, -88.0))
            .order(Order::Foreground)
            .show(ctx, |ui| {
                if frosted_fab_btn(ui, &label, Some(Icon::Extensions), pal) {
                    self.show_source_picker = true;
                }
            });
        // Smoothly revealed floating back-to-top glass pill when scrolled down on Home.
        let show_top = self.main_scroll_y > 680.0 || self.scroll_to_top_active;
        let top_t = ease_out_cubic(ctx.animate_bool_with_time(
            Id::unique("scroll_top_fab_anim"),
            show_top,
            0.20,
        ));
        if top_t > 0.01 {
            let y_off = -136.0 + (1.0 - top_t) * 14.0;
            Area::new(Id::unique("home_scroll_top_fab"))
                .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-22.0, y_off))
                .order(Order::Foreground)
                .interactable(show_top)
                .show(ctx, |ui| {
                    ui.multiply_opacity(top_t);
                    if frosted_fab_btn(ui, "↑ Top", None, pal) {
                        self.scroll_to_top_active = true;
                    }
                });
        }
    }

    fn storage_stats(&mut self) -> (u64, u64, u64) {
        if let Some((u, a, f, t)) = self.cached_storage {
            if t.elapsed() < Duration::from_secs(60) {
                return (u, a, f);
            }
        }
        let dir = downloads_dir();
        let app_bytes = dir_size_bytes(&dir);
        let (used_bytes, free_bytes) = disk_usage_bytes(&dir);
        let non_app_used = used_bytes.saturating_sub(app_bytes);
        self.cached_storage = Some((non_app_used, app_bytes, free_bytes, Instant::now()));
        (non_app_used, app_bytes, free_bytes)
    }

    fn render_library_floating_tabs(&mut self, ctx: &Context) {
        if self.tab != NavTab::Library || self.detail.is_some() || self.builtin_player.is_some() {
            return;
        }
        let pal = self.palette;
        Area::new(Id::unique("library_floating_tabs"))
            .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -86.0))
            .order(Order::Foreground)
            .show(ctx, |ui| {
                let inner_res = Frame::new()
                    .fill(Color32::TRANSPARENT)
                    .corner_radius(CornerRadius::same(99))
                    .inner_margin(Margin::symmetric(6, 5))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            for (f, label) in [
                                (LibFilter::All, "All"),
                                (LibFilter::Status(LibraryStatus::Watching), "Watching"),
                                (LibFilter::Status(LibraryStatus::PlanToWatch), "Plan"),
                                (LibFilter::Status(LibraryStatus::Completed), "Done"),
                                (LibFilter::Status(LibraryStatus::Favorite), "Favorites"),
                                (LibFilter::History, "History"),
                            ] {
                                let active = self.lib_filter == f;
                                if glass_pill_btn(ui, label, None, pal, active) {
                                    self.lib_filter = f;
                                }
                            }
                        });
                    });
                let pill_r = inner_res.response.rect;
                let bg_p = ui.painter().clone().with_layer_id(egui::LayerId::new(
                    Order::Middle,
                    Id::unique("library_floating_tabs_bg"),
                ));
                bg_p.rect_filled(
                    pill_r.translate(Vec2::new(0.0, 5.0)),
                    CornerRadius::same(99),
                    Color32::from_rgba_unmultiplied(0, 0, 0, if pal.is_light { 34 } else { 120 }),
                );
                draw_optical_glass_rect(&bg_p, pill_r, CornerRadius::same(99), pal, false);
            });
    }

    // =====================================================================
    // DOWNLOADS SCREEN (matches fragment_downloads.xml with 3-segment storage bar!)
    // =====================================================================
    fn render_downloads(&mut self, ui: &mut egui::Ui, ctx: &Context) {
        let pal = self.palette;
        let (used_b, app_b, free_b) = self.storage_stats();

        glass_header_frame(pal, Margin::symmetric(20, 16)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(bold_text("Downloads", 24.0, pal.text));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if glass_pill_btn(ui, "Open Folder", Some(Icon::Folder), pal, false) {
                        let dir = downloads_dir();
                        let _ = std::fs::create_dir_all(&dir);
                        let _ = open::that(dir);
                    }
                });
            });
            ui.add_space(10.0);
            // 3-segment Storage Breakdown Bar (exact fragment_downloads.xml storage_bar_left/mid/right)
            let total = (used_b + app_b + free_b).max(1) as f32;
            let bar_w = ui.available_width();
            let (bar_r, _) = ui.allocate_exact_size(Vec2::new(bar_w, 12.0), Sense::hover());
            ui.painter().rect_filled(bar_r, CornerRadius::same(6), pal.elevated);
            let w_used = (used_b as f32 / total * bar_w).max(0.0);
            let w_app = (app_b as f32 / total * bar_w).max(if app_b > 0 { 4.0 } else { 0.0 });
            if w_used > 0.0 {
                ui.painter().rect_filled(
                    Rect::from_min_size(bar_r.min, Vec2::new(w_used, bar_r.height())),
                    CornerRadius::same(6),
                    pal.accent,
                );
            }
            if w_app > 0.0 {
                ui.painter().rect_filled(
                    Rect::from_min_size(Pos2::new((bar_r.min.x + w_used).min(bar_r.max.x), bar_r.min.y), Vec2::new(w_app.min((bar_r.max.x - bar_r.min.x - w_used).max(0.0)), bar_r.height())),
                    CornerRadius::ZERO,
                    APK_TEST_PASS,
                );
            }
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                storage_legend_dot(ui, pal.accent, &format!("Used • {}", format_bytes(used_b)), pal.text);
                storage_legend_dot(ui, APK_TEST_PASS, &format!("App • {}", format_bytes(app_b)), pal.text);
                storage_legend_dot(ui, pal.muted.gamma_multiply(0.55), &format!("Free • {}", format_bytes(free_b)), pal.muted);
            });
        });

        Frame::new()
            .inner_margin(Margin::symmetric(20, 14))
            .show(ui, |ui| {
                if self.state.downloads.is_empty() {
                    empty_card(
                        ui,
                        pal,
                        "No downloads yet. Open any CloudStream title and tap Download on a direct stream to watch offline.",
                    );
                } else {
                    let mut play_local: Option<(String, String)> = None;
                    let mut remove_id: Option<String> = None;

                    for dl in &self.state.downloads {
                        Frame::new()
                            .fill(pal.card)
                            .stroke(Stroke::new(0.75, pal.border))
                            .corner_radius(CornerRadius::same(18))
                            .inner_margin(Margin::symmetric(16, 12))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    icon_widget(ui, Icon::Downloads, 20.0, pal.accent, false);
                                    ui.add_space(8.0);
                                    ui.vertical(|ui| {
                                        ui.label(bold_text(&dl.title, 14.0, pal.text));
                                        let status = if let Some(err) = &dl.error {
                                            err.clone()
                                        } else if dl.finished {
                                            format!("Completed • {}", format_bytes(dl.downloaded_bytes))
                                        } else if let Some(total) = dl.total_bytes {
                                            format!(
                                                "{} / {} ({:.0}%)",
                                                format_bytes(dl.downloaded_bytes),
                                                format_bytes(total),
                                                (dl.downloaded_bytes as f64 / total.max(1) as f64) * 100.0
                                            )
                                        } else {
                                            format!("Downloading… {}", format_bytes(dl.downloaded_bytes))
                                        };
                                        ui.label(RichText::new(status).size(12.0).color(pal.muted));
                                    });
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if glass_circle_icon_btn(ui, Icon::Trash, 30.0, pal, false) {
                                            remove_id = Some(dl.id.clone());
                                        }
                                        if dl.finished && dl.error.is_none() && !dl.path.is_empty() {
                                            if glass_pill_btn(ui, "Play", Some(Icon::Play), pal, true) {
                                                play_local = Some((dl.title.clone(), dl.path.clone()));
                                            }
                                        }
                                    });
                                });
                                if !dl.finished {
                                    if let Some(total) = dl.total_bytes {
                                        ui.add_space(6.0);
                                        let pct = (dl.downloaded_bytes as f32 / total.max(1) as f32).clamp(0.0, 1.0);
                                        ui.add(egui::ProgressBar::new(pct).fill(pal.accent));
                                    }
                                }
                            });
                        ui.add_space(8.0);
                    }

                    if let Some((title, path)) = play_local {
                        let link = StreamLink {
                            title,
                            url: path,
                            source_name: "Offline Download".into(),
                            quality: Some("LOCAL".into()),
                            referer: None,
                            user_agent: None,
                            headers: Vec::new(),
                            is_live: false,
                            is_external: false,
                        };
                        self.start_playback(ctx, link, None);
                    }
                    if let Some(id) = remove_id {
                        self.state.downloads.retain(|d| d.id != id);
                        self.dirty_save = true;
                    }
                }
                ui.add_space(16.0);
                settings_card(ui, pal, "Video Stream Cache (Rewind & Offline Buffering)", |ui| {
                    let vbytes = video_cache_bytes();
                    let status_txt = if self.state.settings.video_cache_enabled {
                        format!(
                            "Active • {} used / {} MB cap",
                            format_bytes(vbytes),
                            self.state.settings.video_cache_mb
                        )
                    } else {
                        "Disabled".to_string()
                    };
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        ui.label(RichText::new(status_txt).size(12.5).color(pal.muted));
                        if vbytes > 0 && glass_pill_btn(ui, "Clear Video Cache", Some(Icon::Trash), pal, false) {
                            clear_video_cache();
                            self.notify("Cleared cached video chunks");
                        }
                        if glass_pill_btn(ui, "Cache Settings", Some(Icon::Sliders), pal, false) {
                            self.tab = NavTab::Settings;
                            self.settings_page = SettingsPage::Player;
                        }
                    });
                });
            });
    }

    // =====================================================================
    // SETTINGS SCREEN (exact phone app SettingsFragmentScreen.kt layout!)
    // =====================================================================
    fn render_settings(&mut self, ui: &mut egui::Ui) {
        match self.settings_page {
            SettingsPage::Root => self.render_settings_root(ui),
            SettingsPage::General => self.render_settings_subpage(ui, "General", |app, ui| {
                settings_card(ui, app.palette, "Home & Walkthrough", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if glass_pill_btn(ui, "Home Screen Guide", Some(Icon::Info), app.palette, true) {
                            app.guide_step = 0;
                            app.show_guide_modal = true;
                        }
                        if glass_pill_btn(ui, "Reload Enabled CloudStream Plugins", Some(Icon::Refresh), app.palette, false) {
                            app.auto_load_enabled_cs3();
                            app.notify("Loading enabled CloudStream plugins…");
                        }
                    });
                });
                ui.add_space(12.0);
                let pal = app.palette;
                settings_card(ui, pal, "DNS-over-HTTPS (Network Parity)", |ui| {
                    ui.label(
                        RichText::new("Matches CloudStream APK's DNS setting. If providers like VegaMovies or TopMovies time out on your ISP's DNS, choose Cloudflare (1.1.1.1) or Google (8.8.8.8).")
                            .size(12.0)
                            .color(pal.muted),
                    );
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                        for dns in DnsProvider::ALL {
                            let selected = app.state.settings.dns_provider == dns;
                            if glass_pill_btn(ui, dns.label(), None, pal, selected) && !selected {
                                app.state.settings.dns_provider = dns;
                                app.dirty_save = true;
                                let cs3 = app.cs3.clone();
                                let mode = dns.cli_value().to_string();
                                std::thread::spawn(move || {
                                    let _ = cs3.set_dns(&mode);
                                });
                                app.notify(format!("DNS set to {} — reload failing providers", dns.label()));
                            }
                        }
                    });
                });
            }),
            SettingsPage::Player => self.render_settings_subpage(ui, "Player", |app, ui| {
                let pal = app.palette;
                settings_card(ui, pal, "Playback Engine", |ui| {
                    ui.label(RichText::new(app.players.summary()).size(12.5).color(pal.muted));
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                        for pref in PlayerPreference::ALL {
                            let selected = app.state.settings.player == pref;
                            let avail = app.players.is_available(pref, &app.state.settings.custom_player_path);
                            let lbl = if avail {
                                pref.label().to_string()
                            } else {
                                format!("{} (not installed)", pref.label())
                            };
                            if glass_pill_btn(ui, &lbl, None, pal, selected) {
                                app.state.settings.player = pref;
                                app.dirty_save = true;
                            }
                        }
                    });
                    if app.state.settings.player == PlayerPreference::Custom {
                        ui.add_space(8.0);
                        if ui
                            .add(
                                TextEdit::singleline(&mut app.state.settings.custom_player_path)
                                    .hint_text("/usr/bin/mpv or C:\\mpv\\mpv.exe")
                                    .desired_width(360.0),
                            )
                            .changed()
                        {
                            app.dirty_save = true;
                        }
                    }
                    ui.add_space(10.0);
                    if glass_pill_btn(ui, "Re-detect Players", Some(Icon::Refresh), pal, false) {
                        app.players = DetectedPlayers::detect();
                        app.notify(app.players.summary());
                    }
                });
                ui.add_space(12.0);
                settings_card(ui, pal, "Server Switching", |ui| {
                    ui.label(
                        RichText::new("When enabled, if a server fails to connect (e.g. HTTP 429, 403, 404, 5XX, or timeout), the player automatically switches to the next server in the list.")
                            .size(12.0)
                            .color(pal.muted),
                    );
                    ui.add_space(8.0);
                    let on = app.state.settings.auto_switch_servers;
                    let lbl = if on {
                        "Auto-Switch Failed Servers: ON"
                    } else {
                        "Auto-Switch Failed Servers: OFF"
                    };
                    if glass_pill_btn(ui, lbl, Some(Icon::Refresh), pal, on) {
                        app.state.settings.auto_switch_servers = !on;
                        app.dirty_save = true;
                    }
                });
                ui.add_space(12.0);
                settings_card(ui, pal, "Video Stream Cache (Disk Buffering)", |ui| {
                    ui.label(
                        RichText::new("Caches 1 MiB progressive blocks & HLS segments on disk with 2-chunk read-ahead prefetch. Seeking back, pausing/resuming, changing speed, or retrying rate-limited (HTTP 429) links replays instantaneously from disk.")
                            .size(12.0)
                            .color(pal.muted),
                    );
                    ui.add_space(8.0);
                    if ui
                        .checkbox(
                            &mut app.state.settings.video_cache_enabled,
                            "Enable Video Disk Cache (LRU eviction)",
                        )
                        .changed()
                    {
                        app.dirty_save = true;
                    }
                    let mut vmb = app.state.settings.video_cache_mb;
                    if ui
                        .add(egui::Slider::new(&mut vmb, 64..=2048).text("Max Video Cache (MB)"))
                        .changed()
                    {
                        app.state.settings.video_cache_mb = vmb;
                        app.dirty_save = true;
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            med_text(
                                format!("Current Video Cache: {}", format_bytes(video_cache_bytes())),
                                12.0,
                                pal.text,
                            ),
                        );
                        if glass_pill_btn(ui, "Clear Video Cache", Some(Icon::Trash), pal, false) {
                            clear_video_cache();
                            app.notify("Cleared video stream cache");
                        }
                    });
                });
                ui.add_space(12.0);
                settings_card(ui, pal, "Built-in Player Quality", |ui| {
                    ui.label(
                        RichText::new("Supports Auto (matches source), 240p, 360p, 480p, 720p, 1080p, 1440p, and 4K (2160p). Higher resolutions use more CPU and RAM.")
                            .size(12.0)
                            .color(pal.muted),
                    );
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                        for q in VideoQuality::ALL {
                            let selected = app.state.settings.video_quality == q;
                            if glass_pill_btn(ui, q.label(), None, pal, selected) {
                                app.state.settings.video_quality = q;
                                app.dirty_save = true;
                            }
                        }
                    });
                });
            }),
            SettingsPage::UiThemes => self.render_settings_subpage(ui, "UI & Themes", |app, ui| {
                let pal = app.palette;
                settings_card(ui, pal, "Theme Mode", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                        for mode in ThemeMode::ALL {
                            let selected = app.state.settings.theme == mode;
                            if glass_pill_btn(ui, mode.label(), None, pal, selected) {
                                app.state.settings.theme = mode;
                                app.dirty_save = true;
                            }
                        }
                    });
                });
                ui.add_space(12.0);
                settings_card(ui, pal, "Profile Accent Theme", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                        for preset in AccentPreset::ALL {
                            let [r, g, b] = preset.rgb();
                            let swatch = Color32::from_rgb(r, g, b);
                            let selected = app.state.settings.accent == preset;
                            let btn = Button::new(
                                med_text(
                                    preset.label(),
                                    12.5,
                                    if selected { Color32::WHITE } else { pal.text },
                                ),
                            )
                            .fill(if selected { swatch } else { pal.elevated })
                            .stroke(Stroke::new(if selected { 1.6 } else { 0.8 }, swatch))
                            .corner_radius(CornerRadius::same(99))
                            .min_size(Vec2::new(0.0, 34.0));
                            if ui.add(btn).clicked() {
                                app.state.settings.accent = preset;
                                app.dirty_save = true;
                            }
                        }
                    });
                });
            }),
            SettingsPage::UpdatesStorage => self.render_settings_subpage(ui, "Updates & Memory", |app, ui| {
                let pal = app.palette;
                settings_card(ui, pal, "Live Low-Memory Diagnostics", |ui| {
                    let rss_text = app.rss_bytes.map(format_bytes).unwrap_or_else(|| "N/A".into());
                    ui.label(
                        bold_text(
                            format!(
                                "Process RAM (RSS): {rss_text}   •   RAM Posters: {} ({})   •   Video Cache: {}   •   Total Disk: {}",
                                format_bytes(app.images.used_bytes() as u64),
                                app.images.count(),
                                format_bytes(video_cache_bytes()),
                                format_bytes(disk_cache_bytes())
                            ),
                            12.5,
                            pal.text,
                        ),
                    );
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                        let runtimes = [
                            ("Java (.cs3)", Cs3Bridge::is_available()),
                            ("FFmpeg", crate::player::find_ffmpeg().is_some()),
                            ("mpv", app.players.mpv.is_some()),
                            ("VLC", app.players.vlc.is_some()),
                        ];
                        for (lbl, ok) in runtimes {
                            let (bg, fg, tag) = if ok {
                                (APK_TEST_PASS.gamma_multiply(0.18), APK_TEST_PASS, format!("✓ {lbl}"))
                            } else {
                                (pal.elevated, pal.muted, format!("– {lbl}"))
                            };
                            pill_badge(ui, &tag, bg, fg);
                        }
                    });
                    ui.add_space(6.0);
                    let mut limit = app.state.settings.max_image_cache_mb;
                    if ui
                        .add(egui::Slider::new(&mut limit, 8..=128).text("Max Poster Cache (MB)"))
                        .changed()
                    {
                        app.state.settings.max_image_cache_mb = limit;
                        app.images.set_limit_mb(limit);
                        app.dirty_save = true;
                    }
                    let mut vlimit = app.state.settings.video_cache_mb;
                    if ui
                        .add(egui::Slider::new(&mut vlimit, 64..=2048).text("Max Video Cache (MB)"))
                        .changed()
                    {
                        app.state.settings.video_cache_mb = vlimit;
                        app.dirty_save = true;
                    }
                    if ui
                        .checkbox(
                            &mut app.state.settings.prefer_low_ram_cards,
                            "Ultra-Low-RAM mode (skip downloading poster thumbnails)",
                        )
                        .changed()
                    {
                        app.dirty_save = true;
                    }
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if glass_pill_btn(ui, "Clear Video Cache", Some(Icon::Trash), pal, false) {
                            clear_video_cache();
                            app.notify("Cleared video stream cache");
                        }
                        if glass_pill_btn(ui, "Clear Poster & Home Cache", Some(Icon::Trash), pal, false) {
                            app.images.clear();
                            app.cs3_sections.clear();
                            app.cs3_home_rows.clear();
                            app.home_cache_updated_at = 0;
                            clear_disk_cache();
                            app.notify("Cleared RAM, poster, home & video caches");
                        }
                        if glass_pill_btn(ui, "Open Downloads", Some(Icon::Folder), pal, false) {
                            let d = downloads_dir();
                            let _ = std::fs::create_dir_all(&d);
                            let _ = open::that(d);
                        }
                    });
                });
                ui.add_space(12.0);
                settings_card(ui, pal, "App Updates (Read-Only GitHub Check)", |ui| {
                    ui.label(RichText::new(format!("Stream Any Desktop v{APP_VERSION}")).color(pal.text));
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(!app.update_checking, Button::new(med_text("Check Releases", 12.5, pal.text)))
                            .clicked()
                        {
                            app.update_checking = true;
                            app.update_error = None;
                            app.pool.spawn(move |sender| {
                                sender.send(AppEvent::UpdateChecked {
                                    result: check_github_update(),
                                });
                            });
                        }
                        if glass_pill_btn(ui, "Open GitHub Releases", Some(Icon::External), pal, false) {
                            let _ = open::that(GITHUB_RELEASES_URL);
                        }
                        if glass_pill_btn(ui, "Home Screen Guide", Some(Icon::Info), pal, false) {
                            app.guide_step = 0;
                            app.show_guide_modal = true;
                        }
                        if app.update_checking {
                            ui.spinner();
                        }
                    });
                    if let Some(info) = &app.update_info {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(if info.has_newer {
                                format!("New release available: {}", info.tag_name)
                            } else {
                                format!("Up to date (latest: {})", info.tag_name)
                            })
                            .color(pal.accent),
                        );
                    }
                    if let Some(err) = &app.update_error {
                        ui.label(RichText::new(err).size(12.0).color(Color32::from_rgb(0xFF, 0x9F, 0x0A)));
                    }
                });
            }),
            SettingsPage::Extensions => self.render_settings_subpage(ui, "Extensions", |app, ui| {
                app.render_extensions_body(ui);
            }),
        }
    }

    fn render_settings_root(&mut self, ui: &mut egui::Ui) {
        let pal = self.palette;
        Frame::new()
            .inner_margin(Margin::symmetric(20, 18))
            .show(ui, |ui| {
                ui.vertical_centered_justified(|ui| {
                    // Profile Hero Card (exact match to SettingsFragmentScreen.kt!)
                    Frame::new()
                        .fill(pal.card)
                        .stroke(Stroke::new(0.85, pal.border))
                        .corner_radius(CornerRadius::same(24))
                        .inner_margin(Margin::same(18))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let (avatar_rect, _) = ui.allocate_exact_size(Vec2::splat(64.0), Sense::hover());
                                ui.painter().circle_stroke(avatar_rect.center(), 31.0, Stroke::new(2.2, pal.accent));
                                if let Some(logo) = &self.app_logo {
                                    ui.painter().image(
                                        logo.id(),
                                        avatar_rect.shrink(5.0),
                                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                        Color32::WHITE,
                                    );
                                }
                                ui.add_space(12.0);
                                ui.vertical(|ui| {
                                    if self.editing_profile {
                                        ui.horizontal(|ui| {
                                            ui.add(
                                                TextEdit::singleline(&mut self.state.settings.profile_name)
                                                    .desired_width(200.0),
                                            );
                                            if glass_pill_btn(ui, "Done", Some(Icon::Check), pal, true) {
                                                self.editing_profile = false;
                                                self.dirty_save = true;
                                            }
                                        });
                                    } else {
                                        ui.label(bold_text(&self.state.settings.profile_name, 20.0, pal.text));
                                    }
                                    ui.add_space(3.0);
                                    pill_badge(
                                        ui,
                                        &format!("Profile Theme • {}", self.state.settings.accent.label()),
                                        pal.accent.gamma_multiply(0.18),
                                        pal.accent,
                                    );
                                });
                            });
                            ui.add_space(12.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 10.0;
                                if glass_pill_btn(ui, "Edit Profile", Some(Icon::User), pal, false) {
                                    self.editing_profile = !self.editing_profile;
                                }
                                if glass_pill_btn(ui, "Profile Theme", Some(Icon::Palette), pal, true) {
                                    self.settings_page = SettingsPage::UiThemes;
                                }
                            });
                        });

                    ui.add_space(12.0);

                    // Support Stream Any Card (exact match to phone app!)
                    let support_resp = Frame::new()
                        .fill(pal.card)
                        .stroke(Stroke::new(0.85, pal.border))
                        .corner_radius(CornerRadius::same(20))
                        .inner_margin(Margin::symmetric(16, 14))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let (heart_rect, _) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
                                ui.painter().circle_filled(heart_rect.center(), 20.0, pal.accent.gamma_multiply(0.18));
                                draw_icon(
                                    ui.painter(),
                                    heart_rect.center(),
                                    20.0,
                                    Icon::Heart,
                                    Color32::from_rgb(0xFF, 0x37, 0x5F),
                                    true,
                                );
                                ui.add_space(10.0);
                                ui.vertical(|ui| {
                                    ui.label(bold_text("Support Stream Any", 14.5, pal.text));
                                    ui.label(
                                        RichText::new(format!("UPI: {SUPPORT_UPI_ID} • QR & App Pay"))
                                            .size(12.0)
                                            .color(pal.muted),
                                    );
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    pill_badge(ui, "QR", pal.accent, Color32::WHITE);
                                });
                            });
                        })
                        .response
                        .interact(Sense::click());
                    if support_resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        ui.painter().rect_stroke(
                            support_resp.rect,
                            CornerRadius::same(20),
                            Stroke::new(1.2, APK_SUPPORT_PINK.gamma_multiply(0.75)),
                            StrokeKind::Inside,
                        );
                    }
                    if support_resp.clicked() {
                        self.show_support = true;
                    }

                    ui.add_space(12.0);

                    // Search settings glass bar
                    Frame::new()
                        .fill(pal.card)
                        .stroke(Stroke::new(0.75, pal.border))
                        .corner_radius(CornerRadius::same(99))
                        .inner_margin(Margin::symmetric(14, 8))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                icon_widget(ui, Icon::Search, 16.0, pal.muted, false);
                                ui.add(
                                    TextEdit::singleline(&mut self.settings_search)
                                        .frame(Frame::NONE)
                                        .hint_text("Search settings…")
                                        .desired_width(ui.available_width()),
                                );
                            });
                        });

                    ui.add_space(14.0);

                    // Grouped Settings Rows Card (exact phone app structure!)
                    let rows = [
                        (
                            SettingsPage::General,
                            Icon::Sliders,
                            "General",
                            "Home rows, welcome guide, catalog refresh",
                        ),
                        (
                            SettingsPage::Player,
                            Icon::Play,
                            "Player",
                            "Built-in FFmpeg, Auto/240p–4K quality, auto-switch, mpv/VLC",
                        ),
                        (
                            SettingsPage::UiThemes,
                            Icon::Palette,
                            "UI & Themes",
                            "AMOLED, Pure Dark, Light, Dracula, Silent Blue, Lavender",
                        ),
                        (
                            SettingsPage::UpdatesStorage,
                            Icon::Downloads,
                            "Updates & Memory",
                            "Live RSS RAM, poster cache limit, Home Guide, releases",
                        ),
                        (
                            SettingsPage::Extensions,
                            Icon::Extensions,
                            "Extensions",
                            "32 CloudStream repositories, Megix pre-installed, .cs3 plugins",
                        ),
                    ];
                    let q = self.settings_search.trim().to_lowercase();
                    let visible: Vec<_> = rows
                        .into_iter()
                        .filter(|(_, _, t, s)| {
                            q.is_empty()
                                || t.to_lowercase().contains(&q)
                                || s.to_lowercase().contains(&q)
                        })
                        .collect();

                    Frame::new()
                        .fill(pal.card)
                        .stroke(Stroke::new(0.75, pal.border))
                        .corner_radius(CornerRadius::same(22))
                        .inner_margin(Margin::symmetric(6, 6))
                        .show(ui, |ui| {
                            for (idx, (page, icon, title, subtitle)) in visible.iter().enumerate() {
                                let row_resp = Frame::new()
                                    .fill(Color32::TRANSPARENT)
                                    .corner_radius(CornerRadius::same(16))
                                    .inner_margin(Margin::symmetric(12, 11))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            let (icon_box, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
                                            ui.painter().rect_filled(
                                                icon_box,
                                                CornerRadius::same(11),
                                                pal.accent.gamma_multiply(if pal.is_light { 0.14 } else { 0.18 }),
                                            );
                                            draw_icon(ui.painter(), icon_box.center(), 18.0, *icon, pal.accent, false);
                                            ui.add_space(12.0);
                                            ui.vertical(|ui| {
                                                ui.label(med_text(*title, 15.0, pal.text));
                                                ui.label(RichText::new(*subtitle).size(12.0).color(pal.muted));
                                            });
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                icon_widget(ui, Icon::ChevronRight, 16.0, pal.muted, false);
                                            });
                                        });
                                    })
                                    .response
                                    .interact(Sense::click());
                                let row_hover = ui.ctx().animate_bool_with_time(
                                    Id::unique(format!("settings_row_hover_{title}")),
                                    row_resp.hovered(),
                                    0.14,
                                );
                                if row_resp.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if row_hover > 0.01 {
                                    ui.painter().rect_filled(
                                        row_resp.rect,
                                        CornerRadius::same(16),
                                        Color32::from_rgba_unmultiplied(
                                            if pal.is_light { 0 } else { 255 },
                                            if pal.is_light { 0 } else { 255 },
                                            if pal.is_light { 0 } else { 255 },
                                            ((if pal.is_light { 12.0 } else { 18.0 }) * row_hover).round() as u8,
                                        ),
                                    );
                                }
                                if row_resp.clicked() {
                                    self.settings_page = *page;
                                }
                                if idx + 1 < visible.len() {
                                    let y = row_resp.rect.max.y;
                                    ui.painter().line_segment(
                                        [Pos2::new(row_resp.rect.min.x + 60.0, y), Pos2::new(row_resp.rect.max.x - 10.0, y)],
                                        Stroke::new(0.6, pal.hairline),
                                    );
                                }
                            }
                        });

                    ui.add_space(14.0);
                    ui.label(
                        RichText::new(format!("Stream Any Desktop v{APP_VERSION} • Rust + egui (Glow)"))
                            .size(11.5)
                            .color(pal.muted),
                    );
                });
            });
    }

    fn render_settings_subpage(
        &mut self,
        ui: &mut egui::Ui,
        title: &str,
        body: impl FnOnce(&mut Self, &mut egui::Ui),
    ) {
        let pal = self.palette;
        Frame::new()
            .inner_margin(Margin::symmetric(20, 16))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if glass_circle_icon_btn(ui, Icon::Back, 36.0, pal, false) {
                        self.settings_page = SettingsPage::Root;
                    }
                    ui.add_space(8.0);
                    ui.label(bold_text(title, 22.0, pal.text));
                });
                ui.add_space(14.0);
                body(self, ui);
            });
    }

    fn render_extensions_body(&mut self, ui: &mut egui::Ui) {
        let pal = self.palette;
        // Overview banner + 3-segment bar matching fragment_extensions.xml plugin_storage_appbar
        let downloaded_count = self.state.installed_plugins.len();
        let enabled_count = self.state.installed_plugins.iter().filter(|p| p.enabled).count();
        let disabled_count = downloaded_count.saturating_sub(enabled_count);
        let loaded_count = self.cs3_loaded_plugins.len();
        Frame::new()
            .fill(pal.card)
            .stroke(Stroke::new(0.85, pal.card_outer_rim))
            .corner_radius(CornerRadius::same(20))
            .inner_margin(Margin::symmetric(16, 14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 20.0, pal.accent.gamma_multiply(0.18));
                    draw_icon(ui.painter(), r.center(), 18.0, Icon::Extensions, pal.accent, true);
                    ui.add_space(10.0);
                    ui.vertical(|ui| {
                        ui.label(bold_text(
                            format!(
                                "{} Repositories • {} Downloaded • {} Loaded",
                                self.all_repositories().len(),
                                downloaded_count,
                                loaded_count
                            ),
                            13.5,
                            pal.text,
                        ));
                        ui.label(
                            RichText::new(format!(
                                "Native JVM .cs3 Runtime: {} • {} provider(s) active",
                                self.cs3.status_label(),
                                self.cs3_providers.len()
                            ))
                            .size(11.5)
                            .color(if !self.cs3_providers.is_empty() {
                                APK_TEST_PASS
                            } else {
                                pal.muted
                            }),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if glass_pill_btn(ui, "Folder", Some(Icon::Folder), pal, false) {
                            let dir = downloads_dir().join("cs3-plugins");
                            let _ = std::fs::create_dir_all(&dir);
                            let _ = open::that(dir);
                        }
                    });
                });
                ui.add_space(10.0);
                // 3-segment plugin status bar matching plugin_storage_appbar
                let denom = downloaded_count.max(1) as f32;
                let bw = ui.available_width();
                let (br, _) = ui.allocate_exact_size(Vec2::new(bw, 10.0), Sense::hover());
                ui.painter().rect_filled(br, CornerRadius::same(5), pal.elevated);
                let w_loaded = (loaded_count as f32 / denom * bw).min(bw);
                let w_disabled = (disabled_count as f32 / denom * bw).min((bw - w_loaded).max(0.0));
                if w_loaded > 0.0 {
                    ui.painter().rect_filled(Rect::from_min_size(br.min, Vec2::new(w_loaded, br.height())), CornerRadius::same(5), APK_TEST_PASS);
                }
                if w_disabled > 0.0 {
                    ui.painter().rect_filled(Rect::from_min_size(Pos2::new(br.min.x + w_loaded, br.min.y), Vec2::new(w_disabled, br.height())), CornerRadius::ZERO, APK_TEST_WARN);
                }
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    storage_legend_dot(ui, APK_TEST_PASS, &format!("Loaded: {loaded_count}"), pal.text);
                    storage_legend_dot(ui, APK_TEST_WARN, &format!("Disabled: {disabled_count}"), pal.text);
                    storage_legend_dot(ui, pal.muted.gamma_multiply(0.55), &format!("Downloaded: {downloaded_count}"), pal.muted);
                });
            });
        ui.add_space(10.0);

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            for (t, label) in [
                (ExtTab::Repos, format!("Repos ({})", self.all_repositories().len())),
                (ExtTab::Installed, format!("Installed ({})", self.state.installed_plugins.len())),
            ] {
                if glass_pill_btn(ui, &label, None, pal, self.ext_tab == t) {
                    self.ext_tab = t;
                    if t != ExtTab::Repos {
                        self.open_repo_url = None;
                    }
                }
            }
        });
        ui.add_space(12.0);

        match self.ext_tab {
            ExtTab::Repos => self.render_repos_tab(ui),
            ExtTab::Installed => self.render_installed_plugins_tab(ui),
        }
    }

    fn render_installed_plugins_tab(&mut self, ui: &mut egui::Ui) {
        let pal = self.palette;

        // If user opened a loaded CloudStream provider, show its live catalog + search view!
        if let Some(active_prov) = self.cs3_active_provider.clone() {
            ui.horizontal(|ui| {
                if glass_circle_icon_btn(ui, Icon::Back, 34.0, pal, false) {
                    self.cs3_active_provider = None;
                }
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.label(bold_text(&active_prov, 18.0, pal.text));
                    ui.label(RichText::new("Live CloudStream .cs3 provider (JVM runtime)").size(11.5).color(pal.muted));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if glass_circle_icon_btn(ui, Icon::Refresh, 32.0, pal, false) {
                        self.load_cs3_provider_home(active_prov.clone());
                    }
                });
            });
            ui.add_space(10.0);

            let mut do_search = false;
            Frame::new()
                .fill(pal.card)
                .stroke(Stroke::new(0.75, pal.border))
                .corner_radius(CornerRadius::same(99))
                .inner_margin(Margin::symmetric(14, 7))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        icon_widget(ui, Icon::Search, 15.0, pal.muted, false);
                        let resp = ui.add(
                            TextEdit::singleline(&mut self.cs3_search_query)
                                .frame(Frame::NONE)
                                .hint_text(format!("Search {active_prov}…"))
                                .desired_width((ui.available_width() - 90.0).max(160.0)),
                        );
                        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            do_search = true;
                        }
                        if glass_pill_btn(ui, "Search", None, pal, true) {
                            do_search = true;
                        }
                    });
                });
            if do_search {
                let q = self.cs3_search_query.trim().to_string();
                if q.is_empty() {
                    self.load_cs3_provider_home(active_prov.clone());
                } else {
                    self.cs3_feed_loading = true;
                    self.cs3_feed_error = None;
                    let cs3 = self.cs3.clone();
                    let prov = active_prov.clone();
                    self.pool.spawn(move |sender| {
                        let t0 = Instant::now();
                        let result = cs3.search(&prov, &q);
                        let elapsed_ms = t0.elapsed().as_millis().min(u64::MAX as u128) as u64;
                        sender.send(AppEvent::Cs3FeedLoaded {
                            provider: prov,
                            elapsed_ms,
                            result,
                        });
                    });
                }
            }
            ui.add_space(10.0);

            if self.cs3_feed_loading {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(format!("Loading from {active_prov}…")).color(pal.muted));
                });
            }
            if let Some(err) = &self.cs3_feed_error {
                ui.colored_label(Color32::from_rgb(0xFF, 0x45, 0x3A), err);
            }
            let items = self.cs3_feed_items.clone();
            if items.is_empty() && !self.cs3_feed_loading && self.cs3_feed_error.is_none() {
                empty_card(
                    ui,
                    pal,
                    "No items returned yet. Try searching above or check if this plugin requires Android WebView.",
                );
            } else {
                self.render_media_grid(ui, &items);
            }
            return;
        }

        if !self.cs3_providers.is_empty() {
            settings_card(ui, pal, &format!("Active Providers ({})", self.cs3_providers.len()), |ui| {
                let mut open_prov: Option<String> = None;
                for prov in &self.cs3_providers {
                    Frame::new()
                        .fill(pal.elevated)
                        .stroke(Stroke::new(0.75, pal.border))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(bold_text(&prov.name, 13.5, pal.text));
                                        pill_badge(ui, &prov.lang, pal.accent.gamma_multiply(0.18), pal.accent);
                                    });
                                    ui.label(RichText::new(format!("{} • {}", prov.main_url, prov.supported_types.join(", "))).size(11.0).color(pal.muted));
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if glass_pill_btn(ui, "Browse", Some(Icon::Play), pal, true) {
                                        open_prov = Some(prov.name.clone());
                                    }
                                });
                            });
                        });
                    ui.add_space(5.0);
                }
                if let Some(p) = open_prov {
                    self.cs3_active_provider = Some(p.clone());
                    self.cs3_search_query.clear();
                    self.load_cs3_provider_home(p);
                }
            });
            ui.add_space(12.0);
        }

        if self.state.installed_plugins.is_empty() {
            empty_card(
                ui,
                pal,
                "No .cs3 extensions downloaded yet. Open any repository in the Repos tab to download plugins.",
            );
            return;
        }
        let mut delete_target: Option<(String, String)> = None;
        let mut load_target: Option<(String, String)> = None;
        let mut browse_target: Option<String> = None;
        let mut toggled = false;
        let host_ok = Cs3Bridge::is_available();
        for plugin in &mut self.state.installed_plugins {
            let tile_color = plugin_tile_color(&plugin.name);
            let is_loading = self.cs3_loading.contains(&plugin.internal_name);
            let loaded_provs = self.cs3_loaded_plugins.get(&plugin.internal_name).cloned();
            Frame::new()
                .fill(pal.card)
                .stroke(Stroke::new(
                    if loaded_provs.is_some() { 1.0 } else { 0.75 },
                    if loaded_provs.is_some() {
                        Color32::from_rgb(0x34, 0xC7, 0x59).gamma_multiply(0.55)
                    } else {
                        pal.border
                    },
                ))
                .corner_radius(CornerRadius::same(16))
                .inner_margin(Margin::symmetric(14, 11))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let (tile_rect, _) = ui.allocate_exact_size(Vec2::splat(42.0), Sense::hover());
                        ui.painter().rect_filled(tile_rect, CornerRadius::same(12), tile_color.gamma_multiply(0.22));
                        ui.painter().rect_stroke(tile_rect, CornerRadius::same(12), Stroke::new(1.0, tile_color.gamma_multiply(0.55)), StrokeKind::Inside);
                        let initial = plugin.name.chars().next().unwrap_or('E').to_uppercase().to_string();
                        ui.painter().text(tile_rect.center(), Align2::CENTER_CENTER, initial, FontId::new(17.0, FontFamily::Name("bold".into())), tile_color);

                        ui.add_space(10.0);
                        ui.vertical(|ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(bold_text(&plugin.name, 14.0, pal.text));
                                if let Some(v) = plugin.version {
                                    pill_badge(ui, &format!("v{v}"), pal.elevated, pal.muted);
                                }
                                pill_badge(
                                    ui,
                                    &format_bytes(plugin.file_size),
                                    Color32::from_rgb(0x34, 0xC7, 0x59).gamma_multiply(0.18),
                                    Color32::from_rgb(0x4C, 0xE0, 0x72),
                                );
                                if loaded_provs.is_some() {
                                    pill_badge(
                                        ui,
                                        "LOADED",
                                        Color32::from_rgb(0x34, 0xC7, 0x59).gamma_multiply(0.22),
                                        Color32::from_rgb(0x4C, 0xE0, 0x72),
                                    );
                                } else if self.cs3_load_errors.contains_key(&plugin.internal_name) {
                                    pill_badge(
                                        ui,
                                        "FAILED",
                                        Color32::from_rgb(0xFF, 0x45, 0x3A).gamma_multiply(0.22),
                                        Color32::from_rgb(0xFF, 0x69, 0x61),
                                    );
                                } else {
                                    pill_badge(ui, "CS3 JVM", pal.elevated, pal.muted);
                                }
                            });
                            if let Some(err) = self.cs3_load_errors.get(&plugin.internal_name) {
                                ui.label(RichText::new(err).size(11.0).color(Color32::from_rgb(0xFF, 0x69, 0x61)));
                            }
                            ui.label(RichText::new(&plugin.file_path).size(11.0).color(pal.muted));
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            if glass_circle_icon_btn(ui, Icon::Trash, 32.0, pal, false) {
                                delete_target = Some((plugin.internal_name.clone(), plugin.file_path.clone()));
                            }
                            if let Some(provs) = loaded_provs {
                                if let Some(first) = provs.first() {
                                    if glass_pill_btn(ui, "Browse", Some(Icon::Play), pal, true) {
                                        browse_target = Some(first.clone());
                                    }
                                }
                            } else if is_loading {
                                ui.spinner();
                            } else if ui
                                .add_enabled(
                                    host_ok,
                                    Button::new(bold_text("Load", 12.0, Color32::WHITE))
                                        .fill(pal.accent)
                                        .corner_radius(CornerRadius::same(99)),
                                )
                                .clicked()
                            {
                                load_target = Some((plugin.internal_name.clone(), plugin.file_path.clone()));
                            }
                            let label = if plugin.enabled { "Enabled" } else { "Disabled" };
                            if glass_pill_btn(ui, label, Some(if plugin.enabled { Icon::Check } else { Icon::Close }), pal, plugin.enabled) {
                                plugin.enabled = !plugin.enabled;
                                toggled = true;
                            }
                        });
                    });
                });
            ui.add_space(8.0);
        }
        if toggled {
            self.dirty_save = true;
        }
        if let Some((iname, path)) = load_target {
            self.cs3_loading.insert(iname.clone());
            let cs3 = self.cs3.clone();
            self.pool.spawn(move |sender| {
                let result = cs3.load_plugin(&path);
                let providers = cs3.list_providers().unwrap_or_default();
                sender.send(AppEvent::Cs3PluginLoaded {
                    internal_name: iname,
                    result,
                    providers,
                });
            });
        }
        if let Some(prov) = browse_target {
            self.cs3_active_provider = Some(prov.clone());
            self.cs3_search_query.clear();
            self.load_cs3_provider_home(prov);
        }
        if let Some((iname, path)) = delete_target {
            let _ = delete_plugin_file(&path);
            self.state.installed_plugins.retain(|p| p.internal_name != iname);
            self.cs3_loaded_plugins.remove(&iname);
            self.dirty_save = true;
            self.notify(format!("Deleted {iname}.cs3"));
        }
    }

    fn load_cs3_provider_home(&mut self, provider: String) {
        self.cs3_feed_loading = true;
        self.cs3_feed_error = None;
        self.cs3_feed_items.clear();
        let cs3 = self.cs3.clone();
        self.pool.spawn(move |sender| {
            let t0 = Instant::now();
            let result = cs3.get_home(&provider);
            let elapsed_ms = t0.elapsed().as_millis().min(u64::MAX as u128) as u64;
            sender.send(AppEvent::Cs3FeedLoaded {
                provider,
                elapsed_ms,
                result,
            });
        });
    }

    fn render_repos_tab(&mut self, ui: &mut egui::Ui) {
        let pal = self.palette;

        // If a repository is opened, show full-width APK-style plugin list page with Back button!
        if let Some(open_url) = self.open_repo_url.clone() {
            let repo_meta = self.all_repositories().into_iter().find(|r| r.url == open_url);
            let repo_title = repo_meta.as_ref().map(|r| r.name.clone()).unwrap_or_else(|| "Repository".into());
            let loading = *self.repo_loading.get(&open_url).unwrap_or(&false);
            let err = self.repo_errors.get(&open_url).cloned();
            let cached = self.repo_cache.get(&open_url).cloned();

            ui.horizontal(|ui| {
                if glass_circle_icon_btn(ui, Icon::Back, 34.0, pal, false) {
                    self.open_repo_url = None;
                }
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.label(bold_text(&repo_title, 18.0, pal.text));
                    if let Some(r) = &repo_meta {
                        ui.label(RichText::new(&r.description).size(11.5).color(pal.muted));
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if glass_circle_icon_btn(ui, Icon::Refresh, 32.0, pal, false) {
                        self.trigger_fetch_repo(open_url.clone());
                    }
                    if let Some(data) = &cached {
                        if !data.plugins.is_empty() && glass_pill_btn(ui, "Download All", Some(Icon::Downloads), pal, true) {
                            let mut queued = 0;
                            for p in &data.plugins {
                                let exists = self.state.installed_plugins.iter().any(|ip| ip.internal_name.eq_ignore_ascii_case(&p.internal_name));
                                let busy = self.plugin_downloading.contains(&p.internal_name);
                                if !exists && !busy {
                                    self.plugin_downloading.insert(p.internal_name.clone());
                                    let p_clone = p.clone();
                                    let r_url = open_url.clone();
                                    queued += 1;
                                    self.pool.spawn(move |sender| {
                                        let result = download_plugin_file(&p_clone);
                                        sender.send(AppEvent::PluginDownloaded {
                                            plugin: p_clone,
                                            repo_url: r_url,
                                            result,
                                        });
                                    });
                                    if queued >= 10 {
                                        break;
                                    }
                                }
                            }
                            if queued > 0 {
                                self.notify(format!("Queued {queued} plugin download(s)…"));
                            } else {
                                self.notify("All plugins shown are already downloaded.");
                            }
                        }
                    }
                });
            });
            ui.add_space(10.0);

            // Search + Language Filter Chips (matching APK ExtensionsScreen.kt!)
            Frame::new()
                .fill(pal.card)
                .stroke(Stroke::new(0.75, pal.border))
                .corner_radius(CornerRadius::same(99))
                .inner_margin(Margin::symmetric(14, 7))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        icon_widget(ui, Icon::Search, 15.0, pal.muted, false);
                        ui.add(
                            TextEdit::singleline(&mut self.plugin_filter)
                                .frame(Frame::NONE)
                                .hint_text("Search extensions in this repository…")
                                .desired_width(ui.available_width()),
                        );
                    });
                });
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for lang in ["All", "en", "hi", "multi"] {
                    let active = self.plugin_lang_filter.eq_ignore_ascii_case(lang);
                    if glass_pill_btn(ui, lang, None, pal, active) {
                        self.plugin_lang_filter = lang.into();
                    }
                }
            });
            ui.add_space(10.0);

            if loading {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new("Fetching repository plugin list…").color(pal.muted));
                });
            }
            if let Some(e) = err {
                ui.colored_label(Color32::from_rgb(0xFF, 0x45, 0x3A), e);
            }
            if let Some(data) = cached {
                let pf = self.plugin_filter.trim().to_lowercase();
                let lf = self.plugin_lang_filter.to_lowercase();
                let mut delete_target: Option<(String, String)> = None;
                let mut start_downloads: Vec<crate::models::PluginEntry> = Vec::new();

                for plugin in data.plugins.iter().filter(|p| {
                    let name_ok = pf.is_empty()
                        || p.name.to_lowercase().contains(&pf)
                        || p.internal_name.to_lowercase().contains(&pf)
                        || p.description.as_deref().unwrap_or("").to_lowercase().contains(&pf);
                    let lang_ok = lf == "all"
                        || p.language
                            .as_deref()
                            .unwrap_or("")
                            .to_lowercase()
                            .contains(&lf);
                    name_ok && lang_ok
                }) {
                    let installed = self
                        .state
                        .installed_plugins
                        .iter()
                        .find(|ip| ip.internal_name.eq_ignore_ascii_case(&plugin.internal_name))
                        .cloned();
                    let is_busy = self.plugin_downloading.contains(&plugin.internal_name);
                    let tile_color = plugin_tile_color(&plugin.name);

                    Frame::new()
                        .fill(pal.card)
                        .stroke(Stroke::new(
                            if installed.is_some() { 1.0 } else { 0.75 },
                            if installed.is_some() {
                                Color32::from_rgb(0x34, 0xC7, 0x59).gamma_multiply(0.55)
                            } else {
                                pal.border
                            },
                        ))
                        .corner_radius(CornerRadius::same(16))
                        .inner_margin(Margin::symmetric(14, 10))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                // Monogram icon tile matching ExtensionsScreen.kt!
                                let (tile_rect, _) = ui.allocate_exact_size(Vec2::splat(42.0), Sense::hover());
                                ui.painter().rect_filled(tile_rect, CornerRadius::same(12), tile_color.gamma_multiply(0.22));
                                ui.painter().rect_stroke(tile_rect, CornerRadius::same(12), Stroke::new(1.0, tile_color.gamma_multiply(0.55)), StrokeKind::Inside);
                                let initial = plugin.name.chars().next().unwrap_or('P').to_uppercase().to_string();
                                ui.painter().text(tile_rect.center(), Align2::CENTER_CENTER, initial, FontId::new(17.0, FontFamily::Name("bold".into())), tile_color);

                                ui.add_space(10.0);
                                ui.vertical(|ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing.x = 5.0;
                                        ui.label(bold_text(&plugin.name, 14.0, pal.text));
                                        if let Some(v) = plugin.version {
                                            pill_badge(ui, &format!("v{v}"), pal.elevated, pal.muted);
                                        }
                                        if let Some(sz) = plugin.file_size {
                                            if sz > 0 {
                                                pill_badge(ui, &format_bytes(sz), pal.elevated, pal.muted);
                                            }
                                        }
                                        if let Some(l) = &plugin.language {
                                            pill_badge(ui, l, pal.accent.gamma_multiply(0.16), pal.accent);
                                        }
                                        if plugin.preinstalled {
                                            pill_badge(
                                                ui,
                                                "MEGIX",
                                                Color32::from_rgb(0x34, 0xC7, 0x59).gamma_multiply(0.18),
                                                Color32::from_rgb(0x4C, 0xE0, 0x72),
                                            );
                                        }
                                    });
                                    if let Some(desc) = &plugin.description {
                                        if !desc.is_empty() {
                                            ui.label(RichText::new(truncate_chars(desc, 110)).size(11.5).color(pal.muted));
                                        }
                                    }
                                    if !plugin.tv_types.is_empty() {
                                        ui.label(RichText::new(plugin.tv_types.join(" • ")).size(11.0).color(pal.muted));
                                    }
                                });

                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    if is_busy {
                                        ui.spinner();
                                        pill_badge(ui, "DOWNLOADING", pal.accent.gamma_multiply(0.18), pal.accent);
                                    } else if let Some(ip) = installed {
                                        if glass_circle_icon_btn(ui, Icon::Trash, 32.0, pal, false) {
                                            delete_target = Some((ip.internal_name, ip.file_path));
                                        }
                                        pill_badge(
                                            ui,
                                            "DOWNLOADED",
                                            Color32::from_rgb(0x34, 0xC7, 0x59).gamma_multiply(0.22),
                                            Color32::from_rgb(0x4C, 0xE0, 0x72),
                                        );
                                    } else if glass_pill_btn(ui, "Download", Some(Icon::Downloads), pal, true) {
                                        start_downloads.push(plugin.clone());
                                    }
                                });
                            });
                        });
                    ui.add_space(7.0);
                }

                for p_clone in start_downloads {
                    self.plugin_downloading.insert(p_clone.internal_name.clone());
                    let r_url = open_url.clone();
                    self.pool.spawn(move |sender| {
                        let result = download_plugin_file(&p_clone);
                        sender.send(AppEvent::PluginDownloaded {
                            plugin: p_clone,
                            repo_url: r_url,
                            result,
                        });
                    });
                }
                if let Some((iname, path)) = delete_target {
                    let _ = delete_plugin_file(&path);
                    self.state.installed_plugins.retain(|p| p.internal_name != iname);
                    self.dirty_save = true;
                    self.notify(format!("Deleted {iname}.cs3"));
                }
            }
            return;
        }

        // Top level: Add custom repo + full-width stacked repository cards (exact APK style!)
        settings_card(ui, pal, "Add Custom Repository", |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    TextEdit::singleline(&mut self.custom_repo_name)
                        .hint_text("Repo name")
                        .desired_width(150.0),
                );
                ui.add(
                    TextEdit::singleline(&mut self.custom_repo_url)
                        .hint_text("https://.../repo.json")
                        .desired_width(300.0),
                );
                if glass_pill_btn(ui, "Add Repo", Some(Icon::Plus), pal, true) {
                    let url = self.custom_repo_url.trim().to_string();
                    if !url.is_empty() {
                        let name = if self.custom_repo_name.trim().is_empty() {
                            "Custom Repository".into()
                        } else {
                            self.custom_repo_name.trim().to_string()
                        };
                        self.state.custom_repos.insert(
                            0,
                            RepositoryInfo {
                                name,
                                url: url.clone(),
                                description: "Added manually".into(),
                                icon_url: None,
                                builtin: false,
                                preinstalled: false,
                            },
                        );
                        self.custom_repo_name.clear();
                        self.custom_repo_url.clear();
                        self.open_repo_url = Some(url.clone());
                        self.dirty_save = true;
                        self.trigger_fetch_repo(url);
                    }
                }
            });
        });
        ui.add_space(10.0);

        Frame::new()
            .fill(pal.card)
            .stroke(Stroke::new(0.75, pal.border))
            .corner_radius(CornerRadius::same(99))
            .inner_margin(Margin::symmetric(14, 7))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    icon_widget(ui, Icon::Search, 15.0, pal.muted, false);
                    ui.add(
                        TextEdit::singleline(&mut self.repo_filter)
                            .frame(Frame::NONE)
                            .hint_text("Filter 32 built-in repositories…")
                            .desired_width(ui.available_width()),
                    );
                });
            });
        ui.add_space(10.0);

        let all_repos = self.all_repositories();
        let needle = self.repo_filter.trim().to_lowercase();
        let mut remove_custom_url = None;
        for repo in all_repos.into_iter().filter(|r| {
            needle.is_empty()
                || r.name.to_lowercase().contains(&needle)
                || r.description.to_lowercase().contains(&needle)
        }) {
            let cached_count = self.repo_cache.get(&repo.url).map(|c| c.plugins.len());
            let tile_color = plugin_tile_color(&repo.name);
            let card_resp = Frame::new()
                .fill(pal.card)
                .stroke(Stroke::new(0.75, pal.border))
                .corner_radius(CornerRadius::same(16))
                .inner_margin(Margin::symmetric(14, 11))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let (tile_rect, _) = ui.allocate_exact_size(Vec2::splat(42.0), Sense::hover());
                        ui.painter().rect_filled(tile_rect, CornerRadius::same(12), tile_color.gamma_multiply(0.20));
                        ui.painter().rect_stroke(tile_rect, CornerRadius::same(12), Stroke::new(1.0, tile_color.gamma_multiply(0.55)), StrokeKind::Inside);
                        let initial = repo.name.chars().next().unwrap_or('R').to_uppercase().to_string();
                        ui.painter().text(tile_rect.center(), Align2::CENTER_CENTER, initial, FontId::new(17.0, FontFamily::Name("bold".into())), tile_color);

                        ui.add_space(10.0);
                        ui.vertical(|ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                ui.label(bold_text(&repo.name, 14.0, pal.text));
                                if repo.preinstalled {
                                    pill_badge(
                                        ui,
                                        "PRE-INSTALLED",
                                        Color32::from_rgb(0x34, 0xC7, 0x59).gamma_multiply(0.20),
                                        Color32::from_rgb(0x4C, 0xE0, 0x72),
                                    );
                                }
                                if let Some(n) = cached_count {
                                    pill_badge(ui, &format!("{n} plugins"), pal.elevated, pal.muted);
                                }
                            });
                            ui.label(RichText::new(&repo.description).size(11.5).color(pal.muted));
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            icon_widget(ui, Icon::ChevronRight, 16.0, pal.muted, false);
                            if !repo.builtin && glass_circle_icon_btn(ui, Icon::Trash, 28.0, pal, false) {
                                remove_custom_url = Some(repo.url.clone());
                            }
                        });
                    });
                })
                .response
                .interact(Sense::click());
            if card_resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                ui.painter().rect_stroke(card_resp.rect, CornerRadius::same(16), Stroke::new(1.2, pal.accent), StrokeKind::Inside);
            }
            if card_resp.clicked() && remove_custom_url.is_none() {
                self.plugin_filter.clear();
                self.plugin_lang_filter = "All".into();
                self.open_repo_url = Some(repo.url.clone());
                if !self.repo_cache.contains_key(&repo.url) {
                    self.trigger_fetch_repo(repo.url.clone());
                }
            }
            ui.add_space(7.0);
        }
        if let Some(u) = remove_custom_url {
            self.state.custom_repos.retain(|r| r.url != u);
            self.dirty_save = true;
        }
    }

    // =====================================================================
    // FULL-PAGE MOVIE / SHOW DETAILS
    // =====================================================================
    fn render_detail_page(&mut self, ui: &mut egui::Ui, ctx: &Context) {
        let Some(d) = self.detail.as_ref() else {
            return;
        };
        let pal = self.palette;
        let item = d.item.clone();
        let description = d.description.clone();
        let backdrop_url = d.backdrop_url.clone();
        let runtime = d.runtime.clone();
        let trailer_url = d.trailer_url.clone();
        let detail_year = d.year.clone().or_else(|| item.year.clone());
        let detail_rating = d.rating.clone().or_else(|| item.rating.clone());
        let show_status = d.show_status.clone();
        let content_rating = d.content_rating.clone();
        let coming_soon = d.coming_soon;
        let tags = d.tags.clone();
        let seasons_meta = d.seasons.clone();
        let actors = d.actors.clone();
        let recommendations = d.recommendations.clone();
        let episodes = d.episodes.clone();
        let streams = d.streams.clone();
        let movie_data = d.movie_data.clone();
        let loading = d.loading;
        let error = d.error.clone();

        let width = ui.available_width();
        let hero_h = 260.0_f32;
        let (hero_rect, _) = ui.allocate_exact_size(Vec2::new(width, hero_h), Sense::hover());
        let painter = ui.painter();
        painter.rect_filled(hero_rect, CornerRadius::ZERO, pal.surface);

        let detail_parallax = (self.detail_scroll_y * 0.34).clamp(0.0, 96.0);
        let detail_fade = (self.detail_scroll_y / 260.0).clamp(0.0, 0.55);
        let hero_img_url = backdrop_url.as_deref().or(item.poster_url.as_deref());
        if !self.state.settings.prefer_low_ram_cards {
            if let Some(url) = hero_img_url {
                if let Some((tex, fade)) = self.images.get_or_fetch_with_alpha(url, &self.pool) {
                    let a = (175.0 * fade).round() as u8;
                    let clipped = painter.with_clip_rect(hero_rect);
                    draw_cover_image(&clipped, tex, hero_rect.translate(Vec2::new(0.0, detail_parallax)), a);
                    if fade < 0.999 {
                        ctx.request_repaint();
                    }
                }
            }
        }
        if detail_fade > 0.01 {
            painter.rect_filled(
                hero_rect,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(pal.bg.r(), pal.bg.g(), pal.bg.b(), (detail_fade * 180.0).round() as u8),
            );
        }
        draw_vertical_gradient(painter, hero_rect, Color32::from_rgba_unmultiplied(pal.bg.r(), pal.bg.g(), pal.bg.b(), 80), pal.bg);

        // Floating Liquid Glass top bar matching fragment_result_swipe.xml:
        // Left: Back circle orb   |   Right: Favorite, Copy Link, Browser, Search Providers orbs
        let top_bar_rect = Rect::from_min_size(hero_rect.min + Vec2::new(16.0, 14.0), Vec2::new(width - 32.0, 42.0));
        let mut bar_ui = ui.new_child(egui::UiBuilder::new().max_rect(top_bar_rect));
        let mut close_detail = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let mut status_req: Option<LibraryStatus> = None;
        let mut search_other_providers: Option<String> = None;
        let is_fav = self.library_status_for(&item.id) == Some(LibraryStatus::Favorite);
        bar_ui.horizontal(|ui| {
            if glass_circle_icon_btn(ui, Icon::Back, 36.0, pal, false) {
                close_detail = true;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if glass_circle_icon_btn(ui, Icon::Search, 36.0, pal, false) {
                    let clean_q = clean_search_title(&item.title);
                    if !clean_q.is_empty() {
                        search_other_providers = Some(clean_q);
                    }
                }
                if let Some(ext) = &item.external_url {
                    if glass_circle_icon_btn(ui, Icon::External, 36.0, pal, false) {
                        let _ = open::that(ext);
                    }
                    if glass_circle_icon_btn(ui, Icon::Info, 36.0, pal, false) {
                        ui.ctx().copy_text(ext.clone());
                        self.notify("Copied link to clipboard");
                    }
                }
                if glass_circle_icon_btn(ui, Icon::Heart, 36.0, pal, is_fav) {
                    status_req = Some(LibraryStatus::Favorite);
                }
            });
        });

        // Info header overlapping hero bottom
        let mut play_req: Option<StreamLink> = None;
        let mut external_req: Option<StreamLink> = None;
        let mut download_req: Option<(String, String)> = None;
        let mut resolve_hero_ep: Option<(String, String, String)> = None;
        let query_addons = false;

        Frame::new()
            .inner_margin(Margin {
                left: 24,
                right: 24,
                top: 0,
                bottom: 24,
            })
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let poster_size = Vec2::new(150.0, 215.0);
                    let tex_opt = if !self.state.settings.prefer_low_ram_cards {
                        item.poster_url
                            .as_deref()
                            .and_then(|u| self.images.get_or_fetch_with_alpha(u, &self.pool))
                    } else {
                        None
                    };
                    if let Some((t, fade)) = tex_opt {
                        let (r, _) = ui.allocate_exact_size(poster_size, Sense::hover());
                        let uv = cover_uv(t, r);
                        let a = (255.0 * fade).round() as u8;
                        egui::Image::new(t)
                            .uv(uv)
                            .corner_radius(CornerRadius::same(16))
                            .tint(Color32::from_rgba_unmultiplied(255, 255, 255, a))
                            .paint_at(ui, r);
                        if fade < 0.999 {
                            ctx.request_repaint();
                        }
                    } else {
                        let (r, _) = ui.allocate_exact_size(poster_size, Sense::hover());
                        ui.painter().rect_filled(r, CornerRadius::same(16), pal.elevated);
                        draw_icon(ui.painter(), r.center(), 36.0, Icon::Film, pal.muted, false);
                    }
                    ui.add_space(18.0);
                    ui.vertical(|ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(6.0, 5.0);
                            pill_badge(ui, item.kind.label(), pal.accent.gamma_multiply(0.22), pal.accent);
                            pill_badge(ui, &item.source, pal.elevated, pal.muted);
                            if let Some(st) = &show_status {
                                let (bg, fg) = if st.eq_ignore_ascii_case("Ongoing") {
                                    (APK_ONGOING_RED.gamma_multiply(0.24), APK_ONGOING_RED)
                                } else {
                                    (APK_TEST_PASS.gamma_multiply(0.22), APK_TEST_PASS)
                                };
                                pill_badge(ui, st, bg, fg);
                            }
                            if coming_soon {
                                pill_badge(ui, "COMING SOON", APK_TEST_WARN.gamma_multiply(0.22), APK_TEST_WARN);
                            }
                            if let Some(cr) = &content_rating {
                                pill_badge(ui, cr, pal.elevated, pal.text);
                            }
                            if let Some(y) = &detail_year {
                                pill_badge(ui, y, pal.elevated, pal.text);
                            }
                            if let Some(rt) = &runtime {
                                pill_badge(ui, rt, pal.elevated, pal.text);
                            }
                            if let Some(r) = &detail_rating {
                                star_badge(ui, r, Color32::from_rgba_unmultiplied(255, 196, 0, 40), APK_IMDB_GOLD);
                            }
                        });
                        ui.add_space(6.0);
                        let (clean_t, rel_tags) = clean_display_title(&item.title);
                        ui.label(bold_text(clean_t, 26.0, pal.text));
                        if let Some(t_str) = rel_tags {
                            ui.label(RichText::new(t_str).size(11.5).color(pal.muted));
                        }
                        if !tags.is_empty() {
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                                for tg in tags.iter().take(8) {
                                    pill_badge(ui, tg, pal.surface, pal.muted);
                                }
                            });
                        }
                        ui.add_space(12.0);
                        // Primary CTA + Circular Liquid Glass Actions (matches fragment_result_swipe.xml!)
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            if let Some(first) = streams
                                .iter()
                                .find(|s| s.is_directly_streamable())
                                .or_else(|| streams.first())
                            {
                                let movie_resume = if episodes.is_empty() {
                                    self.resume_position_for(&item.id, None)
                                } else {
                                    0.0
                                };
                                let play_lbl = if movie_resume >= 5.0 {
                                    format!("   Resume {}", format_player_time(movie_resume))
                                } else {
                                    "   Watch Now".to_string()
                                };
                                let wbtn = Button::new(bold_text(play_lbl, 13.5, Color32::BLACK))
                                    .fill(Color32::WHITE)
                                    .corner_radius(CornerRadius::same(99))
                                    .min_size(Vec2::new(146.0, 42.0));
                                let wr = ui.add(wbtn);
                                draw_icon(ui.painter(), Pos2::new(wr.rect.min.x + 22.0, wr.rect.center().y), 14.0, Icon::Play, Color32::BLACK, true);
                                if wr.clicked() {
                                    self.pending_resume_seek = Some(movie_resume);
                                    play_req = Some(first.clone());
                                }
                                if movie_resume >= 5.0 && glass_pill_btn(ui, "Start Over", Some(Icon::Refresh), pal, false) {
                                    self.pending_resume_seek = Some(0.0);
                                    play_req = Some(first.clone());
                                }
                                if glass_circle_icon_btn(ui, Icon::External, 40.0, pal, false) {
                                    external_req = Some(first.clone());
                                }
                                if !first.is_live && first.url.starts_with("http") {
                                    if glass_circle_icon_btn(ui, Icon::Downloads, 40.0, pal, false) {
                                        download_req = Some((item.title.clone(), first.url.clone()));
                                    }
                                }
                            } else if !episodes.is_empty() {
                                let resume_key = self.state.last_watched_ep.get(&item.id).cloned();
                                let ep_q = self.build_dub_scoped_ep_queue(&item.id, &episodes);
                                let hero_idx = resume_key
                                    .as_deref()
                                    .and_then(|rk| ep_q.iter().position(|(_, k)| k == rk))
                                    .unwrap_or(0);
                                if let Some((first_ep, first_ep_key)) = ep_q.get(hero_idx).cloned() {
                                    let ep_resume = self.resume_position_for(&item.id, Some(&first_ep_key));
                                    if let Some(rest) = first_ep.direct_url.as_deref().and_then(|u| u.strip_prefix("cs3link:")) {
                                        if let Some((prov, data)) = rest.split_once('|') {
                                            let ep_badge = format_episode_badge(&first_ep);
                                            let label = if loading {
                                                "   Loading…".to_string()
                                            } else if ep_resume >= 5.0 {
                                                format!("   Resume {ep_badge} • {}", format_player_time(ep_resume))
                                            } else if resume_key.is_some() {
                                                format!("   Resume {ep_badge}")
                                            } else {
                                                format!("   Play {ep_badge}")
                                            };
                                            let wbtn = Button::new(bold_text(label, 13.5, Color32::BLACK))
                                                .fill(Color32::WHITE)
                                                .corner_radius(CornerRadius::same(99))
                                                .min_size(Vec2::new(152.0, 42.0));
                                            let wr = ui.add_enabled(!loading, wbtn);
                                            draw_icon(ui.painter(), Pos2::new(wr.rect.min.x + 22.0, wr.rect.center().y), 14.0, Icon::Play, Color32::BLACK, true);
                                            if wr.clicked() {
                                                self.playing_episodes_queue = ep_q.clone();
                                                self.playing_episode_idx = hero_idx;
                                                self.playing_episode_key = Some(first_ep_key.clone());
                                                self.playing_episode_label = Some(ep_badge.clone());
                                                self.pending_resume_seek = Some(ep_resume);
                                                resolve_hero_ep = Some((
                                                    prov.to_string(),
                                                    data.to_string(),
                                                    first_ep_key.clone(),
                                                ));
                                            }
                                            if ep_resume >= 5.0 && !loading && glass_pill_btn(ui, "Start Over", Some(Icon::Refresh), pal, false) {
                                                self.playing_episodes_queue = ep_q.clone();
                                                self.playing_episode_idx = hero_idx;
                                                self.playing_episode_key = Some(first_ep_key.clone());
                                                self.playing_episode_label = Some(ep_badge);
                                                self.pending_resume_seek = Some(0.0);
                                                resolve_hero_ep = Some((
                                                    prov.to_string(),
                                                    data.to_string(),
                                                    first_ep_key,
                                                ));
                                            }
                                        }
                                    }
                                    // Direct "Next: S01E02" button when another episode follows!
                                    if resume_key.is_some() && hero_idx + 1 < ep_q.len() && !loading {
                                        let (next_ep, next_key) = ep_q[hero_idx + 1].clone();
                                        let next_badge = format_episode_badge(&next_ep);
                                        if let Some(rest) = next_ep.direct_url.as_deref().and_then(|u| u.strip_prefix("cs3link:")) {
                                            if let Some((prov, data)) = rest.split_once('|') {
                                                if glass_pill_btn(ui, &format!("Next: {next_badge}"), Some(Icon::ChevronRight), pal, true) {
                                                    self.playing_episodes_queue = ep_q;
                                                    self.playing_episode_idx = hero_idx + 1;
                                                    self.playing_episode_key = Some(next_key.clone());
                                                    self.playing_episode_label = Some(next_badge);
                                                    self.pending_resume_seek = Some(self.resume_position_for(&item.id, Some(&next_key)));
                                                    resolve_hero_ep = Some((
                                                        prov.to_string(),
                                                        data.to_string(),
                                                        next_key,
                                                    ));
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            let saved = self.library_status_for(&item.id);
                            if glass_circle_icon_btn(ui, if saved.is_some() { Icon::Check } else { Icon::Plus }, 40.0, pal, saved.is_some()) {
                                status_req = Some(LibraryStatus::Favorite);
                            }
                            if let Some(tr) = &trailer_url {
                                if glass_pill_btn(ui, "Trailer", Some(Icon::Play), pal, false) {
                                    let _ = open::that(tr);
                                }
                            }
                            if let Some(ext) = &item.external_url {
                                if glass_pill_btn(ui, "Info Page", Some(Icon::External), pal, false) {
                                    let _ = open::that(ext);
                                }
                            }
                        });
                        ui.add_space(10.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let cur = self.library_status_for(&item.id);
                            for s in LibraryStatus::ALL {
                                if glass_pill_btn(ui, s.label(), None, pal, cur == Some(s)) {
                                    status_req = Some(s);
                                }
                            }
                        });
                    });
                });

                ui.add_space(16.0);
                // Synopsis glass card
                if let Some(desc) = &description {
                    if !desc.trim().is_empty() {
                        settings_card(ui, pal, "Synopsis", |ui| {
                            ui.label(RichText::new(desc).size(13.0).color(pal.text.gamma_multiply(0.9)));
                        });
                        ui.add_space(14.0);
                    }
                }

                // Streams card
                let streams_heading = if streams.is_empty() {
                    "Streams".to_string()
                } else {
                    format!("Streams ({})", streams.len())
                };
                settings_card(ui, pal, &streams_heading, |ui| {
                    if loading {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(RichText::new("Resolving playable streams…").color(pal.muted));
                        });
                    }
                    if let Some(err) = &error {
                        ui.label(RichText::new(err).color(Color32::from_rgb(0xFF, 0x9F, 0x0A)));
                    }
                    if streams.is_empty() && !loading {
                        ui.label(
                            RichText::new(if !episodes.is_empty() {
                                "Click Play Ep 1 above or pick any episode below to load streams and start playback."
                            } else {
                                "No stream links returned by this CloudStream provider."
                            })
                            .size(12.5)
                            .color(pal.muted),
                        );
                        if episodes.is_empty() {
                            ui.add_space(8.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                                if let Some((prov, data)) = &movie_data {
                                    if glass_pill_btn(ui, "Retry Load Links", Some(Icon::Refresh), pal, true) {
                                        resolve_hero_ep = Some((prov.clone(), data.clone(), String::new()));
                                    }
                                }
                                let clean_q = clean_search_title(&item.title);
                                if !clean_q.is_empty() {
                                    if glass_pill_btn(
                                        ui,
                                        "Search Other Providers",
                                        Some(Icon::Search),
                                        pal,
                                        movie_data.is_none(),
                                    ) {
                                        search_other_providers = Some(clean_q);
                                    }
                                }
                                if glass_pill_btn(ui, "Open CloudStream Extensions", Some(Icon::Extensions), pal, false) {
                                    close_detail = true;
                                    self.tab = NavTab::Settings;
                                    self.settings_page = SettingsPage::Extensions;
                                    self.ext_tab = ExtTab::Installed;
                                }
                            });
                        }
                    }
                    let available_qualities = collect_quality_tags(&streams);
                    if available_qualities.len() > 1 {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                            if glass_pill_btn(ui, &format!("All ({})", streams.len()), None, pal, self.detail_quality_filter.is_none()) {
                                self.detail_quality_filter = None;
                            }
                            for qt in &available_qualities {
                                let count = streams
                                    .iter()
                                    .filter(|s| s.quality_tag().as_deref() == Some(qt.as_str()))
                                    .count();
                                let sel = self.detail_quality_filter.as_deref() == Some(qt.as_str());
                                if glass_pill_btn(ui, &format!("{qt} ({count})"), None, pal, sel) {
                                    self.detail_quality_filter = Some(qt.clone());
                                }
                            }
                        });
                        ui.add_space(8.0);
                    }
                    let active_detail_q = self.detail_quality_filter.clone();
                    for (idx, s) in streams.iter().enumerate() {
                        let q_tag = s.quality_tag();
                        if let Some(fq) = active_detail_q.as_deref() {
                            if q_tag.as_deref() != Some(fq) {
                                continue;
                            }
                        }
                        Frame::new()
                            .fill(pal.elevated)
                            .stroke(Stroke::new(0.75, pal.border))
                            .corner_radius(CornerRadius::same(14))
                            .inner_margin(Margin::symmetric(12, 10))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 6.0;
                                            ui.label(bold_text(format!("{}. {}", idx + 1, s.source_name), 13.0, pal.text));
                                            if let Some(qt) = &q_tag {
                                                pill_badge(ui, qt, pal.accent.gamma_multiply(0.24), pal.accent);
                                            }
                                            if s.is_archive() {
                                                pill_badge(ui, s.format_badge(), APK_TEST_WARN.gamma_multiply(0.28), APK_TEST_WARN);
                                            } else {
                                                pill_badge(ui, s.format_badge(), pal.surface, pal.muted);
                                            }
                                        });
                                        ui.label(
                                            RichText::new(if s.is_archive() {
                                                format!("{} • Archive file (Download instead of streaming)", truncate_chars(&s.title, 58))
                                            } else {
                                                truncate_chars(&s.title, 78)
                                            })
                                                .size(11.5)
                                                .color(if s.is_archive() { APK_TEST_WARN } else { pal.muted }),
                                        );
                                    });
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        if s.is_external {
                                            if glass_pill_btn(ui, "Open", Some(Icon::External), pal, true) {
                                                let _ = open::that(&s.url);
                                            }
                                        } else if s.is_archive() {
                                            if glass_pill_btn(ui, "Download", Some(Icon::Downloads), pal, true) {
                                                download_req = Some((item.title.clone(), s.url.clone()));
                                            }
                                            if glass_pill_btn(ui, "External", Some(Icon::External), pal, false) {
                                                external_req = Some(s.clone());
                                            }
                                        } else {
                                            if glass_pill_btn(ui, "Play", Some(Icon::Play), pal, true) {
                                                play_req = Some(s.clone());
                                            }
                                            if glass_pill_btn(ui, "External", Some(Icon::External), pal, false) {
                                                external_req = Some(s.clone());
                                            }
                                            if !s.is_live && s.url.starts_with("http") {
                                                if glass_circle_icon_btn(ui, Icon::Downloads, 32.0, pal, false) {
                                                    download_req = Some((item.title.clone(), s.url.clone()));
                                                }
                                            }
                                        }
                                    });
                                });
                            });
                        ui.add_space(6.0);
                    }
                });

                // =================================================================
                // APK SERIES & ANIME EPISODE BROWSER:
                // Dub Selector (Sub/Dub) + Season Selector + Search + Sort + Ranges
                // + Rich Episode Cards (thumbnail, runtime, rating, date, watched!)
                // =================================================================
                let mut resolve_cs3_ep: Option<(String, String, String)> = None;
                let mut toggle_watch_key: Option<String> = None;
                if !episodes.is_empty() {
                    ui.add_space(14.0);
                    let dub_list = collect_dub_statuses(&episodes);
                    if self.detail_dub_filter.is_none() && !dub_list.is_empty() {
                        self.detail_dub_filter = Some(dub_list[0].clone());
                    }

                    // Filter by active dub status (Subbed vs Dubbed) for Anime
                    let dub_scoped: Vec<EpisodeItem> = episodes
                        .iter()
                        .filter(|e| {
                            if dub_list.len() <= 1 {
                                return true;
                            }
                            match self.detail_dub_filter.as_deref() {
                                Some(df) => e
                                    .dub_status
                                    .as_deref()
                                    .map(|x| x.eq_ignore_ascii_case(df))
                                    .unwrap_or(false),
                                None => true,
                            }
                        })
                        .cloned()
                        .collect();

                    let dub_refs: Vec<&EpisodeItem> = dub_scoped.iter().collect();
                    let season_nums = collect_season_numbers(&dub_refs);
                    let has_multi_seasons = season_nums.len() > 1;
                    if has_multi_seasons {
                        if let Some(sel) = self.detail_season_filter {
                            if !season_nums.contains(&sel) {
                                self.detail_season_filter = Some(season_nums[0]);
                            }
                        }
                    }

                    // Filter by active Season
                    let mut filtered_eps: Vec<EpisodeItem> = dub_scoped
                        .iter()
                        .filter(|e| match self.detail_season_filter {
                            Some(target_s) if has_multi_seasons => e.season == Some(target_s),
                            _ => true,
                        })
                        .cloned()
                        .collect();

                    // Filter by Episode Search box
                    let ep_q = self.detail_ep_search.trim().to_ascii_lowercase();
                    if !ep_q.is_empty() {
                        filtered_eps.retain(|e| {
                            e.title.to_ascii_lowercase().contains(&ep_q)
                                || e.episode.map(|n| n.to_string()).unwrap_or_default().contains(&ep_q)
                                || e.summary
                                    .as_deref()
                                    .map(|s| s.to_ascii_lowercase().contains(&ep_q))
                                    .unwrap_or(false)
                        });
                    }

                    // Sort Episodes
                    match self.detail_ep_sort {
                        EpisodeSortMode::NumberAsc => {
                            filtered_eps.sort_by_key(|e| (e.season.unwrap_or(1), e.episode.unwrap_or(u32::MAX)));
                        }
                        EpisodeSortMode::NumberDesc => {
                            filtered_eps.sort_by_key(|e| {
                                (
                                    std::cmp::Reverse(e.season.unwrap_or(1)),
                                    std::cmp::Reverse(e.episode.unwrap_or(0)),
                                )
                            });
                        }
                        EpisodeSortMode::RatingDesc => {
                            filtered_eps.sort_by(|a, b| {
                                let ra = a.rating.as_deref().and_then(|s| s.parse::<f32>().ok()).unwrap_or(-1.0);
                                let rb = b.rating.as_deref().and_then(|s| s.parse::<f32>().ok()).unwrap_or(-1.0);
                                rb.partial_cmp(&ra).unwrap_or(std::cmp::Ordering::Equal)
                            });
                        }
                        EpisodeSortMode::DateNewest => {
                            filtered_eps.sort_by_key(|e| std::cmp::Reverse(e.date_ms.unwrap_or(0)));
                        }
                    }

                    // Episode range chunking (50 eps/chunk) for long-running Anime/Series
                    const RANGE_SIZE: usize = 50;
                    let use_ranges = filtered_eps.len() > 30 && ep_q.is_empty();
                    let num_ranges = if use_ranges {
                        (filtered_eps.len() + RANGE_SIZE - 1) / RANGE_SIZE
                    } else {
                        1
                    };
                    if self.detail_range_idx >= num_ranges {
                        self.detail_range_idx = 0;
                    }
                    let slice_start = if use_ranges {
                        self.detail_range_idx * RANGE_SIZE
                    } else {
                        0
                    };
                    let slice_end = if use_ranges {
                        (slice_start + RANGE_SIZE).min(filtered_eps.len())
                    } else {
                        filtered_eps.len()
                    };

                    let season_title_suffix = match self.detail_season_filter {
                        Some(s) if has_multi_seasons => {
                            let label = season_display_label(s, &seasons_meta);
                            format!(" • {label}")
                        }
                        _ => String::new(),
                    };
                    let card_title = format!("Episodes ({}){}", filtered_eps.len(), season_title_suffix);

                    settings_card(ui, pal, &card_title, |ui| {
                        // Row 1: Dub Selector (Subbed / Dubbed) for Anime
                        if dub_list.len() > 1 {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                                ui.label(med_text("Audio:", 12.0, pal.muted));
                                for dub in &dub_list {
                                    let count = episodes
                                        .iter()
                                        .filter(|e| e.dub_status.as_deref().map(|x| x.eq_ignore_ascii_case(dub)).unwrap_or(false))
                                        .count();
                                    let active = self
                                        .detail_dub_filter
                                        .as_deref()
                                        .map(|d| d.eq_ignore_ascii_case(dub))
                                        .unwrap_or(false);
                                    let accent_col = if dub.eq_ignore_ascii_case("Dubbed") {
                                        APK_DUB_BLUE
                                    } else {
                                        APK_SUB_PINK
                                    };
                                    let fill = if active { accent_col } else { pal.elevated };
                                    let fg = if active { Color32::WHITE } else { pal.text };
                                    if ui
                                        .add(
                                            Button::new(med_text(format!("{dub} ({count})"), 12.0, fg))
                                                .fill(fill)
                                                .stroke(Stroke::new(0.9, accent_col.gamma_multiply(if active { 1.0 } else { 0.55 })))
                                                .corner_radius(CornerRadius::same(99))
                                                .min_size(Vec2::new(0.0, 30.0)),
                                        )
                                        .clicked()
                                    {
                                        self.detail_dub_filter = Some(dub.clone());
                                        self.detail_range_idx = 0;
                                    }
                                }
                            });
                            ui.add_space(8.0);
                        }

                        // Row 2: Season Selector strip (matching APK season_selection dropdown/pills)
                        if has_multi_seasons {
                            ScrollArea::horizontal()
                                .id_salt(("detail_seasons", &item.id))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 7.0;
                                        for s in &season_nums {
                                            let cnt = dub_refs.iter().filter(|e| e.season == Some(*s)).count();
                                            let s_label = format!("{} ({cnt})", season_display_label(*s, &seasons_meta));
                                            let active = self.detail_season_filter == Some(*s);
                                            if glass_pill_btn(ui, &s_label, None, pal, active) {
                                                self.detail_season_filter = Some(*s);
                                                self.detail_range_idx = 0;
                                            }
                                        }
                                        if glass_pill_btn(
                                            ui,
                                            &format!("All ({})", dub_refs.len()),
                                            None,
                                            pal,
                                            self.detail_season_filter.is_none(),
                                        ) {
                                            self.detail_season_filter = None;
                                            self.detail_range_idx = 0;
                                        }
                                    });
                                });
                            ui.add_space(8.0);
                        }

                        // Row 3: Search Episodes + Sort Toggle
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                            Frame::new()
                                .fill(pal.elevated)
                                .stroke(Stroke::new(0.8, pal.border))
                                .corner_radius(CornerRadius::same(99))
                                .inner_margin(Margin::symmetric(12, 5))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        icon_widget(ui, Icon::Search, 13.5, pal.muted, false);
                                        ui.add(
                                            TextEdit::singleline(&mut self.detail_ep_search)
                                                .frame(Frame::NONE)
                                                .hint_text("Filter episodes…")
                                                .desired_width(175.0),
                                        );
                                        if !self.detail_ep_search.is_empty()
                                            && glass_circle_icon_btn(ui, Icon::Close, 20.0, pal, false)
                                        {
                                            self.detail_ep_search.clear();
                                        }
                                    });
                                });
                            if glass_pill_btn(ui, self.detail_ep_sort.label(), Some(Icon::Sliders), pal, false) {
                                self.detail_ep_sort = self.detail_ep_sort.next();
                                self.detail_range_idx = 0;
                            }
                        });

                        // Row 4: Episode Range Chunks (1-50, 51-100, ...) for long Anime/Series
                        if use_ranges && num_ranges > 1 {
                            ui.add_space(8.0);
                            ScrollArea::horizontal()
                                .id_salt(("detail_ep_ranges", &item.id))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        for r_idx in 0..num_ranges {
                                            let a = r_idx * RANGE_SIZE + 1;
                                            let b = ((r_idx + 1) * RANGE_SIZE).min(filtered_eps.len());
                                            let active = self.detail_range_idx == r_idx;
                                            if glass_pill_btn(ui, &format!("{a}–{b}"), None, pal, active) {
                                                self.detail_range_idx = r_idx;
                                            }
                                        }
                                    });
                                });
                        }

                        ui.add_space(10.0);
                        if filtered_eps.is_empty() {
                            empty_card(ui, pal, "No episodes match your current filter.");
                        }

                        for ep in filtered_eps.iter().skip(slice_start).take(slice_end.saturating_sub(slice_start)) {
                            let ep_key = episode_watch_key(&item.id, ep);
                            let watched = self.state.watched_episodes.iter().any(|w| w == &ep_key);
                            let ep_code = match (ep.season, ep.episode) {
                                (Some(s), Some(e)) => format!("S{s:02}E{e:02}"),
                                (_, Some(e)) => format!("EP {e}"),
                                _ => "EP".to_string(),
                            };
                            let ep_link = ep
                                .direct_url
                                .as_deref()
                                .and_then(|u| u.strip_prefix("cs3link:"))
                                .and_then(|rest| rest.split_once('|'))
                                .map(|(prov, data)| (prov.to_string(), data.to_string(), ep_key.clone()));

                            let mut row_clicked_watch = false;
                            let card_resp = Frame::new()
                                .fill(if watched { pal.surface.gamma_multiply(0.86) } else { pal.surface })
                                .stroke(Stroke::new(0.85, if watched { APK_TEST_PASS.gamma_multiply(0.45) } else { pal.card_outer_rim }))
                                .corner_radius(CornerRadius::same(16))
                                .inner_margin(Margin::symmetric(10, 8))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        // Episode thumbnail (112x64 rounded 12px) or sleek circular play orb
                                        let ep_prog = self.state.playback_progress.get(&ep_key);
                                        if let Some(ep_img) = ep.poster_url.as_deref().filter(|_| !self.state.settings.prefer_low_ram_cards) {
                                            let (tr, _) = ui.allocate_exact_size(Vec2::new(112.0, 64.0), Sense::hover());
                                            let t_r = CornerRadius::same(11);
                                            ui.painter().rect_filled(tr, t_r, pal.elevated);
                                            if let Some((tex, fade)) = self.images.get_or_fetch_with_alpha(ep_img, &self.pool) {
                                                let uv = cover_uv(tex, tr);
                                                let a = (255.0 * fade).round() as u8;
                                                egui::Image::new(tex)
                                                    .uv(uv)
                                                    .corner_radius(t_r)
                                                    .tint(Color32::from_rgba_unmultiplied(255, 255, 255, a))
                                                    .paint_at(ui, tr);
                                                if fade < 0.999 {
                                                    ui.ctx().request_repaint();
                                                }
                                            }
                                            if let Some(frac) = ep_prog.and_then(|p| p.fraction()).filter(|&f| f > 0.02) {
                                                let bar_bg = Rect::from_min_max(Pos2::new(tr.min.x + 6.0, tr.max.y - 7.0), Pos2::new(tr.max.x - 6.0, tr.max.y - 3.0));
                                                ui.painter().rect_filled(bar_bg, CornerRadius::same(99), Color32::from_rgba_unmultiplied(0, 0, 0, 170));
                                                ui.painter().rect_filled(Rect::from_min_size(bar_bg.min, Vec2::new(bar_bg.width() * frac, bar_bg.height())), CornerRadius::same(99), pal.accent);
                                            }
                                            ui.painter().circle_filled(tr.center(), 15.0, Color32::from_rgba_unmultiplied(0, 0, 0, 148));
                                            draw_icon(ui.painter(), tr.center() + Vec2::new(1.5, 0.0), 12.0, Icon::Play, Color32::WHITE, true);
                                        } else {
                                            let (orb_r, _) = ui.allocate_exact_size(Vec2::splat(38.0), Sense::hover());
                                            let orb_col = if watched { APK_TEST_PASS } else { pal.accent };
                                            ui.painter().circle_filled(orb_r.center(), 19.0, orb_col.gamma_multiply(0.18));
                                            ui.painter().circle_stroke(orb_r.center(), 19.0, Stroke::new(1.0, orb_col.gamma_multiply(0.65)));
                                            draw_icon(
                                                ui.painter(),
                                                orb_r.center() + if watched { Vec2::ZERO } else { Vec2::new(1.5, 0.0) },
                                                14.0,
                                                if watched { Icon::Check } else { Icon::Play },
                                                if watched { APK_TEST_PASS } else { pal.text },
                                                true,
                                            );
                                        }
                                        ui.add_space(10.0);

                                        ui.vertical(|ui| {
                                            ui.horizontal_wrapped(|ui| {
                                                ui.spacing_mut().item_spacing.x = 6.0;
                                                pill_badge(ui, &ep_code, pal.accent.gamma_multiply(0.20), pal.accent);
                                                if let Some(dub) = &ep.dub_status {
                                                    let col = if dub.eq_ignore_ascii_case("Dubbed") { APK_DUB_BLUE } else { APK_SUB_PINK };
                                                    pill_badge(ui, &dub.to_ascii_uppercase()[..dub.len().min(3)], col.gamma_multiply(0.22), col);
                                                }
                                                if watched {
                                                    pill_badge(ui, "WATCHED", APK_TEST_PASS.gamma_multiply(0.20), APK_TEST_PASS);
                                                } else if let Some(rem) = ep_prog.filter(|p| p.is_resumable()).and_then(|p| p.remaining_label()) {
                                                    pill_badge(ui, &rem, pal.accent.gamma_multiply(0.24), pal.accent);
                                                }
                                                ui.label(bold_text(truncate_chars(&ep.title, 62), 13.0, pal.text));
                                            });
                                            let mut meta: Vec<String> = Vec::new();
                                            if let Some(m) = ep.runtime_mins {
                                                meta.push(format!("{m}m"));
                                            }
                                            if let Some(d_str) = &ep.air_date {
                                                meta.push(d_str.clone());
                                            }
                                            if let Some(sc) = &ep.rating {
                                                meta.push(format!("★ {sc}"));
                                            }
                                            if !meta.is_empty() {
                                                ui.label(RichText::new(meta.join("  •  ")).size(11.0).color(pal.muted));
                                            }
                                            if let Some(sum) = &ep.summary {
                                                ui.label(RichText::new(truncate_chars(sum, 118)).size(11.0).color(pal.muted.gamma_multiply(0.9)));
                                            }
                                        });

                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            ui.spacing_mut().item_spacing.x = 6.0;
                                            if let Some((prov, data, key)) = &ep_link {
                                                if glass_pill_btn(ui, "Play", Some(Icon::Play), pal, true) {
                                                    resolve_cs3_ep = Some((prov.clone(), data.clone(), key.clone()));
                                                }
                                            }
                                            if glass_circle_icon_btn_resp(ui, Icon::Check, 28.0, pal, watched)
                                                .on_hover_text(if watched { "Mark unwatched" } else { "Mark watched" })
                                                .clicked()
                                            {
                                                row_clicked_watch = true;
                                            }
                                        });
                                    });
                                })
                                .response
                                .interact(Sense::click());
                            ui.painter().rect_stroke(
                                card_resp.rect.shrink(1.2),
                                CornerRadius::same(15),
                                Stroke::new(0.85, pal.card_inner_rim),
                                StrokeKind::Inside,
                            );
                            if card_resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                ui.painter().rect_stroke(
                                    card_resp.rect,
                                    CornerRadius::same(16),
                                    Stroke::new(1.15, pal.glass_outer_rim.gamma_multiply(0.75)),
                                    StrokeKind::Inside,
                                );
                            }
                            if row_clicked_watch {
                                toggle_watch_key = Some(ep_key);
                            } else if card_resp.clicked() && resolve_cs3_ep.is_none() {
                                resolve_cs3_ep = ep_link;
                            }
                            ui.add_space(7.0);
                        }
                    });
                }

                // Cast / Actors row
                if !actors.is_empty() {
                    ui.add_space(14.0);
                    settings_card(ui, pal, &format!("Cast ({})", actors.len()), |ui| {
                        ScrollArea::horizontal()
                            .id_salt(("detail_actors", &item.id))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 10.0;
                                    for ac in &actors {
                                        Frame::new()
                                            .fill(pal.elevated)
                                            .stroke(Stroke::new(0.7, pal.border))
                                            .corner_radius(CornerRadius::same(14))
                                            .inner_margin(Margin::symmetric(10, 7))
                                            .show(ui, |ui| {
                                                ui.horizontal(|ui| {
                                                    let (av, _) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
                                                    ui.painter().circle_filled(av.center(), 15.0, pal.surface);
                                                    if let Some(u) = ac.image_url.as_deref().filter(|_| !self.state.settings.prefer_low_ram_cards) {
                                                        if let Some((tex, _)) = self.images.get_or_fetch_with_alpha(u, &self.pool) {
                                                            egui::Image::new(tex)
                                                                .uv(cover_uv(tex, av))
                                                                .corner_radius(CornerRadius::same(99))
                                                                .paint_at(ui, av);
                                                        } else {
                                                            draw_icon(ui.painter(), av.center(), 15.0, Icon::User, pal.muted, false);
                                                        }
                                                    } else {
                                                        draw_icon(ui.painter(), av.center(), 15.0, Icon::User, pal.muted, false);
                                                    }
                                                    ui.vertical(|ui| {
                                                        ui.label(bold_text(&ac.name, 12.0, pal.text));
                                                        if let Some(role) = &ac.role {
                                                            ui.label(RichText::new(truncate_chars(role, 26)).size(10.5).color(pal.muted));
                                                        }
                                                    });
                                                });
                                            });
                                    }
                                });
                            });
                    });
                }

                // More Like This / Recommendations carousel
                let mut open_rec: Option<MediaItem> = None;
                if !recommendations.is_empty() {
                    ui.add_space(14.0);
                    settings_card(ui, pal, "More Like This", |ui| {
                        ScrollArea::horizontal()
                            .id_salt(("detail_recs", &item.id))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 12.0;
                                    for rec in &recommendations {
                                        if self.render_poster_card(ui, rec, 144.0, 212.0) {
                                            open_rec = Some(rec.clone());
                                        }
                                    }
                                });
                            });
                    });
                }

                if let Some(wk) = toggle_watch_key {
                    if let Some(pos) = self.state.watched_episodes.iter().position(|w| w == &wk) {
                        self.state.watched_episodes.remove(pos);
                    } else {
                        self.state.watched_episodes.push(wk.clone());
                        self.state.last_watched_ep.insert(item.id.clone(), wk);
                    }
                    self.dirty_save = true;
                }
                if let Some((prov, data, ep_key)) = resolve_cs3_ep.or(resolve_hero_ep) {
                    if !ep_key.is_empty() {
                        let ep_q = self.build_dub_scoped_ep_queue(&item.id, &episodes);
                        if let Some(pos) = ep_q.iter().position(|(_, k)| k == &ep_key) {
                            let label = format_episode_badge(&ep_q[pos].0);
                            self.playing_episodes_queue = ep_q;
                            self.playing_episode_idx = pos;
                            self.playing_episode_key = Some(ep_key.clone());
                            self.playing_episode_label = Some(label);
                        } else {
                            self.playing_episode_key = Some(ep_key.clone());
                        }
                        if self.pending_resume_seek.is_none() {
                            self.pending_resume_seek = Some(self.resume_position_for(&item.id, Some(&ep_key)));
                        }
                        self.state.last_watched_ep.insert(item.id.clone(), ep_key);
                        self.dirty_save = true;
                    }
                    self.playing_item = Some(item.clone());
                    if let Some(d) = &mut self.detail {
                        d.loading = true;
                        d.error = None;
                    }
                    self.auto_play_item = Some(item.clone());
                    let cs3 = self.cs3.clone();
                    let item_id = item.id.clone();
                    self.notify(format!("Resolving playable links from {prov}…"));
                    self.pool.spawn(move |sender| {
                        match cs3.load_links_with_subs(&prov, &data) {
                            Ok((streams, subtitles)) => {
                                sender.send(AppEvent::StreamsLoaded {
                                    item_id,
                                    streams: Ok(streams),
                                    subtitles,
                                });
                            }
                            Err(e) => {
                                sender.send(AppEvent::StreamsLoaded {
                                    item_id,
                                    streams: Err(e),
                                    subtitles: Vec::new(),
                                });
                            }
                        }
                    });
                }
                if let Some(rec) = open_rec {
                    self.open_detail(rec);
                }
            });

        if let Some(q) = search_other_providers {
            self.detail = None;
            self.tab = NavTab::Search;
            self.search_source = "all".to_string();
            self.search_query = q;
            self.run_search();
        } else if close_detail {
            self.detail = None;
        }
        if let Some(s) = status_req {
            self.set_library_status(item.clone(), s);
        }
        if let Some(link) = play_req {
            self.start_playback(ctx, link, Some(&item));
        }
        if let Some(link) = external_req {
            self.start_external(&link);
        }
        if let Some((t, u)) = download_req {
            self.start_download(t, u);
        }
        if query_addons {
            let addons = self.state.addons.clone();
            let raw_id = item.id.strip_prefix("imdb:").unwrap_or(&item.id).to_string();
            let mtype = match item.kind {
                MediaKind::Series => "series",
                _ => "movie",
            };
            let item_id = item.id.clone();
            self.pool.spawn(move |sender| {
                let streams = fetch_addon_streams(&addons, mtype, &raw_id);
                sender.send(AppEvent::StreamsLoaded {
                    item_id,
                    streams: Ok(streams),
                    subtitles: Vec::new(),
                });
            });
        }
    }

    // =====================================================================
    // BUILT-IN VIDEO PLAYER (APK player_custom_layout.xml + GL YUV420P shader)
    // =====================================================================
    fn render_builtin_player(&mut self, ui: &mut egui::Ui, ctx: &Context) {
        let Some(p) = self.builtin_player.as_mut() else {
            return;
        };
        p.poll(ctx);
        let pal = self.palette;

        let rect = ctx.content_rect();
        ui.painter().rect_filled(rect, CornerRadius::ZERO, Color32::BLACK);

        // Hardware-accelerated YUV420P -> RGB shader quad (ZERO CPU pixel copy!)
        let video_size = p.video_size;
        if video_size.0 > 0 && video_size.1 > 0 {
            let cb = YuvGlRenderer::make_paint_callback(
                Arc::clone(&self.yuv_renderer),
                rect,
                video_size,
                self.player_aspect,
            );
            ui.painter().add(cb);
        }

        // Interaction wakes auto-hiding controls (ignore tiny touchpad micro-jitter < 4px).
        let (pointer_moved, any_key) = ctx.input(|i| {
            (
                i.pointer.delta().length_sq() > 16.0,
                !i.keys_down.is_empty(),
            )
        });
        if pointer_moved || any_key {
            self.player_last_activity = Instant::now();
        }

        // Record any playback failure and optionally auto-switch to the next untried server.
        let mut auto_switch_to: Option<(usize, String)> = None;
        let total_servers = self.player_queue.len();
        if let Some(err) = &p.error {
            let badge = short_error_badge(err).to_string();
            self.player_failed_servers
                .entry(p.link.url.clone())
                .or_insert_with(|| badge.clone());
            if !p.has_played_frame()
                && self.state.settings.auto_switch_servers
                && total_servers > 1
            {
                self.player_auto_tried.insert(p.link.url.clone());
                for offset in 1..total_servers {
                    let cand = (self.player_queue_idx + offset) % total_servers;
                    let candidate = &self.player_queue[cand];
                    if candidate.is_directly_streamable()
                        && !self.player_auto_tried.contains(&candidate.url)
                    {
                        auto_switch_to = Some((cand, badge));
                        break;
                    }
                }
            }
        }
        let has_played_frame = p.has_played_frame();
        let all_servers_failed = p.error.is_some()
            && total_servers > 1
            && self.player_failed_servers.len() >= total_servers;
        let had_error = p.error.is_some();
        let error_msg = p.error.clone();
        let is_buffering = p.buffering;
        let elapsed_s = p.started_at.elapsed().as_secs();
        let title = p.link.title.clone();
        let is_live = p.link.is_live;
        let fps = p.fps;
        let cache_hits = p.cache_hits;
        let cache_saved = p.cache_bytes_saved;
        let cache_disk = p.cache_disk_bytes;
        let pos = p.position_secs;
        let duration_opt = p.duration_secs;
        let native_res = p.native_res.clone();
        let paused = p.paused;
        let ended = p.ended;
        let cached_ranges = p.cached_ranges.clone();
        let audio_tracks = p.audio_tracks.clone();
        let embedded_subs = p.embedded_subs.clone();
        let active_audio_idx = p.audio_track_idx;
        let link_clone = p.link.clone();
        let cur_quality = p.quality;
        let cur_speed = p.speed;
        let cur_q_tag = p.link.quality_tag();

        // Periodically persist playback progress and remember active resume timestamp across server switches!
        if !paused && !is_live && has_played_frame && !had_error && pos >= 3.0 {
            self.active_resume_secs = pos;
            self.record_playback_progress(false);
        }

        let ep_total = self.playing_episodes_queue.len();
        let ep_idx = self.playing_episode_idx;
        let has_prev_ep = ep_total > 1 && ep_idx > 0;
        let has_next_ep = ep_total > 1 && ep_idx + 1 < ep_total;
        let next_ep_label = if has_next_ep {
            self.playing_episodes_queue.get(ep_idx + 1).map(|(e, _)| format_episode_badge(e))
        } else {
            None
        };
        let cur_ep_label = self.playing_episode_label.clone();

        // Trigger auto-next countdown at clean EOF when another episode follows.
        if ended && has_next_ep && self.auto_next_countdown_at.is_none() && self.player_loading_next.is_none() {
            if let Some(ek) = self.playing_episode_key.clone() {
                if !self.state.watched_episodes.iter().any(|w| w == &ek) {
                    self.state.watched_episodes.push(ek);
                    self.dirty_save = true;
                }
            }
            self.auto_next_countdown_at = Some(Instant::now());
        }
        let mut auto_advance_ep: Option<usize> = None;
        if let Some(t0) = self.auto_next_countdown_at {
            if has_next_ep && t0.elapsed() >= Duration::from_secs(5) {
                auto_advance_ep = Some(ep_idx + 1);
            } else {
                ctx.request_repaint_after(Duration::from_millis(250));
            }
        }

        let modal_open = self.show_player_sources
            || self.show_player_quality_menu
            || self.show_player_speed_menu
            || self.show_player_episodes
            || self.show_player_subtitles
            || self.show_player_audio;
        let mut close_player = false;
        let mut search_other_providers_from_player = false;
        let mut restart_seek: Option<f64> = None;
        let mut restart_quality: Option<VideoQuality> = None;
        let mut restart_speed: Option<f32> = None;
        let mut switch_audio_track: Option<usize> = None;
        let mut load_ext_sub: Option<usize> = None;
        let mut load_emb_sub: Option<(usize, String)> = None;
        let mut clear_sub = false;
        let mut toggle_pause = false;
        let mut open_external = false;
        let mut switch_prev_server = false;
        let mut switch_next_server = false;
        let mut switch_episode: Option<usize> = None;
        let mut retry_all_servers = false;
        let mut switch_to_server: Option<usize> = None;
        let mut external_server: Option<StreamLink> = None;
        let mut launch_engine_req: Option<PlayerPreference> = None;

        // Keyboard shortcuts when unlocked and no modal open
        if !self.player_locked && !modal_open {
            if ctx.input(|i| i.key_pressed(egui::Key::Space)) {
                toggle_pause = true;
            }
            if !is_live && ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
                restart_seek = Some((pos - 10.0).max(0.0));
            }
            if !is_live && ctx.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
                let target = pos + 10.0;
                restart_seek = Some(duration_opt.map(|d| target.min(d)).unwrap_or(target));
            }
            if has_next_ep && ctx.input(|i| i.key_pressed(egui::Key::N)) {
                switch_episode = Some(ep_idx + 1);
            }
            if has_prev_ep && ctx.input(|i| i.key_pressed(egui::Key::P)) {
                switch_episode = Some(ep_idx - 1);
            }
            if ep_total > 1 && ctx.input(|i| i.key_pressed(egui::Key::E)) {
                self.show_player_episodes = true;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::A)) {
                self.show_player_audio = true;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::C)) {
                self.show_player_subtitles = true;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::M)) {
                self.player_muted = !self.player_muted;
                if let Some(pl) = &mut self.builtin_player {
                    pl.update_volume(self.player_volume, self.player_muted);
                }
            }
            if ctx.input(|i| i.key_pressed(egui::Key::F)) {
                let next = !self.player_fullscreen;
                self.set_fullscreen(ctx, next);
            }
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.show_player_subtitles {
                self.show_player_subtitles = false;
            } else if self.show_player_audio {
                self.show_player_audio = false;
            } else if self.show_player_episodes {
                self.show_player_episodes = false;
            } else if self.show_player_speed_menu {
                self.show_player_speed_menu = false;
            } else if self.show_player_quality_menu {
                self.show_player_quality_menu = false;
            } else if self.show_player_sources {
                self.show_player_sources = false;
            } else if self.player_fullscreen {
                self.set_fullscreen(ctx, false);
            }
        }

        // Click video background to toggle controls / double-click for fullscreen
        let bg_resp = ui.interact(rect, Id::unique("player_bg_interact"), Sense::click());
        let mut toggle_controls_hide = false;
        if bg_resp.double_clicked() && !self.player_locked {
            let next = !self.player_fullscreen;
            self.set_fullscreen(ctx, next);
        } else if bg_resp.clicked() && !self.player_locked && !modal_open {
            if self.player_last_activity.elapsed() < Duration::from_secs_f32(3.5) && !paused && !is_buffering && !had_error {
                toggle_controls_hide = true;
            } else {
                self.player_last_activity = Instant::now();
            }
        }
        if toggle_controls_hide {
            self.player_last_activity = Instant::now() - Duration::from_secs(10);
        }

        let controls_visible = !self.player_locked
            && (paused
                || is_buffering
                || had_error
                || modal_open
                || self.seek_drag_secs.is_some()
                || self.player_last_activity.elapsed() < Duration::from_secs_f32(3.5));

        // Hide mouse cursor cleanly during uninterrupted fullscreen playback (like mpv / VLC).
        if self.player_fullscreen && !controls_visible && !modal_open && !self.player_locked {
            ctx.set_cursor_icon(egui::CursorIcon::None);
        }

        if !controls_visible && !self.player_locked && !is_buffering && !paused && !had_error {
            ctx.request_repaint_after(Duration::from_millis(500));
        } else if controls_visible && !paused && !is_buffering && !had_error && !modal_open {
            ctx.request_repaint_after(Duration::from_millis(400));
        }

        let has_servers = total_servers > 0;
        let has_next_server = total_servers > 1;
        let cur_idx_display = (self.player_queue_idx + 1).min(total_servers.max(1));
        let sources_btn_label = if total_servers > 1 {
            format!("Sources ({cur_idx_display}/{total_servers})")
        } else {
            "Sources".to_string()
        };
        let next_label = format!(
            "Next ({}/{})",
            ((self.player_queue_idx + 1) % total_servers.max(1)) + 1,
            total_servers.max(1)
        );

        // Live Subtitle Overlay (rendered cleanly above controls bar when visible, lower when hidden)
        if let Some(sub_txt) = active_cue_text(&self.active_sub_cues, pos + self.sub_offset_secs) {
            let bottom_margin = if controls_visible { 126.0 } else { 38.0 };
            let sub_anchor_y = (rect.max.y - bottom_margin).max(rect.min.y + 80.0);
            let sub_max_w = (rect.width() * 0.80).clamp(260.0, 960.0);
            let font_id = FontId::new(self.sub_font_size, FontFamily::Name("bold".into()));
            let galley = ui.painter().layout(sub_txt, font_id, Color32::WHITE, sub_max_w);
            let pad = Vec2::new(16.0, 7.0);
            let pill_size = galley.size() + pad * 2.0;
            let pill_rect = Rect::from_center_size(
                Pos2::new(rect.center().x, sub_anchor_y - pill_size.y * 0.5),
                pill_size,
            );
            ui.painter().rect_filled(
                pill_rect,
                CornerRadius::same(10),
                Color32::from_rgba_unmultiplied(0, 0, 0, 178),
            );
            ui.painter().galley(pill_rect.min + pad, galley, Color32::WHITE);
        }

        // Locked mode shows only one floating Unlock orb (matching APK player_lock)
        if self.player_locked {
            let lock_rect = Rect::from_min_size(rect.min + Vec2::new(20.0, 20.0), Vec2::new(112.0, 38.0));
            let mut lock_ui = ui.new_child(egui::UiBuilder::new().max_rect(lock_rect));
            if glass_pill_btn(&mut lock_ui, "Unlock", Some(Icon::Check), pal, true) {
                self.player_locked = false;
                self.player_last_activity = Instant::now();
            }
        }

        if controls_visible {
            // Subtle APK gradient scrims top + bottom (NOT ugly full-width wireframe bars!)
            draw_vertical_gradient(
                ui.painter(),
                Rect::from_min_size(rect.min, Vec2::new(rect.width(), 110.0)),
                Color32::from_rgba_unmultiplied(0, 0, 0, 195),
                Color32::TRANSPARENT,
            );
            draw_vertical_gradient(
                ui.painter(),
                Rect::from_min_max(Pos2::new(rect.min.x, rect.max.y - 140.0), rect.max),
                Color32::TRANSPARENT,
                Color32::from_rgba_unmultiplied(0, 0, 0, 215),
            );

            // APK Top Header (player_top_holder): Back left | centered rez + title | External right
            let top_rect = Rect::from_min_size(rect.min + Vec2::new(20.0, 14.0), Vec2::new(rect.width() - 40.0, 56.0));
            let mut top_ui = ui.new_child(egui::UiBuilder::new().max_rect(top_rect));
            top_ui.horizontal(|ui| {
                if glass_circle_icon_btn(ui, Icon::Back, 38.0, pal, false) {
                    close_player = true;
                }
                let mid_w = (ui.available_width() - 120.0).max(160.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(mid_w, 52.0),
                    Layout::top_down(Align::Center),
                    |ui| {
                        let mut meta_parts: Vec<String> = Vec::new();
                        if let Some(nr) = &native_res {
                            meta_parts.push(nr.clone());
                        } else if video_size.0 > 0 {
                            meta_parts.push(format!("{}×{}", video_size.0, video_size.1));
                        }
                        if fps > 0.5 {
                            meta_parts.push(format!("{fps:.0} FPS"));
                        }
                        if let Some(rss) = self.rss_bytes {
                            meta_parts.push(format!("RAM {}", format_bytes(rss)));
                        }
                        if self.state.settings.video_cache_enabled {
                            if cache_hits > 0 && cache_saved > 0 {
                                meta_parts.push(format!("Cache {} • HIT {}", format_bytes(cache_disk), format_bytes(cache_saved)));
                            } else if cache_disk > 0 {
                                meta_parts.push(format!("Cache {}", format_bytes(cache_disk)));
                            }
                        }
                        if !meta_parts.is_empty() {
                            ui.label(
                                RichText::new(meta_parts.join(" • "))
                                    .size(11.0)
                                    .color(Color32::WHITE.gamma_multiply(0.76)),
                            );
                        }
                        ui.vertical_centered(|ui| {
                            ui.horizontal(|ui| {
                                if let Some(lbl) = &cur_ep_label {
                                    pill_badge(ui, lbl, pal.accent.gamma_multiply(0.35), Color32::WHITE);
                                }
                                ui.label(bold_text(truncate_chars(&title, 54), 14.5, Color32::WHITE));
                                if is_live {
                                    pill_badge(ui, "LIVE", APK_ONGOING_RED, Color32::WHITE);
                                }
                            });
                        });
                    },
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if glass_pill_btn(ui, "External", Some(Icon::External), pal, false) {
                        open_external = true;
                    }
                });
            });

            // APK Bottom Bar (bottom_player_bar): Row 1 Seekbar | Row 2 Action Pill Strip
            let bot_rect = Rect::from_min_max(
                Pos2::new(rect.min.x + 24.0, rect.max.y - 108.0),
                Pos2::new(rect.max.x - 24.0, rect.max.y - 16.0),
            );
            let mut bot_ui = ui.new_child(egui::UiBuilder::new().max_rect(bot_rect));
            bot_ui.vertical(|ui| {
                // Row 1: exo_position | exo_progress seek bar | exo_duration
                ui.horizontal(|ui| {
                    let display_pos = self.seek_drag_secs.unwrap_or(pos);
                    ui.label(med_text(format_player_time(display_pos), 12.5, Color32::WHITE));
                    ui.add_space(6.0);
                    let bar_w = (ui.available_width() - 78.0).max(120.0);
                    let (bar_r, bar_resp) = ui.allocate_exact_size(Vec2::new(bar_w, 24.0), Sense::click_and_drag());
                    let track_r = Rect::from_center_size(bar_r.center(), Vec2::new(bar_w, 5.0));
                    ui.painter().rect_filled(track_r, CornerRadius::same(99), Color32::from_rgba_unmultiplied(255, 255, 255, 58));
                    // Render disk-cached chunk spans so forward buffering & stored video are clearly visible!
                    for (c_start, c_end) in &cached_ranges {
                        let x0 = track_r.min.x + bar_w * c_start.clamp(0.0, 1.0);
                        let x1 = track_r.min.x + bar_w * c_end.clamp(0.0, 1.0);
                        if x1 > x0 {
                            ui.painter().rect_filled(
                                Rect::from_min_max(Pos2::new(x0, track_r.min.y), Pos2::new(x1, track_r.max.y)),
                                CornerRadius::same(99),
                                Color32::from_rgba_unmultiplied(150, 220, 255, 118),
                            );
                        }
                    }
                    if let Some(dur) = duration_opt.filter(|_| !is_live) {
                        let frac = (display_pos / dur.max(1.0)).clamp(0.0, 1.0) as f32;
                        let played_w = bar_w * frac;
                        ui.painter().rect_filled(
                            Rect::from_min_size(track_r.min, Vec2::new(played_w, 5.0)),
                            CornerRadius::same(99),
                            pal.accent,
                        );
                        let thumb_x = track_r.min.x + played_w;
                        let thumb_r = if bar_resp.dragged() || bar_resp.hovered() { 8.0 } else { 6.0 };
                        ui.painter().circle_filled(Pos2::new(thumb_x, track_r.center().y), thumb_r, Color32::WHITE);
                        if bar_resp.hovered() || bar_resp.dragged() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if bar_resp.dragged() || bar_resp.clicked() {
                            if let Some(ptr) = bar_resp.interact_pointer_pos() {
                                let pfrac = ((ptr.x - track_r.min.x) / bar_w).clamp(0.0, 1.0) as f64;
                                self.seek_drag_secs = Some(pfrac * dur);
                            }
                        }
                        if bar_resp.drag_stopped() || bar_resp.clicked() {
                            if let Some(target) = self.seek_drag_secs.take() {
                                restart_seek = Some(target);
                            }
                        }
                    } else if is_live {
                        ui.painter().rect_filled(track_r, CornerRadius::same(99), APK_ONGOING_RED);
                    }
                    ui.add_space(6.0);
                    if is_live {
                        pill_badge(ui, "LIVE", APK_ONGOING_RED, Color32::WHITE);
                    } else if let Some(dur) = duration_opt {
                        ui.label(med_text(format_player_time(dur), 12.5, Color32::WHITE.gamma_multiply(0.85)));
                    } else {
                        ui.label(med_text("--:--", 12.5, Color32::WHITE.gamma_multiply(0.55)));
                    }
                });

                ui.add_space(8.0);

                // Row 2: APK player_controls_scroll action strip
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if glass_pill_btn(ui, "Lock", None, pal, false) {
                        self.player_locked = true;
                        self.show_player_quality_menu = false;
                        self.show_player_speed_menu = false;
                        self.show_player_sources = false;
                        self.show_player_episodes = false;
                        self.show_player_subtitles = false;
                        self.show_player_audio = false;
                    }
                    if glass_pill_btn(ui, &format!("Resize: {}", self.player_aspect.label()), None, pal, self.player_aspect != AspectMode::Fit) {
                        self.player_aspect = self.player_aspect.next();
                    }
                    if glass_pill_btn(ui, &format!("{cur_speed:.2}×").replace(".00×", "×").replace("0×", "×"), None, pal, self.show_player_speed_menu || (cur_speed - 1.0).abs() > 0.01) {
                        self.show_player_speed_menu = !self.show_player_speed_menu;
                        self.show_player_quality_menu = false;
                        self.show_player_sources = false;
                    }
                    if has_next_server && glass_pill_btn(ui, "‹", None, pal, false) {
                        switch_prev_server = true;
                    }
                    if has_servers && glass_pill_btn(ui, &sources_btn_label, Some(Icon::Sliders), pal, self.show_player_sources) {
                        self.show_player_sources = !self.show_player_sources;
                        self.show_player_quality_menu = false;
                        self.show_player_speed_menu = false;
                    }
                    if has_next_server && glass_pill_btn(ui, "›", None, pal, false) {
                        switch_next_server = true;
                    }
                    if has_prev_ep && glass_pill_btn(ui, "Prev Ep", Some(Icon::Back), pal, false) {
                        switch_episode = Some(ep_idx - 1);
                    }
                    if ep_total > 1 && glass_pill_btn(ui, &format!("Episodes ({ep_total})"), None, pal, self.show_player_episodes) {
                        self.show_player_episodes = !self.show_player_episodes;
                        self.show_player_sources = false;
                        self.show_player_quality_menu = false;
                        self.show_player_speed_menu = false;
                    }
                    if has_next_ep && glass_pill_btn(
                        ui,
                        &format!("Next {}", next_ep_label.as_deref().unwrap_or("Ep")),
                        Some(Icon::ChevronRight),
                        pal,
                        true,
                    ) {
                        switch_episode = Some(ep_idx + 1);
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let fs_tip = if self.player_fullscreen {
                            "Exit Fullscreen (F / F11 / Esc)"
                        } else {
                            "Fullscreen (F / F11)"
                        };
                        if glass_circle_icon_btn_resp(ui, Icon::Fullscreen, 32.0, pal, self.player_fullscreen)
                            .on_hover_text(fs_tip)
                            .clicked()
                        {
                            let next = !self.player_fullscreen;
                            self.set_fullscreen(ctx, next);
                        }
                        // Quality pill with crisp vector chevron (replaces missing tofu glyph `▾`!)
                        let q_btn_label = if cur_quality == VideoQuality::Auto {
                            if let Some(qt) = cur_q_tag.as_deref() {
                                format!("Auto • {qt}")
                            } else {
                                "Auto".to_string()
                            }
                        } else {
                            cur_quality.short_label().to_string()
                        };
                        if glass_dropdown_pill_btn(ui, &q_btn_label, pal, self.show_player_quality_menu) {
                            self.show_player_quality_menu = !self.show_player_quality_menu;
                            self.show_player_speed_menu = false;
                            self.show_player_sources = false;
                            self.show_player_episodes = false;
                            self.show_player_subtitles = false;
                            self.show_player_audio = false;
                        }
                        let total_subs = embedded_subs.len() + self.player_subtitles.len();
                        let cc_label = if total_subs > 0 {
                            format!("CC ({total_subs})")
                        } else {
                            "CC".to_string()
                        };
                        let cc_active = self.show_player_subtitles || self.active_sub_key.is_some();
                        if glass_pill_btn(ui, &cc_label, None, pal, cc_active) {
                            self.show_player_subtitles = !self.show_player_subtitles;
                            self.show_player_audio = false;
                            self.show_player_sources = false;
                            self.show_player_quality_menu = false;
                            self.show_player_speed_menu = false;
                            self.show_player_episodes = false;
                        }
                        let audio_label = if audio_tracks.len() > 1 {
                            format!("Audio ({})", audio_tracks.len())
                        } else {
                            "Audio".to_string()
                        };
                        if glass_pill_btn(ui, &audio_label, None, pal, self.show_player_audio) {
                            self.show_player_audio = !self.show_player_audio;
                            self.show_player_subtitles = false;
                            self.show_player_sources = false;
                            self.show_player_quality_menu = false;
                            self.show_player_speed_menu = false;
                            self.show_player_episodes = false;
                        }
                        let mut vol = self.player_volume;
                        if ui.add_sized([92.0, 20.0], egui::Slider::new(&mut vol, 0.0..=1.3).show_value(false)).changed() {
                            self.player_volume = vol;
                            self.player_muted = vol <= 0.01;
                            if let Some(pl) = &mut self.builtin_player {
                                pl.update_volume(self.player_volume, self.player_muted);
                            }
                        }
                        if glass_circle_icon_btn(ui, if self.player_muted { Icon::VolumeMute } else { Icon::Volume }, 30.0, pal, false) {
                            self.player_muted = !self.player_muted;
                            if let Some(pl) = &mut self.builtin_player {
                                pl.update_volume(self.player_volume, self.player_muted);
                            }
                        }
                    });
                });
            });
        }

        // Center overlay: loading next episode / auto-next countdown / buffering spinner / error / tap controls
        if let Some(loading_lbl) = self.player_loading_next.clone() {
            let mut center_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(Rect::from_center_size(rect.center(), Vec2::new(420.0, 110.0)))
                    .layout(Layout::top_down(Align::Center)),
            );
            center_ui.spinner();
            center_ui.add_space(8.0);
            center_ui.label(bold_text(loading_lbl, 14.5, Color32::WHITE));
            ctx.request_repaint_after(Duration::from_millis(200));
        } else if let Some(t0) = self.auto_next_countdown_at {
            if let Some(next_lbl) = next_ep_label.clone() {
                let left = 5u64.saturating_sub(t0.elapsed().as_secs());
                let mut center_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(Rect::from_center_size(rect.center(), Vec2::new(380.0, 140.0)))
                        .layout(Layout::top_down(Align::Center)),
                );
                Frame::new()
                    .fill(Color32::from_rgba_unmultiplied(16, 18, 24, 244))
                    .stroke(Stroke::new(1.0, pal.accent.gamma_multiply(0.85)))
                    .corner_radius(CornerRadius::same(18))
                    .inner_margin(Margin::symmetric(20, 16))
                    .show(&mut center_ui, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.label(bold_text(format!("Up Next: {next_lbl}"), 15.5, Color32::WHITE));
                            ui.add_space(4.0);
                            ui.label(RichText::new(format!("Starting automatically in {left}s…")).size(12.0).color(Color32::WHITE.gamma_multiply(0.75)));
                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                if glass_pill_btn(ui, "Play Now", Some(Icon::Play), pal, true) {
                                    switch_episode = Some(ep_idx + 1);
                                }
                                if glass_pill_btn(ui, "Cancel", None, pal, false) {
                                    self.auto_next_countdown_at = None;
                                }
                            });
                        });
                    });
            }
        } else if is_buffering {
            let mut center_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(Rect::from_center_size(rect.center(), Vec2::new(420.0, 110.0)))
                    .layout(Layout::top_down(Align::Center)),
            );
            center_ui.spinner();
            center_ui.add_space(6.0);
            center_ui.label(med_text(
                format!("Buffering stream… {elapsed_s}s"),
                14.0,
                Color32::WHITE,
            ));
            if elapsed_s >= 6 {
                center_ui.add_space(4.0);
                center_ui.label(
                    RichText::new("Still connecting to remote media host…")
                        .size(11.5)
                        .color(Color32::WHITE.gamma_multiply(0.68)),
                );
            }
            ctx.request_repaint_after(Duration::from_millis(500));
        } else if let Some(err) = &error_msg {
            let err_card_w = 600.0_f32.min((rect.width() - 48.0).max(280.0));
            let mut center_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(Rect::from_center_size(rect.center(), Vec2::new(err_card_w, 260.0)))
                    .layout(Layout::top_down(Align::Center)),
            );
            let err_heading = if all_servers_failed {
                format!("All {total_servers} Servers Failed")
            } else {
                "Playback Error".to_string()
            };
            Frame::new()
                .fill(Color32::from_rgba_unmultiplied(16, 18, 24, 240))
                .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(0xFF, 0x69, 0x61, 110)))
                .corner_radius(CornerRadius::same(22))
                .inner_margin(Margin::symmetric(24, 20))
                .shadow(Shadow {
                    offset: [0, 12],
                    blur: 32,
                    spread: 0,
                    color: Color32::from_rgba_unmultiplied(0, 0, 0, 170),
                })
                .show(&mut center_ui, |ui| {
                    ui.vertical_centered(|ui| {
                        let (badge_r, _) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
                        ui.painter().circle_filled(badge_r.center(), 20.0, Color32::from_rgba_unmultiplied(0xFF, 0x69, 0x61, 36));
                        draw_icon(ui.painter(), badge_r.center(), 18.0, Icon::Info, Color32::from_rgb(0xFF, 0x69, 0x61), true);
                        ui.add_space(8.0);
                        ui.label(bold_text(err_heading, 17.0, Color32::from_rgb(0xFF, 0x69, 0x61)));
                        ui.add_space(6.0);
                        ui.label(RichText::new(err).size(12.8).color(Color32::WHITE.gamma_multiply(0.88)));
                        ui.add_space(14.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                            if has_servers {
                                let choose_lbl = if total_servers > 1 {
                                    format!("Choose Server ({total_servers})")
                                } else {
                                    "Sources & Quality".to_string()
                                };
                                if glass_pill_btn(ui, &choose_lbl, Some(Icon::Sliders), pal, true) {
                                    self.show_player_sources = true;
                                    self.show_player_quality_menu = false;
                                }
                            }
                            if all_servers_failed {
                                if glass_pill_btn(ui, "Retry All", Some(Icon::Refresh), pal, false) {
                                    retry_all_servers = true;
                                }
                            } else if has_next_server && glass_pill_btn(ui, &next_label, Some(Icon::Play), pal, false) {
                                switch_next_server = true;
                            }
                            if self.playing_item.is_some()
                                && glass_pill_btn(
                                    ui,
                                    "Search Other Providers",
                                    Some(Icon::Search),
                                    pal,
                                    all_servers_failed,
                                )
                            {
                                search_other_providers_from_player = true;
                            }
                            if glass_pill_btn(ui, "External", Some(Icon::External), pal, false) {
                                open_external = true;
                            }
                        });
                    });
                });
        } else if controls_visible && !modal_open {
            // Exact APK center controls: [ -10s ]   [ Play / Pause ]   [ +10s ]
            let center_rect = Rect::from_center_size(rect.center(), Vec2::new(280.0, 84.0));
            let mut center_ui = ui.new_child(egui::UiBuilder::new().max_rect(center_rect));
            center_ui.horizontal_centered(|ui| {
                ui.add_space(14.0);
                ui.spacing_mut().item_spacing.x = 24.0;
                if !is_live && glass_pill_btn(ui, "-10s", None, pal, false) {
                    restart_seek = Some((pos - 10.0).max(0.0));
                } else if is_live {
                    ui.add_space(56.0);
                }
                let (pp_r, pp_resp) = ui.allocate_exact_size(Vec2::splat(68.0), Sense::click());
                ui.painter().circle_filled(pp_r.center(), 34.0, Color32::from_rgba_unmultiplied(0, 0, 0, 148));
                ui.painter().circle_stroke(pp_r.center(), 34.0, Stroke::new(1.4, Color32::WHITE.gamma_multiply(0.85)));
                draw_icon(
                    ui.painter(),
                    pp_r.center() + if paused { Vec2::new(2.0, 0.0) } else { Vec2::ZERO },
                    26.0,
                    if paused { Icon::Play } else { Icon::Pause },
                    Color32::WHITE,
                    true,
                );
                if pp_resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if pp_resp.clicked() {
                    toggle_pause = true;
                }
                if !is_live && glass_pill_btn(ui, "+10s", None, pal, false) {
                    let target = pos + 10.0;
                    restart_seek = Some(duration_opt.map(|d| target.min(d)).unwrap_or(target));
                }
            });
        }

        // Speed Popover Menu (matches APK player_speed_btt)
        if self.show_player_speed_menu {
            egui::Area::new(Id::unique("player_speed_popover"))
                .order(Order::Foreground)
                .anchor(Align2::LEFT_BOTTOM, Vec2::new(165.0, -76.0))
                .show(ctx, |ui| {
                    Frame::new()
                        .fill(Color32::from_rgba_unmultiplied(16, 18, 24, 244))
                        .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 52)))
                        .corner_radius(CornerRadius::same(16))
                        .inner_margin(Margin::symmetric(12, 10))
                        .show(ui, |ui| {
                            ui.set_min_width(150.0);
                            ui.label(bold_text("Playback Speed", 12.5, Color32::WHITE));
                            ui.add_space(6.0);
                            for sp in [0.5f32, 0.75, 1.0, 1.25, 1.5, 2.0] {
                                let selected = (cur_speed - sp).abs() < 0.01;
                                let lbl = format!("{sp:.2}×").replace(".00×", "×").replace("0×", "×");
                                if glass_pill_btn(ui, &lbl, None, pal, selected) {
                                    self.show_player_speed_menu = false;
                                    if !selected {
                                        restart_speed = Some(sp);
                                    }
                                }
                                ui.add_space(3.0);
                            }
                        });
                });
        }

        // Quality Popover Menu (above bottom-right Quality button)
        if self.show_player_quality_menu {
            egui::Area::new(Id::unique("player_quality_popover"))
                .order(egui::Order::Foreground)
                .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-30.0, -82.0))
                .show(ctx, |ui| {
                    Frame::new()
                        .fill(Color32::from_rgba_unmultiplied(16, 18, 24, 244))
                        .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 52)))
                        .corner_radius(CornerRadius::same(16))
                        .inner_margin(Margin::symmetric(12, 10))
                        .show(ui, |ui| {
                            ui.set_min_width(248.0);
                            ui.horizontal(|ui| {
                                ui.label(bold_text("Video Quality", 13.0, Color32::WHITE));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if glass_circle_icon_btn(ui, Icon::Close, 22.0, pal, false) {
                                        self.show_player_quality_menu = false;
                                    }
                                });
                            });
                            ui.add_space(6.0);
                            for q in VideoQuality::ALL {
                                let selected = cur_quality == q;
                                let row_fill = if selected {
                                    pal.accent.gamma_multiply(0.32)
                                } else {
                                    Color32::from_rgba_unmultiplied(255, 255, 255, 10)
                                };
                                let row_stroke = if selected {
                                    Stroke::new(1.0, pal.accent)
                                } else {
                                    Stroke::new(0.5, Color32::from_rgba_unmultiplied(255, 255, 255, 20))
                                };
                                let resp = Frame::new()
                                    .fill(row_fill)
                                    .stroke(row_stroke)
                                    .corner_radius(CornerRadius::same(10))
                                    .inner_margin(Margin::symmetric(10, 7))
                                    .show(ui, |ui| {
                                        ui.set_min_width(224.0);
                                        ui.horizontal(|ui| {
                                            ui.label(med_text(q.label(), 12.0, Color32::WHITE));
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                if selected {
                                                    draw_icon(ui.painter(), ui.cursor().min + Vec2::new(-8.0, 8.0), 13.0, Icon::Check, pal.accent, false);
                                                    ui.add_space(18.0);
                                                }
                                                ui.label(
                                                    RichText::new(q.ram_hint())
                                                        .size(10.0)
                                                        .color(Color32::WHITE.gamma_multiply(0.52)),
                                                );
                                            });
                                        });
                                    })
                                    .response
                                    .interact(Sense::click());
                                if resp.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if resp.clicked() {
                                    self.show_player_quality_menu = false;
                                    if cur_quality != q {
                                        restart_quality = Some(q);
                                    }
                                }
                                ui.add_space(4.0);
                            }
                        });
                });
        }

        // In-player Episodes Picker Modal (mirrors Android CloudStream episode switch list!)
        if self.show_player_episodes && !self.playing_episodes_queue.is_empty() {
            let mut dismiss_eps = false;
            let eps_snap = self.playing_episodes_queue.clone();
            egui::Area::new(Id::unique("player_episodes_backdrop"))
                .fixed_pos(rect.min)
                .order(Order::Foreground)
                .show(ctx, |ui| {
                    let (bg_r, bg_resp) = ui.allocate_exact_size(rect.size(), Sense::click());
                    ui.painter().rect_filled(bg_r, CornerRadius::ZERO, Color32::from_rgba_unmultiplied(0, 0, 0, 168));
                    if bg_resp.clicked() {
                        dismiss_eps = true;
                    }
                });
            let dlg_w = (rect.width() - 80.0).clamp(400.0, 620.0);
            let dlg_h = (rect.height() - 120.0).clamp(280.0, 520.0);
            egui::Area::new(Id::unique("player_episodes_modal"))
                .order(Order::Foreground)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    Frame::new()
                        .fill(Color32::from_rgba_unmultiplied(16, 18, 24, 248))
                        .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 58)))
                        .corner_radius(CornerRadius::same(22))
                        .inner_margin(Margin::symmetric(20, 16))
                        .show(ui, |ui| {
                            ui.set_width(dlg_w);
                            ui.set_max_height(dlg_h);
                            ui.horizontal(|ui| {
                                ui.label(bold_text("Episodes", 16.5, Color32::WHITE));
                                pill_badge(ui, &format!("{}", eps_snap.len()), pal.accent.gamma_multiply(0.32), Color32::WHITE);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if glass_circle_icon_btn(ui, Icon::Close, 30.0, pal, false) {
                                        dismiss_eps = true;
                                    }
                                });
                            });
                            ui.add_space(10.0);
                            ScrollArea::vertical()
                                .id_salt("player_episodes_scroll")
                                .max_height((dlg_h - 68.0).max(180.0))
                                .show(ui, |ui| {
                                    for (i, (ep, ek)) in eps_snap.iter().enumerate() {
                                        let is_cur = i == ep_idx;
                                        let watched = self.state.watched_episodes.iter().any(|w| w == ek);
                                        let ep_prog = self.state.playback_progress.get(ek);
                                        let fill = if is_cur {
                                            pal.accent.gamma_multiply(0.30)
                                        } else {
                                            Color32::from_rgba_unmultiplied(255, 255, 255, 12)
                                        };
                                        let stroke = if is_cur {
                                            Stroke::new(1.2, pal.accent)
                                        } else {
                                            Stroke::new(0.6, Color32::from_rgba_unmultiplied(255, 255, 255, 24))
                                        };
                                        let resp = Frame::new()
                                            .fill(fill)
                                            .stroke(stroke)
                                            .corner_radius(CornerRadius::same(12))
                                            .inner_margin(Margin::symmetric(12, 9))
                                            .show(ui, |ui| {
                                                ui.set_width((dlg_w - 28.0).max(260.0));
                                                ui.horizontal(|ui| {
                                                    pill_badge(ui, &format_episode_badge(ep), pal.accent.gamma_multiply(0.28), Color32::WHITE);
                                                    ui.label(bold_text(truncate_chars(&ep.title, 44), 12.6, Color32::WHITE));
                                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                        if is_cur {
                                                            pill_badge(ui, "PLAYING", APK_TEST_PASS.gamma_multiply(0.35), APK_TEST_PASS);
                                                        } else if watched {
                                                            pill_badge(ui, "WATCHED", Color32::from_rgba_unmultiplied(48, 209, 88, 45), Color32::from_rgb(0x63, 0xE6, 0x82));
                                                        } else if let Some(rem) = ep_prog.filter(|p| p.is_resumable()).and_then(|p| p.remaining_label()) {
                                                            pill_badge(ui, &rem, pal.accent.gamma_multiply(0.28), Color32::WHITE);
                                                        }
                                                    });
                                                });
                                            })
                                            .response
                                            .interact(Sense::click());
                                        if resp.hovered() {
                                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                        }
                                        if resp.clicked() && !is_cur {
                                            switch_episode = Some(i);
                                            dismiss_eps = true;
                                        }
                                        ui.add_space(5.0);
                                    }
                                });
                        });
                });
            if dismiss_eps {
                self.show_player_episodes = false;
            }
        }

        // Audio Tracks Picker Modal (Multi-audio MKV/MP4 stream switcher!)
        if self.show_player_audio {
            let mut dismiss_audio = false;
            egui::Area::new(Id::unique("player_audio_backdrop"))
                .fixed_pos(rect.min)
                .order(Order::Foreground)
                .show(ctx, |ui| {
                    let (bg_r, bg_resp) = ui.allocate_exact_size(rect.size(), Sense::click());
                    ui.painter().rect_filled(bg_r, CornerRadius::ZERO, Color32::from_rgba_unmultiplied(0, 0, 0, 168));
                    if bg_resp.clicked() {
                        dismiss_audio = true;
                    }
                });
            let dlg_w = (rect.width() - 80.0).clamp(380.0, 560.0);
            let dlg_h = (rect.height() - 140.0).clamp(220.0, 440.0);
            egui::Area::new(Id::unique("player_audio_modal"))
                .order(Order::Foreground)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    Frame::new()
                        .fill(Color32::from_rgba_unmultiplied(16, 18, 24, 248))
                        .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 58)))
                        .corner_radius(CornerRadius::same(22))
                        .inner_margin(Margin::symmetric(20, 16))
                        .show(ui, |ui| {
                            ui.set_width(dlg_w);
                            ui.set_max_height(dlg_h);
                            ui.horizontal(|ui| {
                                ui.label(bold_text("Audio Tracks", 16.5, Color32::WHITE));
                                pill_badge(ui, &format!("{}", audio_tracks.len()), pal.accent.gamma_multiply(0.32), Color32::WHITE);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if glass_circle_icon_btn(ui, Icon::Close, 30.0, pal, false) {
                                        dismiss_audio = true;
                                    }
                                });
                            });
                            ui.add_space(10.0);
                            if audio_tracks.is_empty() {
                                ui.label(
                                    RichText::new("Detecting audio tracks via ffprobe… (or this stream has a single default audio track).")
                                        .size(12.0)
                                        .color(Color32::WHITE.gamma_multiply(0.68)),
                                );
                            } else {
                                ScrollArea::vertical()
                                    .id_salt("player_audio_scroll")
                                    .max_height((dlg_h - 68.0).max(140.0))
                                    .show(ui, |ui| {
                                        for tr in &audio_tracks {
                                            let is_cur = tr.relative_index == active_audio_idx;
                                            let fill = if is_cur {
                                                pal.accent.gamma_multiply(0.30)
                                            } else {
                                                Color32::from_rgba_unmultiplied(255, 255, 255, 12)
                                            };
                                            let stroke = if is_cur {
                                                Stroke::new(1.2, pal.accent)
                                            } else {
                                                Stroke::new(0.6, Color32::from_rgba_unmultiplied(255, 255, 255, 24))
                                            };
                                            let resp = Frame::new()
                                                .fill(fill)
                                                .stroke(stroke)
                                                .corner_radius(CornerRadius::same(12))
                                                .inner_margin(Margin::symmetric(12, 10))
                                                .show(ui, |ui| {
                                                    ui.set_width((dlg_w - 28.0).max(240.0));
                                                    ui.horizontal(|ui| {
                                                        ui.label(bold_text(tr.display_label("Audio"), 12.6, Color32::WHITE));
                                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                            if is_cur {
                                                                pill_badge(ui, "ACTIVE", APK_TEST_PASS.gamma_multiply(0.35), APK_TEST_PASS);
                                                            }
                                                        });
                                                    });
                                                })
                                                .response
                                                .interact(Sense::click());
                                            if resp.hovered() {
                                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                            }
                                            if resp.clicked() && !is_cur {
                                                switch_audio_track = Some(tr.relative_index);
                                                dismiss_audio = true;
                                            }
                                            ui.add_space(6.0);
                                        }
                                    });
                            }
                        });
                });
            if dismiss_audio {
                self.show_player_audio = false;
            }
        }

        // Subtitles Picker Modal (Embedded MKV/MP4 + CloudStream External SubtitleFiles!)
        if self.show_player_subtitles {
            let mut dismiss_subs = false;
            let ext_subs_snap = self.player_subtitles.clone();
            let active_key = self.active_sub_key.clone();
            egui::Area::new(Id::unique("player_subs_backdrop"))
                .fixed_pos(rect.min)
                .order(Order::Foreground)
                .show(ctx, |ui| {
                    let (bg_r, bg_resp) = ui.allocate_exact_size(rect.size(), Sense::click());
                    ui.painter().rect_filled(bg_r, CornerRadius::ZERO, Color32::from_rgba_unmultiplied(0, 0, 0, 168));
                    if bg_resp.clicked() {
                        dismiss_subs = true;
                    }
                });
            let dlg_w = (rect.width() - 72.0).clamp(420.0, 660.0);
            let dlg_h = (rect.height() - 108.0).clamp(320.0, 560.0);
            egui::Area::new(Id::unique("player_subs_modal"))
                .order(Order::Foreground)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    Frame::new()
                        .fill(Color32::from_rgba_unmultiplied(16, 18, 24, 248))
                        .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 58)))
                        .corner_radius(CornerRadius::same(22))
                        .inner_margin(Margin::symmetric(20, 16))
                        .show(ui, |ui| {
                            ui.set_width(dlg_w);
                            ui.set_max_height(dlg_h);
                            ui.horizontal(|ui| {
                                ui.label(bold_text("Subtitles", 16.5, Color32::WHITE));
                                pill_badge(
                                    ui,
                                    &format!("{}", embedded_subs.len() + ext_subs_snap.len()),
                                    pal.accent.gamma_multiply(0.32),
                                    Color32::WHITE,
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if glass_circle_icon_btn(ui, Icon::Close, 30.0, pal, false) {
                                        dismiss_subs = true;
                                    }
                                    if glass_pill_btn(ui, "Off", None, pal, active_key.is_none()) {
                                        clear_sub = true;
                                    }
                                });
                            });
                            if self.sub_loading {
                                ui.add_space(6.0);
                                ui.horizontal(|ui| {
                                    ui.spinner();
                                    ui.label(RichText::new("Loading subtitle cues…").size(12.0).color(Color32::WHITE.gamma_multiply(0.75)));
                                });
                            } else if let Some(err) = &self.sub_error {
                                ui.add_space(6.0);
                                ui.label(RichText::new(err).size(11.5).color(APK_ONGOING_RED));
                            } else if active_key.is_some() && !self.active_sub_cues.is_empty() {
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(format!(
                                        "Active: {} ({} cues loaded)",
                                        self.active_sub_label.as_deref().unwrap_or("Subtitle"),
                                        self.active_sub_cues.len()
                                    ))
                                    .size(11.5)
                                    .color(APK_TEST_PASS),
                                );
                            }
                            ui.add_space(8.0);
                            // Style & Timing controls row
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(6.0, 5.0);
                                ui.label(med_text("Size:", 11.5, Color32::WHITE.gamma_multiply(0.75)));
                                for (lbl, sz) in [("S", 17.0f32), ("M", 22.0), ("L", 28.0)] {
                                    if glass_pill_btn(ui, lbl, None, pal, (self.sub_font_size - sz).abs() < 0.5) {
                                        self.sub_font_size = sz;
                                    }
                                }
                                ui.add_space(10.0);
                                ui.label(med_text(&format!("Sync: {:+.1}s", self.sub_offset_secs), 11.5, Color32::WHITE.gamma_multiply(0.75)));
                                if glass_pill_btn(ui, "-0.5s", None, pal, false) {
                                    self.sub_offset_secs = (self.sub_offset_secs - 0.5).clamp(-30.0, 30.0);
                                }
                                if glass_pill_btn(ui, "+0.5s", None, pal, false) {
                                    self.sub_offset_secs = (self.sub_offset_secs + 0.5).clamp(-30.0, 30.0);
                                }
                                if self.sub_offset_secs.abs() > 0.05 && glass_pill_btn(ui, "Reset", None, pal, false) {
                                    self.sub_offset_secs = 0.0;
                                }
                            });

                            if ext_subs_snap.len() > 8 {
                                ui.add_space(8.0);
                                ui.add(
                                    TextEdit::singleline(&mut self.sub_filter)
                                        .hint_text("Filter subtitle language…")
                                        .desired_width(dlg_w - 20.0),
                                );
                            }
                            ui.add_space(8.0);
                            let q = self.sub_filter.trim().to_ascii_lowercase();
                            ScrollArea::vertical()
                                .id_salt("player_subs_scroll")
                                .max_height((dlg_h - 175.0).max(160.0))
                                .show(ui, |ui| {
                                    if !embedded_subs.is_empty() {
                                        ui.label(bold_text("Embedded Tracks (Container)", 12.0, Color32::WHITE.gamma_multiply(0.7)));
                                        ui.add_space(4.0);
                                        for tr in &embedded_subs {
                                            let key = format!("emb:{}", tr.relative_index);
                                            let is_cur = active_key.as_deref() == Some(key.as_str());
                                            let lbl = tr.display_label("Sub");
                                            let text_ok = tr.is_text_subtitle();
                                            let fill = if is_cur {
                                                pal.accent.gamma_multiply(0.30)
                                            } else {
                                                Color32::from_rgba_unmultiplied(255, 255, 255, 12)
                                            };
                                            let resp = Frame::new()
                                                .fill(fill)
                                                .stroke(Stroke::new(if is_cur { 1.2 } else { 0.6 }, if is_cur { pal.accent } else { Color32::from_rgba_unmultiplied(255, 255, 255, 24) }))
                                                .corner_radius(CornerRadius::same(11))
                                                .inner_margin(Margin::symmetric(12, 8))
                                                .show(ui, |ui| {
                                                    ui.set_width((dlg_w - 28.0).max(240.0));
                                                    ui.horizontal(|ui| {
                                                        ui.label(bold_text(&lbl, 12.2, if text_ok { Color32::WHITE } else { Color32::WHITE.gamma_multiply(0.5) }));
                                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                            if is_cur {
                                                                pill_badge(ui, "ACTIVE", APK_TEST_PASS.gamma_multiply(0.35), APK_TEST_PASS);
                                                            } else if !text_ok {
                                                                pill_badge(ui, "IMAGE ONLY", APK_TEST_WARN.gamma_multiply(0.25), APK_TEST_WARN);
                                                            }
                                                        });
                                                    });
                                                })
                                                .response
                                                .interact(Sense::click());
                                            if text_ok && resp.hovered() {
                                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                            }
                                            if text_ok && resp.clicked() {
                                                load_emb_sub = Some((tr.relative_index, lbl));
                                            }
                                            ui.add_space(4.0);
                                        }
                                        ui.add_space(8.0);
                                    }

                                    if !ext_subs_snap.is_empty() {
                                        ui.label(bold_text("External Subtitles (Provider)", 12.0, Color32::WHITE.gamma_multiply(0.7)));
                                        ui.add_space(4.0);
                                        let mut shown = 0usize;
                                        for (idx, tr) in ext_subs_snap.iter().enumerate() {
                                            if !q.is_empty() && !tr.lang.to_ascii_lowercase().contains(&q) {
                                                continue;
                                            }
                                            shown += 1;
                                            let key = format!("ext:{idx}");
                                            let is_cur = active_key.as_deref() == Some(key.as_str());
                                            let fill = if is_cur {
                                                pal.accent.gamma_multiply(0.30)
                                            } else {
                                                Color32::from_rgba_unmultiplied(255, 255, 255, 12)
                                            };
                                            let resp = Frame::new()
                                                .fill(fill)
                                                .stroke(Stroke::new(if is_cur { 1.2 } else { 0.6 }, if is_cur { pal.accent } else { Color32::from_rgba_unmultiplied(255, 255, 255, 24) }))
                                                .corner_radius(CornerRadius::same(11))
                                                .inner_margin(Margin::symmetric(12, 8))
                                                .show(ui, |ui| {
                                                    ui.set_width((dlg_w - 28.0).max(240.0));
                                                    ui.horizontal(|ui| {
                                                        ui.label(bold_text(&tr.lang, 12.2, Color32::WHITE));
                                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                            if is_cur {
                                                                pill_badge(ui, "ACTIVE", APK_TEST_PASS.gamma_multiply(0.35), APK_TEST_PASS);
                                                            }
                                                        });
                                                    });
                                                })
                                                .response
                                                .interact(Sense::click());
                                            if resp.hovered() {
                                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                            }
                                            if resp.clicked() {
                                                load_ext_sub = Some(idx);
                                            }
                                            ui.add_space(4.0);
                                        }
                                        if shown == 0 {
                                            ui.label(RichText::new("No subtitles match this filter.").size(12.0).color(Color32::WHITE.gamma_multiply(0.6)));
                                        }
                                    }

                                    if embedded_subs.is_empty() && ext_subs_snap.is_empty() {
                                        ui.label(
                                            RichText::new("No embedded or provider subtitles were found for this stream.")
                                                .size(12.0)
                                                .color(Color32::WHITE.gamma_multiply(0.65)),
                                        );
                                    }
                                });
                        });
                });
            if dismiss_subs {
                self.show_player_subtitles = false;
            }
        }

        // CloudStream Phone-App Style Sources / Servers & Quality Selection Modal
        if self.show_player_sources {
            let mut dismiss_modal = false;
            egui::Area::new(Id::unique("player_sources_backdrop"))
                .order(egui::Order::Foreground)
                .fixed_pos(rect.min)
                .show(ctx, |ui| {
                    let (bg_rect, bg_resp) = ui.allocate_exact_size(rect.size(), Sense::click());
                    ui.painter().rect_filled(
                        bg_rect,
                        CornerRadius::ZERO,
                        Color32::from_rgba_unmultiplied(0, 0, 0, 178),
                    );
                    if bg_resp.clicked() {
                        dismiss_modal = true;
                    }
                });

            let dialog_w = (rect.width() - 64.0).clamp(520.0, 860.0);
            let dialog_h = (rect.height() - 108.0).clamp(320.0, 560.0);
            let queue_snapshot = self.player_queue.clone();
            let q_tags = collect_quality_tags(&queue_snapshot);
            let active_idx = self.player_queue_idx;
            let failed_map = self.player_failed_servers.clone();

            egui::Area::new(Id::unique("player_sources_modal"))
                .order(egui::Order::Foreground)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    Frame::new()
                        .fill(Color32::from_rgba_unmultiplied(16, 18, 24, 248))
                        .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 58)))
                        .corner_radius(CornerRadius::same(22))
                        .inner_margin(Margin::symmetric(20, 18))
                        .show(ui, |ui| {
                            ui.set_width(dialog_w);
                            ui.set_max_height(dialog_h);

                            // Header
                            ui.horizontal(|ui| {
                                ui.label(bold_text("Sources & Quality", 16.5, Color32::WHITE));
                                pill_badge(
                                    ui,
                                    &format!("{} server{}", queue_snapshot.len(), if queue_snapshot.len() == 1 { "" } else { "s" }),
                                    Color32::from_rgba_unmultiplied(255, 255, 255, 26),
                                    Color32::WHITE,
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    if glass_circle_icon_btn(ui, Icon::Close, 30.0, pal, false) {
                                        dismiss_modal = true;
                                    }
                                    if queue_snapshot.len() > 1 {
                                        if glass_pill_btn(ui, "Retry All", Some(Icon::Refresh), pal, false) {
                                            retry_all_servers = true;
                                            dismiss_modal = true;
                                        }
                                        let auto_on = self.state.settings.auto_switch_servers;
                                        let auto_lbl = if auto_on { "Auto-Switch: ON" } else { "Auto-Switch: OFF" };
                                        if glass_pill_btn(ui, auto_lbl, None, pal, auto_on) {
                                            self.state.settings.auto_switch_servers = !auto_on;
                                            self.dirty_save = true;
                                        }
                                    }
                                });
                            });
                            if !failed_map.is_empty() {
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new("Servers marked red failed upstream (e.g., QUOTA 403, NOT FOUND, HTTP 429, or ZIP archive). Select another server below.")
                                        .size(11.5)
                                        .color(Color32::from_rgb(0xFF, 0x9F, 0x0A)),
                                );
                            }

                            // Quality Filter Chips across returned servers
                            if q_tags.len() > 1 {
                                ui.add_space(10.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                    if glass_pill_btn(ui, &format!("All ({})", queue_snapshot.len()), None, pal, self.player_source_quality_filter.is_none()) {
                                        self.player_source_quality_filter = None;
                                    }
                                    for qt in &q_tags {
                                        let count = queue_snapshot
                                            .iter()
                                            .filter(|s| s.quality_tag().as_deref() == Some(qt.as_str()))
                                            .count();
                                        let sel = self.player_source_quality_filter.as_deref() == Some(qt.as_str());
                                        if glass_pill_btn(ui, &format!("{qt} ({count})"), None, pal, sel) {
                                            self.player_source_quality_filter = Some(qt.clone());
                                        }
                                    }
                                });
                            }

                            ui.add_space(12.0);
                            let body_h = (dialog_h - if q_tags.len() > 1 { 174.0 } else { 138.0 }).max(160.0);
                            let left_w = (dialog_w * 0.65 - 12.0).max(300.0);
                            let right_w = (dialog_w - left_w - 16.0).max(170.0);

                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = 16.0;

                                // Left column: Server / Source single-choice list (like Android CloudStream)
                                ui.allocate_ui_with_layout(
                                    Vec2::new(left_w, body_h),
                                    Layout::top_down(Align::LEFT),
                                    |ui| {
                                        ui.label(bold_text("Source", 12.5, Color32::WHITE.gamma_multiply(0.75)));
                                        ui.add_space(6.0);
                                        egui::ScrollArea::vertical()
                                            .id_salt("player_sources_list")
                                            .max_height((body_h - 24.0).max(120.0))
                                            .auto_shrink([false, false])
                                            .show(ui, |ui| {
                                                let active_filter = self.player_source_quality_filter.clone();
                                                let mut shown = 0usize;
                                                for (i, s) in queue_snapshot.iter().enumerate() {
                                                    let tag = s.quality_tag();
                                                    if let Some(fq) = active_filter.as_deref() {
                                                        if tag.as_deref() != Some(fq) {
                                                            continue;
                                                        }
                                                    }
                                                    shown += 1;
                                                    let is_current = i == active_idx;
                                                    let fail_badge = failed_map.get(&s.url);
                                                    let row_fill = if is_current {
                                                        pal.accent.gamma_multiply(0.28)
                                                    } else if fail_badge.is_some() {
                                                        Color32::from_rgba_unmultiplied(255, 69, 58, 26)
                                                    } else {
                                                        Color32::from_rgba_unmultiplied(255, 255, 255, 14)
                                                    };
                                                    let row_stroke = if is_current {
                                                        Stroke::new(1.2, pal.accent)
                                                    } else if fail_badge.is_some() {
                                                        Stroke::new(0.8, Color32::from_rgba_unmultiplied(255, 69, 58, 120))
                                                    } else {
                                                        Stroke::new(0.6, Color32::from_rgba_unmultiplied(255, 255, 255, 26))
                                                    };

                                                    let mut clicked_ext = false;
                                                    let frame_resp = Frame::new()
                                                        .fill(row_fill)
                                                        .stroke(row_stroke)
                                                        .corner_radius(CornerRadius::same(12))
                                                        .inner_margin(Margin::symmetric(12, 9))
                                                        .show(ui, |ui| {
                                                            ui.set_width((left_w - 30.0).max(240.0));
                                                            ui.horizontal(|ui| {
                                                                ui.vertical(|ui| {
                                                                    ui.horizontal(|ui| {
                                                                        ui.spacing_mut().item_spacing.x = 6.0;
                                                                        ui.label(bold_text(
                                                                            format!("{}. {}", i + 1, s.source_name),
                                                                            12.8,
                                                                            Color32::WHITE,
                                                                        ));
                                                                        if let Some(qt) = &tag {
                                                                            pill_badge(ui, qt, pal.accent.gamma_multiply(0.28), Color32::WHITE);
                                                                        }
                                                                        pill_badge(ui, s.format_badge(), Color32::from_rgba_unmultiplied(255, 255, 255, 20), Color32::WHITE.gamma_multiply(0.85));
                                                                        if is_current && fail_badge.is_none() {
                                                                            pill_badge(ui, "PLAYING", Color32::from_rgba_unmultiplied(48, 209, 88, 65), Color32::from_rgb(0x63, 0xE6, 0x82));
                                                                        } else if let Some(err_lbl) = fail_badge {
                                                                            pill_badge(ui, err_lbl, Color32::from_rgba_unmultiplied(255, 69, 58, 70), Color32::from_rgb(0xFF, 0x8A, 0x80));
                                                                        }
                                                                    });
                                                                    ui.label(
                                                                        RichText::new(truncate_chars(&s.title, 56))
                                                                            .size(11.0)
                                                                            .color(Color32::WHITE.gamma_multiply(0.58)),
                                                                    );
                                                                });
                                                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                                    if glass_pill_btn(ui, "Ext", Some(Icon::External), pal, false) {
                                                                        clicked_ext = true;
                                                                    }
                                                                });
                                                            });
                                                        })
                                                        .response
                                                        .interact(Sense::click());
                                                    if frame_resp.hovered() {
                                                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                                    }
                                                    if clicked_ext {
                                                        external_server = Some(s.clone());
                                                    } else if frame_resp.clicked() {
                                                        switch_to_server = Some(i);
                                                        dismiss_modal = true;
                                                    }
                                                    ui.add_space(6.0);
                                                }
                                                if shown == 0 {
                                                    ui.label(
                                                        RichText::new("No servers match this quality filter.")
                                                            .size(12.0)
                                                            .color(Color32::WHITE.gamma_multiply(0.6)),
                                                    );
                                                }
                                            });
                                    },
                                );

                                // Right column: All Output Video Qualities (like CloudStream Tracks Dialog)
                                ui.allocate_ui_with_layout(
                                    Vec2::new(right_w, body_h),
                                    Layout::top_down(Align::LEFT),
                                    |ui| {
                                        ui.label(bold_text("Output Quality", 12.5, Color32::WHITE.gamma_multiply(0.75)));
                                        ui.add_space(6.0);
                                        egui::ScrollArea::vertical()
                                            .id_salt("player_quality_list")
                                            .max_height((body_h - 24.0).max(120.0))
                                            .auto_shrink([false, false])
                                            .show(ui, |ui| {
                                                for q in VideoQuality::ALL {
                                                    let selected = cur_quality == q;
                                                    let fill = if selected {
                                                        pal.accent.gamma_multiply(0.32)
                                                    } else {
                                                        Color32::from_rgba_unmultiplied(255, 255, 255, 12)
                                                    };
                                                    let stroke = if selected {
                                                        Stroke::new(1.2, pal.accent)
                                                    } else {
                                                        Stroke::new(0.6, Color32::from_rgba_unmultiplied(255, 255, 255, 22))
                                                    };
                                                    let q_resp = Frame::new()
                                                        .fill(fill)
                                                        .stroke(stroke)
                                                        .corner_radius(CornerRadius::same(11))
                                                        .inner_margin(Margin::symmetric(10, 8))
                                                        .show(ui, |ui| {
                                                            ui.set_width((right_w - 28.0).max(130.0));
                                                            ui.vertical(|ui| {
                                                                ui.horizontal(|ui| {
                                                                    ui.label(med_text(q.label(), 11.8, Color32::WHITE));
                                                                });
                                                                ui.label(
                                                                    RichText::new(q.ram_hint())
                                                                        .size(10.0)
                                                                        .color(Color32::WHITE.gamma_multiply(0.55)),
                                                                );
                                                            });
                                                        })
                                                        .response
                                                        .interact(Sense::click());
                                                    if q_resp.hovered() {
                                                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                                    }
                                                    if q_resp.clicked() {
                                                        dismiss_modal = true;
                                                        if cur_quality != q {
                                                            restart_quality = Some(q);
                                                        }
                                                    }
                                                    ui.add_space(5.0);
                                                }
                                            });
                                    },
                                );
                            });

                            ui.add_space(10.0);
                            ui.separator();
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                ui.label(bold_text("Play With:", 11.5, Color32::WHITE.gamma_multiply(0.75)));
                                for pref in PlayerPreference::ALL {
                                    if pref == PlayerPreference::Auto {
                                        continue;
                                    }
                                    let avail = self.players.is_available(pref, &self.state.settings.custom_player_path);
                                    let short = match pref {
                                        PlayerPreference::Builtin => "Built-in",
                                        PlayerPreference::Mpv => "mpv",
                                        PlayerPreference::Vlc => "VLC",
                                        PlayerPreference::Ffplay => "ffplay",
                                        PlayerPreference::Browser => "Browser",
                                        PlayerPreference::Custom => "Custom",
                                        PlayerPreference::Auto => "Auto",
                                    };
                                    let lbl = if avail {
                                        short.to_string()
                                    } else {
                                        format!("{short} (missing)")
                                    };
                                    let is_cur = self.state.settings.player == pref;
                                    if glass_pill_btn(ui, &lbl, None, pal, is_cur) {
                                        launch_engine_req = Some(pref);
                                        dismiss_modal = true;
                                    }
                                }
                            });
                        });
                });

            if dismiss_modal {
                self.show_player_sources = false;
            }
        }

        if clear_sub {
            self.clear_active_subtitle();
        } else if let Some(idx) = load_ext_sub {
            self.load_external_subtitle_track(idx);
        } else if let Some((rel_idx, lbl)) = load_emb_sub {
            self.load_embedded_subtitle_track(rel_idx, lbl);
        }

        let cache_cfg = self.video_cache_config();
        let preserve_seek = if is_live {
            0.0
        } else if pos > 3.0 {
            pos.max(self.active_resume_secs)
        } else {
            self.active_resume_secs
        };
        if let Some(engine) = launch_engine_req {
            self.state.settings.player = engine;
            self.dirty_save = true;
            if engine == PlayerPreference::Builtin {
                if let Some(mut pl) = self.builtin_player.take() {
                    pl.stop();
                }
                self.builtin_player = Some(BuiltinPlayer::start(
                    link_clone,
                    cur_quality,
                    preserve_seek,
                    cur_speed,
                    self.player_muted,
                    self.player_volume,
                    cache_cfg,
                    Arc::clone(&self.yuv_renderer),
                    ctx.clone(),
                ));
            } else {
                match launch_external_stream(
                    &link_clone,
                    engine,
                    &self.state.settings.custom_player_path,
                    &self.players,
                ) {
                    Ok(msg) => {
                        if let Some(mut pl) = self.builtin_player.take() {
                            pl.stop();
                        }
                        self.notify(msg);
                    }
                    Err(err) => self.notify(err),
                }
            }
        } else if let Some(ext_link) = external_server {
            if let Some(mut pl) = self.builtin_player.take() {
                pl.stop();
            }
            self.show_player_sources = false;
            self.start_external(&ext_link);
        } else if retry_all_servers && !self.player_queue.is_empty() {
            self.player_failed_servers.clear();
            self.player_auto_tried.clear();
            self.player_queue_idx = 0;
            let first = self.player_queue[0].clone();
            if let Some(mut pl) = self.builtin_player.take() {
                pl.stop();
            }
            self.notify(format!("Retrying all {} server(s) from Server 1…", self.player_queue.len()));
            self.builtin_player = Some(BuiltinPlayer::start(
                first,
                cur_quality,
                preserve_seek,
                cur_speed,
                self.player_muted,
                self.player_volume,
                cache_cfg,
                Arc::clone(&self.yuv_renderer),
                ctx.clone(),
            ));
        } else if let Some((next_idx, badge)) = auto_switch_to {
            let old_num = self.player_queue_idx + 1;
            let new_num = next_idx + 1;
            self.player_queue_idx = next_idx;
            let next_link = self.player_queue[next_idx].clone();
            if let Some(mut pl) = self.builtin_player.take() {
                pl.stop();
            }
            let resume_note = if preserve_seek >= 5.0 {
                format!(" (resuming at {})", format_player_time(preserve_seek))
            } else {
                String::new()
            };
            self.notify(format!(
                "Server {old_num}/{total_servers} failed ({badge}) — auto-switching to Server {new_num}/{total_servers}{resume_note}…"
            ));
            self.builtin_player = Some(BuiltinPlayer::start(
                next_link,
                cur_quality,
                preserve_seek,
                cur_speed,
                self.player_muted,
                self.player_volume,
                cache_cfg,
                Arc::clone(&self.yuv_renderer),
                ctx.clone(),
            ));
        } else if let Some(idx) = switch_to_server {
            if let Some(next_link) = self.player_queue.get(idx).cloned() {
                self.player_queue_idx = idx;
                if let Some(mut pl) = self.builtin_player.take() {
                    pl.stop();
                }
                self.builtin_player = Some(BuiltinPlayer::start(
                    next_link,
                    cur_quality,
                    preserve_seek,
                    cur_speed,
                    self.player_muted,
                    self.player_volume,
                    cache_cfg,
                    Arc::clone(&self.yuv_renderer),
                    ctx.clone(),
                ));
            }
        } else if switch_prev_server && !self.player_queue.is_empty() {
            self.player_queue_idx = (self.player_queue_idx + self.player_queue.len() - 1) % self.player_queue.len();
            let prev_link = self.player_queue[self.player_queue_idx].clone();
            if let Some(mut pl) = self.builtin_player.take() {
                pl.stop();
            }
            self.builtin_player = Some(BuiltinPlayer::start(
                prev_link,
                cur_quality,
                preserve_seek,
                cur_speed,
                self.player_muted,
                self.player_volume,
                cache_cfg,
                Arc::clone(&self.yuv_renderer),
                ctx.clone(),
            ));
        } else if switch_next_server && !self.player_queue.is_empty() {
            self.player_queue_idx = (self.player_queue_idx + 1) % self.player_queue.len();
            let next_link = self.player_queue[self.player_queue_idx].clone();
            if let Some(mut pl) = self.builtin_player.take() {
                pl.stop();
            }
            self.builtin_player = Some(BuiltinPlayer::start(
                next_link,
                cur_quality,
                preserve_seek,
                cur_speed,
                self.player_muted,
                self.player_volume,
                cache_cfg,
                Arc::clone(&self.yuv_renderer),
                ctx.clone(),
            ));
        } else if let Some(audio_idx) = switch_audio_track {
            self.restart_builtin_keeping_proxy(
                ctx,
                if is_live { 0.0 } else { pos },
                cur_speed,
                cur_quality,
                Some(audio_idx),
            );
            self.notify(format!("Switched to Audio Track {}", audio_idx + 1));
        } else if let Some(target_ep) = switch_episode.or(auto_advance_ep) {
            self.start_episode_switch(target_ep, false);
        } else if search_other_providers_from_player {
            self.record_playback_progress(true);
            let search_title = self
                .playing_item
                .as_ref()
                .map(|it| clean_search_title(&it.title))
                .unwrap_or_default();
            self.show_player_sources = false;
            self.show_player_quality_menu = false;
            self.show_player_speed_menu = false;
            self.show_player_episodes = false;
            self.show_player_subtitles = false;
            self.show_player_audio = false;
            self.player_loading_next = None;
            self.auto_next_countdown_at = None;
            self.pending_episode_switch = false;
            self.clear_active_subtitle();
            self.seek_drag_secs = None;
            self.active_resume_secs = 0.0;
            if let Some(mut pl) = self.builtin_player.take() {
                pl.stop();
            }
            if self.player_fullscreen {
                self.set_fullscreen(ctx, false);
            }
            if !search_title.is_empty() {
                self.detail = None;
                self.tab = NavTab::Search;
                self.search_source = "all".to_string();
                self.search_query = search_title;
                self.run_search();
            }
        } else if close_player {
            self.record_playback_progress(true);
            self.show_player_sources = false;
            self.show_player_quality_menu = false;
            self.show_player_speed_menu = false;
            self.show_player_episodes = false;
            self.show_player_subtitles = false;
            self.show_player_audio = false;
            self.player_loading_next = None;
            self.auto_next_countdown_at = None;
            self.pending_episode_switch = false;
            self.clear_active_subtitle();
            self.seek_drag_secs = None;
            self.active_resume_secs = 0.0;
            if let Some(mut pl) = self.builtin_player.take() {
                pl.stop();
            }
            if self.player_fullscreen {
                self.set_fullscreen(ctx, false);
            }
        } else if open_external {
            self.record_playback_progress(true);
            if let Some(mut pl) = self.builtin_player.take() {
                pl.stop();
            }
            self.start_external(&link_clone);
        } else if toggle_pause {
            if paused {
                self.restart_builtin_keeping_proxy(
                    ctx,
                    if is_live { 0.0 } else { pos },
                    cur_speed,
                    cur_quality,
                    None,
                );
            } else {
                self.record_playback_progress(true);
                if let Some(pl) = &mut self.builtin_player {
                    pl.pause_keeping_proxy();
                }
            }
        } else if let Some(seek_to) = restart_seek {
            self.restart_builtin_keeping_proxy(ctx, seek_to, cur_speed, cur_quality, None);
            self.record_playback_progress(true);
        } else if let Some(sp) = restart_speed {
            self.player_speed = sp;
            self.restart_builtin_keeping_proxy(
                ctx,
                if is_live { 0.0 } else { pos },
                sp,
                cur_quality,
                None,
            );
        } else if let Some(q) = restart_quality {
            self.state.settings.video_quality = q;
            self.dirty_save = true;
            self.restart_builtin_keeping_proxy(
                ctx,
                if is_live { 0.0 } else { pos },
                cur_speed,
                q,
                None,
            );
        }
    }

    // =====================================================================
    // REUSABLE POSTER CARDS & LIQUID GLASS FLOATING BOTTOM CAPSULE
    // =====================================================================
    fn render_media_grid(&mut self, ui: &mut egui::Ui, items: &[MediaItem]) {
        let card_w = 158.0_f32;
        let spacing = 14.0_f32;
        let avail = ui.available_width();
        let cols = ((avail + spacing) / (card_w + spacing)).floor().max(2.0) as usize;
        let actual_w = ((avail - spacing * (cols as f32 - 1.0)) / cols as f32).max(125.0);
        let poster_h = actual_w * 1.40;

        for row in items.chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(spacing, spacing);
                for item in row {
                    if self.render_poster_card(ui, item, actual_w, poster_h) {
                        self.open_detail(item.clone());
                    }
                }
            });
            ui.add_space(16.0);
        }
    }

    /// Exact APK match to app/src/main/res/layout/home_result_grid.xml:
    /// 14dp rounded poster, dark bottom title_shadow gradient with bold title INSIDE poster,
    /// top-left purple type/LIVE badge, top-right IMDb-gold rating badge, optical glass rim on hover.
    fn render_poster_card(&mut self, ui: &mut egui::Ui, item: &MediaItem, w: f32, poster_h: f32) -> bool {
        let pal = self.palette;
        let (alloc_rect, resp) = ui.allocate_exact_size(Vec2::new(w, poster_h), Sense::click());
        // Viewport cull off-screen cards so hundreds of hidden Home rows never decode images,
        // lock animation state, or draw scrim meshes every frame.
        if !ui.is_rect_visible(alloc_rect.expand(48.0)) {
            return false;
        }
        let hover_t = ui.ctx().animate_bool_with_time(resp.id.with("hover_anim"), resp.hovered(), 0.16);
        let hover_e = ease_out_cubic(hover_t);
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        // Subtle GPU-light hover lift & expand while layout slot (`alloc_rect`) stays rock solid!
        let poster_rect = alloc_rect
            .expand(hover_e * 2.5)
            .translate(Vec2::new(0.0, -hover_e * 2.5));

        // Rounded 14dp poster surface (matching home_result_grid.xml) with true corner clipping,
        // elevation shadow on hover, aspect-fill cover crop, shimmer placeholder, and 180ms fade-in!
        let card_r = CornerRadius::same(14);
        if hover_e > 0.01 {
            ui.painter().rect_filled(
                poster_rect.translate(Vec2::new(0.0, 6.0)),
                card_r,
                Color32::from_rgba_unmultiplied(0, 0, 0, (115.0 * hover_e).round() as u8),
            );
        }
        ui.painter().rect_filled(poster_rect, card_r, pal.surface);
        if !self.state.settings.prefer_low_ram_cards {
            if let Some(url) = item.poster_url.as_deref() {
                if let Some((tex, fade)) = self.images.get_or_fetch_with_alpha(url, &self.pool) {
                    let uv = cover_uv(tex, poster_rect);
                    let a = (255.0 * fade).round() as u8;
                    egui::Image::new(tex)
                        .uv(uv)
                        .corner_radius(card_r)
                        .tint(Color32::from_rgba_unmultiplied(255, 255, 255, a))
                        .paint_at(ui, poster_rect);
                    if fade < 0.999 {
                        ui.ctx().request_repaint();
                    }
                } else if self.images.is_loading(url) {
                    let t = ui.input(|i| i.time) as f32;
                    let pulse = 0.5 + 0.5 * (t * 3.0 + poster_rect.min.x * 0.015).sin();
                    let shim = pal.surface.lerp_to_gamma(pal.elevated, pulse * 0.85);
                    ui.painter().rect_filled(poster_rect, card_r, shim);
                    ui.ctx().request_repaint_after(Duration::from_millis(120));
                } else {
                    draw_icon(ui.painter(), poster_rect.center(), 28.0, if item.kind == MediaKind::Live { Icon::Tv } else { Icon::Film }, pal.muted.gamma_multiply(0.5), false);
                }
            } else {
                draw_icon(ui.painter(), poster_rect.center(), 28.0, if item.kind == MediaKind::Live { Icon::Tv } else { Icon::Film }, pal.muted.gamma_multiply(0.5), false);
            }
        } else {
            draw_icon(ui.painter(), poster_rect.center(), 28.0, Icon::Film, pal.muted.gamma_multiply(0.6), false);
        }

        let painter = ui.painter();

        // Rounded-bottom title_shadow scrim + centered bold title inside poster (exact APK style!)
        let scrim_h = (poster_h * 0.34).clamp(52.0, 76.0);
        let scrim_rect = Rect::from_min_max(
            Pos2::new(poster_rect.min.x, poster_rect.max.y - scrim_h),
            poster_rect.max,
        );
        draw_rounded_bottom_scrim(painter, scrim_rect, 14, 228);
        let max_chars = ((w / 7.2) as usize).clamp(14, 28);
        let (clean_t, _) = clean_display_title(&item.title);
        painter.text(
            Pos2::new(poster_rect.center().x, poster_rect.max.y - 16.0),
            Align2::CENTER_CENTER,
            truncate_chars(&clean_t, max_chars),
            FontId::new(11.8, FontFamily::Name("bold".into())),
            Color32::WHITE,
        );
        let meta_sub = match &item.year {
            Some(y) => format!("{y} • {}", item.source),
            None => item.source.clone(),
        };
        painter.text(
            Pos2::new(poster_rect.center().x, poster_rect.max.y - 4.5),
            Align2::CENTER_BOTTOM,
            truncate_chars(&meta_sub, max_chars + 4),
            FontId::new(9.2, FontFamily::Proportional),
            Color32::from_rgba_unmultiplied(255, 255, 255, 178),
        );

        // Top-left type / LIVE badge using exact APK colors + smart kind inference
        let eff_kind = infer_media_kind(
            item.kind,
            &item.title,
            item.genres.first().map(String::as_str).unwrap_or(""),
            &item.source,
        );
        let (tl_label, tl_bg) = if eff_kind == MediaKind::Live {
            ("LIVE", APK_ONGOING_RED)
        } else if eff_kind == MediaKind::Anime {
            ("ANIME", APK_TYPE_PURPLE)
        } else if eff_kind == MediaKind::Series {
            ("SERIES", APK_TYPE_PURPLE)
        } else {
            ("MOVIE", Color32::from_rgba_unmultiplied(0, 0, 0, 175))
        };
        let tl_w = (tl_label.chars().count() as f32 * 5.8 + 14.0).max(38.0);
        let b_rect = Rect::from_min_size(poster_rect.min + Vec2::new(7.0, 7.0), Vec2::new(tl_w, 18.0));
        painter.rect_filled(b_rect, CornerRadius::same(6), tl_bg);
        painter.text(
            b_rect.center(),
            Align2::CENTER_CENTER,
            tl_label,
            FontId::new(8.5, FontFamily::Name("bold".into())),
            Color32::WHITE,
        );

        // Top-right IMDb-gold rating badge (bg_imdb_badge.xml style, auto-sized to prevent clipping)
        if let Some(r) = &item.rating {
            let r_w = (r.chars().count() as f32 * 5.6 + 22.0).clamp(38.0, 62.0);
            let r_rect = Rect::from_min_size(
                Pos2::new(poster_rect.max.x - r_w - 7.0, poster_rect.min.y + 7.0),
                Vec2::new(r_w, 18.0),
            );
            painter.rect_filled(r_rect, CornerRadius::same(5), APK_IMDB_GOLD);
            draw_icon(
                painter,
                Pos2::new(r_rect.min.x + 9.0, r_rect.center().y),
                9.0,
                Icon::Star,
                Color32::BLACK,
                true,
            );
            painter.text(
                Pos2::new(r_rect.min.x + 17.0, r_rect.center().y),
                Align2::LEFT_CENTER,
                r,
                FontId::new(9.0, FontFamily::Name("bold".into())),
                Color32::BLACK,
            );
        }

        // Bottom continue-watching progress bar & remaining badge when resumable!
        if let Some(prog) = self.state.playback_progress.get(&item.id).filter(|p| p.is_resumable()) {
            if let Some(frac) = prog.fraction() {
                let pb_bg = Rect::from_min_max(
                    Pos2::new(poster_rect.min.x + 10.0, poster_rect.max.y - 4.0),
                    Pos2::new(poster_rect.max.x - 10.0, poster_rect.max.y - 1.5),
                );
                painter.rect_filled(pb_bg, CornerRadius::same(99), Color32::from_rgba_unmultiplied(0, 0, 0, 175));
                painter.rect_filled(
                    Rect::from_min_size(pb_bg.min, Vec2::new(pb_bg.width() * frac.clamp(0.03, 1.0), pb_bg.height())),
                    CornerRadius::same(99),
                    pal.accent,
                );
            }
            let badge_txt = match (&prog.episode_label, prog.remaining_label()) {
                (Some(ep), Some(rem)) => format!("{ep} • {rem}"),
                (Some(ep), None) => format!("Resume {ep}"),
                (None, Some(rem)) => rem,
                (None, None) => format!("Resume {}", format_player_time(prog.position_secs)),
            };
            let bw = (badge_txt.chars().count() as f32 * 5.2 + 12.0).clamp(48.0, w - 14.0);
            let br = Rect::from_min_size(
                Pos2::new(poster_rect.min.x + 7.0, poster_rect.min.y + 28.0),
                Vec2::new(bw, 16.0),
            );
            painter.rect_filled(br, CornerRadius::same(5), pal.accent.gamma_multiply(0.90));
            painter.text(
                br.center(),
                Align2::CENTER_CENTER,
                truncate_chars(&badge_txt, 20),
                FontId::new(8.2, FontFamily::Name("bold".into())),
                Color32::WHITE,
            );
        }

        // Optical glass border rim + smoothly animated hover play orb
        if hover_e > 0.01 {
            let orb_r = 20.0 + 4.0 * hover_e;
            painter.rect_filled(
                poster_rect,
                card_r,
                Color32::from_rgba_unmultiplied(0, 0, 0, (46.0 * hover_e).round() as u8),
            );
            painter.circle_filled(
                poster_rect.center(),
                orb_r,
                Color32::from_rgba_unmultiplied(0, 0, 0, (162.0 * hover_e).round() as u8),
            );
            painter.circle_stroke(
                poster_rect.center(),
                orb_r,
                Stroke::new(1.3, Color32::from_rgba_unmultiplied(255, 255, 255, (235.0 * hover_e).round() as u8)),
            );
            draw_icon(
                painter,
                poster_rect.center() + Vec2::new(2.0, 0.0),
                15.0 + 4.0 * hover_e,
                Icon::Play,
                Color32::from_rgba_unmultiplied(255, 255, 255, (255.0 * hover_e).round() as u8),
                true,
            );
            let stroke_col = pal.card_outer_rim.lerp_to_gamma(Color32::WHITE, hover_e);
            painter.rect_stroke(poster_rect, CornerRadius::same(14), Stroke::new(0.85 + 1.15 * hover_e, stroke_col), StrokeKind::Inside);
        } else {
            painter.rect_stroke(poster_rect.shrink(1.0), CornerRadius::same(13), Stroke::new(0.9, pal.card_inner_rim), StrokeKind::Inside);
            painter.rect_stroke(poster_rect, CornerRadius::same(14), Stroke::new(0.85, pal.card_outer_rim), StrokeKind::Inside);
        }

        resp.clicked()
    }

    /// Exact match to Android MainNavGlassBar.kt:
    /// 54px bottom scroll-edge fade + 64px optical double-rim capsule + smoothly sliding smoked oval.
    fn render_floating_glass_nav(&mut self, ctx: &Context) {
        let pal = self.palette;
        let win_rect = ctx.content_rect();
        let capsule_w = 460.0_f32.min(win_rect.width() - 28.0);
        let capsule_h = 64.0_f32;

        // Soft 54px bottom scroll-edge fade underneath floating capsule
        Area::new(Id::unique("liquid_glass_bottom_fade"))
            .fixed_pos(Pos2::new(win_rect.min.x, win_rect.max.y - 68.0))
            .order(Order::Middle)
            .interactable(false)
            .show(ctx, |ui| {
                let (fade_rect, _) = ui.allocate_exact_size(Vec2::new(win_rect.width(), 68.0), Sense::hover());
                draw_vertical_gradient(
                    ui.painter(),
                    fade_rect,
                    Color32::TRANSPARENT,
                    Color32::from_rgba_unmultiplied(pal.bg.r(), pal.bg.g(), pal.bg.b(), 196),
                );
            });

        let selected_idx = match self.tab {
            NavTab::Home => 0usize,
            NavTab::Search => 1,
            NavTab::Library => 2,
            NavTab::Downloads => 3,
            NavTab::Settings => 4,
        };
        let target_pos = selected_idx as f32;
        let diff = target_pos - self.nav_indicator_pos;
        if diff.abs() > 0.002 || self.nav_indicator_vel.abs() > 0.01 {
            // Frame-rate independent damped spring (crisp subtle overshoot matching iOS Liquid Glass tabs)
            let dt = self.last_anim_dt;
            let stiffness = 300.0_f32;
            let damping = 26.0_f32;
            let accel = diff * stiffness - self.nav_indicator_vel * damping;
            self.nav_indicator_vel += accel * dt;
            self.nav_indicator_pos += self.nav_indicator_vel * dt;
            ctx.request_repaint();
        } else {
            self.nav_indicator_pos = target_pos;
            self.nav_indicator_vel = 0.0;
        }

        Area::new(Id::unique("liquid_glass_bottom_nav"))
            .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -12.0))
            .order(Order::Foreground)
            .show(ctx, |ui| {
                let (outer_rect, _) = ui.allocate_exact_size(Vec2::new(capsule_w, capsule_h), Sense::hover());
                let painter = ui.painter();

                // Soft elevation shadow matching shadow(22.dp)
                painter.rect_filled(
                    outer_rect.translate(Vec2::new(0.0, 6.0)),
                    CornerRadius::same(99),
                    Color32::from_rgba_unmultiplied(0, 0, 0, if pal.is_light { 36 } else { 128 }),
                );

                // 3-layer optical crystal glass capsule
                draw_optical_glass_rect(painter, outer_rect, CornerRadius::same(99), pal, false);

                let tabs = [
                    (NavTab::Home, Icon::Home, "Home"),
                    (NavTab::Search, Icon::Search, "Search"),
                    (NavTab::Library, Icon::Library, "Library"),
                    (NavTab::Downloads, Icon::Downloads, "Downloads"),
                    (NavTab::Settings, Icon::Settings, "Settings"),
                ];
                let pad_x = 5.0;
                let slot_w = (outer_rect.width() - pad_x * 2.0) / tabs.len() as f32;

                // Animated sliding smoked active oval (spring feel matching animateDpAsState)
                let pill_rect = Rect::from_min_size(
                    Pos2::new(
                        outer_rect.min.x + pad_x + self.nav_indicator_pos * slot_w,
                        outer_rect.min.y + 5.0,
                    ),
                    Vec2::new(slot_w, capsule_h - 10.0),
                );
                painter.rect_filled(pill_rect, CornerRadius::same(99), pal.glass_active_pill);
                painter.rect_stroke(
                    pill_rect,
                    CornerRadius::same(99),
                    Stroke::new(0.75, pal.glass_outer_rim.gamma_multiply(0.55)),
                    StrokeKind::Inside,
                );

                for (i, (t, icon, label)) in tabs.into_iter().enumerate() {
                    let active = self.tab == t;
                    let slot = Rect::from_min_size(
                        Pos2::new(outer_rect.min.x + pad_x + i as f32 * slot_w, outer_rect.min.y + 5.0),
                        Vec2::new(slot_w, capsule_h - 10.0),
                    );
                    let resp = ui.interact(slot, Id::unique(format!("nav_tab_{label}")), Sense::click());
                    let tab_hover = ctx.animate_bool_with_time(
                        Id::unique(format!("nav_tab_hover_{label}")),
                        resp.hovered() && !active,
                        0.14,
                    );
                    if resp.hovered() && !active {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if tab_hover > 0.01 {
                        painter.rect_filled(
                            slot,
                            CornerRadius::same(99),
                            Color32::from_rgba_unmultiplied(255, 255, 255, (20.0 * tab_hover).round() as u8),
                        );
                    }
                    let fg = if active {
                        if pal.is_light { Color32::BLACK } else { Color32::WHITE }
                    } else if pal.is_light {
                        Color32::from_rgb(72, 72, 74)
                    } else {
                        Color32::from_rgba_unmultiplied(255, 255, 255, 205)
                    };
                    draw_icon(painter, Pos2::new(slot.center().x, slot.min.y + 19.0), 19.0, icon, fg, active);
                    painter.text(
                        Pos2::new(slot.center().x, slot.max.y - 11.5),
                        Align2::CENTER_CENTER,
                        label,
                        FontId::new(10.5, FontFamily::Name(if active { "bold" } else { "medium" }.into())),
                        fg,
                    );
                    if resp.clicked() {
                        self.tab = t;
                        if t == NavTab::Settings {
                            self.settings_page = SettingsPage::Root;
                        }
                        self.detail = None;
                    }
                }
            });
    }

    fn render_source_picker_modal(&mut self, ctx: &Context) {
        if !self.show_source_picker {
            return;
        }
        let pal = self.palette;
        let mut open = true;
        egui::Window::new("Select Source / Extension")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(380.0)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .frame(
                Frame::new()
                    .fill(pal.surface)
                    .stroke(Stroke::new(1.0, pal.border))
                    .corner_radius(CornerRadius::same(22))
                    .inner_margin(Margin::same(18)),
            )
            .show(ctx, |ui| {
                ui.label(RichText::new("Switch active CloudStream provider (auto-sorted fastest first):").size(12.0).color(pal.muted));
                ui.add_space(8.0);
                let mut rows: Vec<(Option<String>, String, String, Option<(String, Color32)>)> = vec![(
                    None,
                    "All CloudStream Providers".to_string(),
                    "HOME".to_string(),
                    None,
                )];
                for p in self.sorted_providers() {
                    let speed = self.provider_speed_badge(&p.name);
                    rows.push((Some(p.name.clone()), p.name, p.lang.to_uppercase(), speed));
                }
                for (opt, label, badge, speed_opt) in rows {
                    let active = self.home_cs3_filter == opt;
                    Frame::new()
                        .fill(if active { pal.elevated } else { pal.card })
                        .stroke(Stroke::new(0.85, if active { pal.accent } else { pal.border }))
                        .corner_radius(CornerRadius::same(14))
                        .inner_margin(Margin::symmetric(12, 9))
                        .show(ui, |ui| {
                            let r = ui
                                .horizontal(|ui| {
                                    ui.label(bold_text(label, 13.0, pal.text));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        pill_badge(
                                            ui,
                                            &badge,
                                            pal.accent.gamma_multiply(0.18),
                                            pal.accent,
                                        );
                                        if let Some((sp_lbl, sp_col)) = speed_opt {
                                            pill_badge(
                                                ui,
                                                &sp_lbl,
                                                sp_col.gamma_multiply(0.18),
                                                sp_col,
                                            );
                                        }
                                    });
                                })
                                .response
                                .interact(Sense::click());
                            if r.clicked() {
                                self.home_cs3_filter = opt.clone();
                                self.tab = NavTab::Home;
                                if let Some(p) = opt {
                                    if !self.cs3_home_rows.contains_key(&p) {
                                        self.load_home_for_provider(p);
                                    }
                                }
                                self.show_source_picker = false;
                            }
                        });
                    ui.add_space(5.0);
                }
                if self.cs3_providers.is_empty() {
                    ui.label(
                        RichText::new("No CloudStream providers loaded yet. Open Extensions below to install or load .cs3 plugins.")
                            .size(11.5)
                            .color(pal.muted),
                    );
                }
                ui.add_space(8.0);
                if glass_pill_btn(
                    ui,
                    &format!("Manage CloudStream Extensions ({} Installed)", self.state.installed_plugins.len()),
                    Some(Icon::Extensions),
                    pal,
                    true,
                ) {
                    self.show_source_picker = false;
                    self.tab = NavTab::Settings;
                    self.settings_page = SettingsPage::Extensions;
                    self.ext_tab = ExtTab::Installed;
                }
            });
        if !open {
            self.show_source_picker = false;
        }
    }

    /// Exact APK parity to ui/home/HomeGuideDialog.kt (5-step Liquid Glass walkthrough).
    fn render_home_guide_modal(&mut self, ctx: &Context) {
        let modal_t = ease_out_cubic(ctx.animate_bool_with_time(
            Id::unique("home_guide_modal_anim"),
            self.show_guide_modal,
            0.22,
        ));
        if !self.show_guide_modal && modal_t <= 0.01 {
            return;
        }
        let pal = self.palette;
        let win_rect = ctx.content_rect();
        let steps: [(Icon, &str, &str, &str, &str, Color32, bool); 5] = [
            (
                Icon::Bolt,
                "Welcome",
                "Welcome to Stream Any",
                "Everything is styled in a pure Liquid Glass interface matching the phone app. Use the floating bottom bar to jump between Home, Search, Library, Downloads, and Settings.",
                "You can click Skip anytime to start watching right away.",
                Color32::from_rgb(0x00, 0x91, 0xFF),
                true,
            ),
            (
                Icon::Extensions,
                "Providers",
                "Megix Repo Pre-installed",
                "CloudStream .cs3 plugins run via the bundled native JVM runtime. Click the Source button on Home to switch providers anytime.",
                "Browse or manage 30+ built-in repositories under Settings → Extensions.",
                Color32::from_rgb(0x34, 0xC7, 0x59),
                false,
            ),
            (
                Icon::Search,
                "Discover",
                "Search & Explore Titles",
                "Search movies, series, and anime across all loaded CloudStream providers. Open any title for synopsis, ratings, episodes, and multi-server playback.",
                "Use Search Other Providers if a source returns zero links.",
                Color32::from_rgb(0x38, 0xBD, 0xF8),
                false,
            ),
            (
                Icon::Downloads,
                "Offline",
                "Library & Downloads",
                "Track Watching, Plan to Watch, Completed, and Favorites in Library. Auto-Switch Failed Servers keeps playback resilient across all returned mirrors.",
                "Pick Auto, 4K, 1440p, 1080p, 720p, 480p, 360p, or 240p inside the player.",
                Color32::from_rgb(0xA8, 0x55, 0xF7),
                false,
            ),
            (
                Icon::Palette,
                "Personalize",
                "Profiles, Themes & Updates",
                "Customize your Liquid Glass profile theme (AMOLED, Pure Dark, Light, Dracula, Silent Blue, Lavender Dreams) and accent color anytime.",
                "Replay this walkthrough anytime from Settings → Updates → Home Screen Guide.",
                Color32::from_rgb(0xFF, 0x9F, 0x0A),
                false,
            ),
        ];

        let cur = self.guide_step.min(steps.len() - 1);
        let (icon, badge, title, desc, tip, accent, is_brand) = steps[cur];
        let is_last = cur == steps.len() - 1;
        let mut finish = false;

        Area::new(Id::unique("home_guide_backdrop"))
            .fixed_pos(win_rect.min)
            .order(Order::Foreground)
            .interactable(self.show_guide_modal)
            .show(ctx, |ui| {
                let (bg_r, _) = ui.allocate_exact_size(win_rect.size(), Sense::click());
                ui.painter().rect_filled(bg_r, CornerRadius::ZERO, Color32::from_rgba_unmultiplied(0, 0, 0, (152.0 * modal_t).round() as u8));
            });

        Area::new(Id::unique("home_guide_card"))
            .anchor(Align2::CENTER_CENTER, Vec2::new(0.0, (1.0 - modal_t) * 18.0))
            .order(Order::Foreground)
            .interactable(self.show_guide_modal)
            .show(ctx, |ui| {
                ui.multiply_opacity(modal_t);
                let w = 420.0_f32.min(win_rect.width() - 40.0);
                let frame = Frame::new()
                    .fill(pal.surface)
                    .stroke(Stroke::new(1.0, pal.glass_outer_rim.gamma_multiply(0.55)))
                    .corner_radius(CornerRadius::same(28))
                    .inner_margin(Margin::symmetric(24, 22))
                    .shadow(Shadow {
                        offset: [0, 14],
                        blur: 36,
                        spread: 0,
                        color: Color32::from_rgba_unmultiplied(0, 0, 0, 165),
                    });
                frame.show(ui, |ui| {
                    ui.set_width(w - 48.0);
                    // Top accent glow band
                    let top_r = Rect::from_min_size(ui.max_rect().min - Vec2::new(24.0, 22.0), Vec2::new(w, 120.0));
                    draw_vertical_gradient(ui.painter(), top_r, accent.gamma_multiply(if pal.is_light { 0.14 } else { 0.22 }), Color32::TRANSPARENT);

                    // Header: step badge + Support + Skip pill
                    ui.horizontal(|ui| {
                        pill_badge(ui, &format!("{} / {} • {badge}", cur + 1, steps.len()), accent.gamma_multiply(0.20), accent);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            if glass_pill_btn(ui, "Skip", None, pal, false) {
                                finish = true;
                            }
                            if glass_pill_btn(ui, "Support", Some(Icon::Heart), pal, false) {
                                self.show_guide_modal = false;
                                self.show_support = true;
                            }
                        });
                    });

                    ui.add_space(20.0);
                    ui.vertical_centered(|ui| {
                        let (orb_r, _) = ui.allocate_exact_size(Vec2::splat(76.0), Sense::hover());
                        ui.painter().circle_filled(orb_r.center(), 38.0, accent.gamma_multiply(if pal.is_light { 0.14 } else { 0.22 }));
                        ui.painter().circle_stroke(orb_r.center(), 38.0, Stroke::new(1.1, accent.gamma_multiply(0.55)));
                        if is_brand {
                            if let Some(logo) = &self.app_logo {
                                ui.painter().image(logo.id(), orb_r.shrink(14.0), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                            } else {
                                draw_icon(ui.painter(), orb_r.center(), 32.0, icon, accent, true);
                            }
                        } else {
                            draw_icon(ui.painter(), orb_r.center(), 32.0, icon, accent, true);
                        }

                        ui.add_space(16.0);
                        ui.label(bold_text(title, 20.0, pal.text));
                        ui.add_space(8.0);
                        ui.label(RichText::new(desc).size(13.0).color(pal.muted));
                        ui.add_space(14.0);

                        Frame::new()
                            .fill(Color32::from_rgba_unmultiplied(255, 255, 255, if pal.is_light { 120 } else { 18 }))
                            .stroke(Stroke::new(0.7, accent.gamma_multiply(0.35)))
                            .corner_radius(CornerRadius::same(16))
                            .inner_margin(Margin::symmetric(14, 10))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(RichText::new(format!("Tip: {tip}")).size(12.0).color(pal.text.gamma_multiply(0.9)));
                            });

                        ui.add_space(18.0);
                        // Animated pill progress dots (matching HomeGuideDialog.kt)
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 7.0;
                            let total_w = 26.0 + (steps.len() - 1) as f32 * (8.0 + 7.0);
                            ui.add_space(((ui.available_width() - total_w) * 0.5).max(0.0));
                            for (idx, st) in steps.iter().enumerate() {
                                let active = idx == cur;
                                let dw = if active { 26.0 } else { 8.0 };
                                let (dr, dr_resp) = ui.allocate_exact_size(Vec2::new(dw, 8.0), Sense::click());
                                let col = if active { st.5 } else { pal.muted.gamma_multiply(0.35) };
                                ui.painter().rect_filled(dr, CornerRadius::same(99), col);
                                if dr_resp.clicked() {
                                    self.guide_step = idx;
                                }
                            }
                        });

                        ui.add_space(18.0);
                        let btn_w = (ui.available_width() - 10.0) * 0.5;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            let back_lbl = if cur > 0 { "Back" } else { "Skip" };
                            let b_btn = Button::new(med_text(back_lbl, 13.0, pal.text))
                                .fill(pal.elevated)
                                .stroke(Stroke::new(0.8, pal.border))
                                .corner_radius(CornerRadius::same(99))
                                .min_size(Vec2::new(btn_w, 40.0));
                            if ui.add(b_btn).clicked() {
                                if cur > 0 {
                                    self.guide_step -= 1;
                                } else {
                                    finish = true;
                                }
                            }
                            let next_lbl = if is_last { "Get Started" } else { "Next" };
                            let n_btn = Button::new(bold_text(next_lbl, 13.0, Color32::BLACK))
                                .fill(Color32::WHITE)
                                .corner_radius(CornerRadius::same(99))
                                .min_size(Vec2::new(btn_w, 40.0));
                            if ui.add(n_btn).clicked() {
                                if is_last {
                                    finish = true;
                                } else {
                                    self.guide_step += 1;
                                }
                            }
                        });
                    });
                });
            });

        if finish {
            self.show_guide_modal = false;
            self.guide_step = 0;
            self.state.settings.show_guide_banner = false;
            self.dirty_save = true;
            if !self.state.settings.support_prompt_dismissed {
                self.show_support = true;
            }
        }
    }

    /// Exact APK parity to ui/support/SupportDialog.kt:
    /// radial glow, logo orb, tip chips (Any/₹50/₹100/₹250/₹500) updating QR dynamically,
    /// monospace UPI ID copy pill with green "Copied!", Maybe Later + White Pay via UPI CTA.
    fn render_support_modal(&mut self, ctx: &Context) {
        let modal_t = ease_out_cubic(ctx.animate_bool_with_time(
            Id::unique("support_modal_anim"),
            self.show_support,
            0.22,
        ));
        if !self.show_support && modal_t <= 0.01 {
            return;
        }
        let pal = self.palette;
        let win_rect = ctx.content_rect();
        let mut close_modal = false;

        Area::new(Id::unique("support_modal_backdrop"))
            .fixed_pos(win_rect.min)
            .order(Order::Foreground)
            .interactable(self.show_support)
            .show(ctx, |ui| {
                let (bg_r, bg_resp) = ui.allocate_exact_size(win_rect.size(), Sense::click());
                ui.painter().rect_filled(bg_r, CornerRadius::ZERO, Color32::from_rgba_unmultiplied(0, 0, 0, (152.0 * modal_t).round() as u8));
                if bg_resp.clicked() {
                    close_modal = true;
                }
            });

        let active_uri = match self.support_tip_amount {
            Some(amt) if amt > 0 => format!("{SUPPORT_UPI_URI}&am={amt}"),
            _ => SUPPORT_UPI_URI.to_string(),
        };
        let copied_recently = self
            .support_copied_at
            .map(|t| t.elapsed() < Duration::from_secs(3))
            .unwrap_or(false);

        Area::new(Id::unique("support_modal_card"))
            .anchor(Align2::CENTER_CENTER, Vec2::new(0.0, (1.0 - modal_t) * 18.0))
            .order(Order::Foreground)
            .interactable(self.show_support)
            .show(ctx, |ui| {
                ui.multiply_opacity(modal_t);
                let w = 400.0_f32.min(win_rect.width() - 36.0);
                Frame::new()
                    .fill(pal.surface)
                    .stroke(Stroke::new(1.0, pal.glass_outer_rim.gamma_multiply(0.58)))
                    .corner_radius(CornerRadius::same(28))
                    .inner_margin(Margin::symmetric(22, 22))
                    .shadow(Shadow {
                        offset: [0, 14],
                        blur: 36,
                        spread: 0,
                        color: Color32::from_rgba_unmultiplied(0, 0, 0, 165),
                    })
                    .show(ui, |ui| {
                        ui.set_width(w - 44.0);
                        let top_r = Rect::from_min_size(ui.max_rect().min - Vec2::new(22.0, 22.0), Vec2::new(w, 120.0));
                        draw_vertical_gradient(ui.painter(), top_r, pal.accent.gamma_multiply(if pal.is_light { 0.14 } else { 0.24 }), Color32::TRANSPARENT);

                        ui.vertical_centered(|ui| {
                            ui.horizontal(|ui| {
                                ui.add_space(((ui.available_width() - 230.0) * 0.5).max(0.0));
                                let (orb, _) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover());
                                ui.painter().circle_filled(orb.center(), 22.0, pal.accent.gamma_multiply(0.20));
                                ui.painter().circle_stroke(orb.center(), 22.0, Stroke::new(1.0, pal.glass_outer_rim.gamma_multiply(0.65)));
                                if let Some(logo) = &self.app_logo {
                                    ui.painter().image(logo.id(), orb.shrink(5.0), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                                } else {
                                    draw_icon(ui.painter(), orb.center(), 20.0, Icon::Heart, APK_SUPPORT_PINK, true);
                                }
                                ui.add_space(10.0);
                                ui.vertical(|ui| {
                                    ui.label(bold_text("Support Stream Any", 18.0, pal.text));
                                    ui.label(med_text("Stream Any • UPI Donate", 11.5, pal.accent));
                                });
                            });

                            ui.add_space(8.0);
                            ui.label(
                                RichText::new("If Stream Any helps you, a small UPI tip keeps development, servers & bug fixes alive. Every contribution truly matters — thank you!")
                                    .size(12.2)
                                    .color(pal.muted),
                            );
                            ui.add_space(12.0);

                            // Tip Amount Chips (matches SupportDialog.kt FlowRow)
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(7.0, 7.0);
                                for amt in [None, Some(50u32), Some(100), Some(250), Some(500)] {
                                    let lbl = match amt {
                                        None => "Any".to_string(),
                                        Some(v) => format!("₹{v}"),
                                    };
                                    let selected = self.support_tip_amount == amt;
                                    if glass_pill_btn(ui, &lbl, None, pal, selected) && !selected {
                                        self.support_tip_amount = amt;
                                        let next_uri = match amt {
                                            Some(v) => format!("{SUPPORT_UPI_URI}&am={v}"),
                                            None => SUPPORT_UPI_URI.to_string(),
                                        };
                                        self.qr_matrix = build_qr_matrix(&next_uri);
                                        self.support_copied_at = None;
                                    }
                                }
                            });

                            ui.add_space(14.0);
                            if let Some((dim, bits)) = &self.qr_matrix {
                                let cell = 4.6_f32;
                                let pad = 14.0_f32;
                                let total = (*dim as f32) * cell + pad * 2.0;
                                let (rect, _) = ui.allocate_exact_size(Vec2::splat(total), Sense::hover());
                                ui.painter().rect_filled(rect, CornerRadius::same(22), Color32::WHITE);
                                for y in 0..*dim {
                                    for x in 0..*dim {
                                        if bits[y * *dim + x] {
                                            let r = Rect::from_min_size(
                                                Pos2::new(rect.min.x + pad + x as f32 * cell, rect.min.y + pad + y as f32 * cell),
                                                Vec2::splat(cell + 0.35),
                                            );
                                            ui.painter().rect_filled(r, CornerRadius::ZERO, Color32::from_rgb(0x0A, 0x0F, 0x1E));
                                        }
                                    }
                                }
                            }
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new("Scan with PhonePe, GPay, Paytm, or any UPI app")
                                    .size(11.0)
                                    .color(pal.muted),
                            );
                            ui.add_space(10.0);

                            // Monospace UPI Copy Pill (matches SupportDialog.kt)
                            let copy_resp = Frame::new()
                                .fill(Color32::from_rgba_unmultiplied(255, 255, 255, if pal.is_light { 120 } else { 22 }))
                                .stroke(Stroke::new(0.85, pal.glass_outer_rim.gamma_multiply(0.40)))
                                .corner_radius(CornerRadius::same(99))
                                .inner_margin(Margin::symmetric(16, 10))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(SUPPORT_UPI_ID)
                                                .monospace()
                                                .strong()
                                                .size(13.5)
                                                .color(pal.text),
                                        );
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            let (lbl, col) = if copied_recently {
                                                ("Copied!", Color32::from_rgb(0x30, 0xD1, 0x58))
                                            } else {
                                                ("Copy", pal.accent)
                                            };
                                            ui.label(bold_text(lbl, 12.0, col));
                                        });
                                    });
                                })
                                .response
                                .interact(Sense::click());
                            if copy_resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if copy_resp.clicked() {
                                ui.ctx().copy_text(SUPPORT_UPI_ID.to_string());
                                self.support_copied_at = Some(Instant::now());
                                self.notify("Copied UPI ID to clipboard");
                            }

                            ui.add_space(14.0);
                            let btn_w = (ui.available_width() - 10.0) * 0.5;
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 10.0;
                                let later_btn = Button::new(med_text("Maybe Later", 12.5, pal.text))
                                    .fill(pal.elevated)
                                    .stroke(Stroke::new(0.8, pal.border))
                                    .corner_radius(CornerRadius::same(99))
                                    .min_size(Vec2::new(btn_w, 38.0));
                                if ui.add(later_btn).clicked() {
                                    close_modal = true;
                                }
                                let pay_btn = Button::new(bold_text("Pay via UPI", 12.5, Color32::BLACK))
                                    .fill(Color32::WHITE)
                                    .corner_radius(CornerRadius::same(99))
                                    .min_size(Vec2::new(btn_w, 38.0));
                                if ui.add(pay_btn).clicked() {
                                    let _ = open::that(&active_uri);
                                    self.notify("Opened UPI payment link");
                                }
                            });

                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                let mut dont_show = self.state.settings.support_prompt_dismissed;
                                if ui.checkbox(&mut dont_show, "Don't show automatically").changed() {
                                    self.state.settings.support_prompt_dismissed = dont_show;
                                    self.dirty_save = true;
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if glass_pill_btn(ui, "App Guide", Some(Icon::Info), pal, false) {
                                        close_modal = true;
                                        self.guide_step = 0;
                                        self.show_guide_modal = true;
                                    }
                                });
                            });
                        });
                    });
            });

        if close_modal {
            self.show_support = false;
        }
    }

    fn render_toast(&mut self, ctx: &Context) {
        let Some((msg, shown_at)) = self.toast.clone() else {
            return;
        };
        let elapsed = shown_at.elapsed().as_secs_f32();
        let total = 3.0_f32;
        if elapsed > total {
            self.toast = None;
            return;
        }
        let in_t = ease_out_cubic((elapsed / 0.22).clamp(0.0, 1.0));
        let out_t = ((total - elapsed) / 0.35).clamp(0.0, 1.0);
        let alpha = in_t.min(out_t);
        let slide_y = 38.0 + 24.0 * in_t - 10.0 * (1.0 - out_t);
        let pal = self.palette;
        Area::new(Id::unique("stream_any_toast"))
            .anchor(Align2::CENTER_TOP, Vec2::new(0.0, slide_y))
            .order(Order::Tooltip)
            .constrain(true)
            .show(ctx, |ui| {
                ui.multiply_opacity(alpha);
                Frame::new()
                    .fill(Color32::from_rgba_unmultiplied(pal.surface.r(), pal.surface.g(), pal.surface.b(), 238))
                    .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 42)))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(Margin::symmetric(18, 10))
                    .shadow(Shadow {
                        offset: [0, 6],
                        blur: 18,
                        spread: 0,
                        color: Color32::from_black_alpha(120),
                    })
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(med_text(msg, 12.5, pal.text))
                                .wrap_mode(egui::TextWrapMode::Extend),
                        );
                    });
            });
        if elapsed < 0.25 || elapsed > total - 0.40 {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
    }
}

impl eframe::App for StreamAnyApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.last_anim_dt = self
            .last_anim_time
            .map(|t| t.elapsed().as_secs_f32().clamp(0.001, 0.05))
            .unwrap_or(1.0 / 60.0);
        self.last_anim_time = Some(Instant::now());

        self.images.begin_frame();
        self.drain_events(&ctx);
        self.sync_theme(&ctx);
        self.sync_fullscreen_state(&ctx);

        // Trigger smooth entrance motion whenever user switches tabs or opens/closes Detail!
        let cur_detail_id = self.detail.as_ref().map(|d| d.item.id.clone());
        if self.tab != self.last_shown_tab || cur_detail_id != self.last_detail_id {
            self.last_shown_tab = self.tab;
            self.last_detail_id = cur_detail_id;
            self.page_enter_t = 0.0;
            self.scroll_to_top_active = false;
        }
        if self.page_enter_t < 1.0 {
            self.page_enter_t = (self.page_enter_t + self.last_anim_dt / 0.24).min(1.0);
            ctx.request_repaint();
        }
        let enter_ease = ease_out_cubic(self.page_enter_t);

        // Global F11 fullscreen toggle across all screens & player
        if ctx.input(|i| i.key_pressed(egui::Key::F11)) {
            let next = !self.player_fullscreen;
            self.set_fullscreen(&ctx, next);
        }

        if self.last_rss_poll.elapsed() > Duration::from_secs(2) {
            self.rss_bytes = process_rss_bytes();
            self.last_rss_poll = Instant::now();
        }

        let pal = self.palette;
        egui::CentralPanel::default()
            .frame(Frame::new().fill(pal.bg))
            .show(ui, |ui| {
                if self.builtin_player.is_some() {
                    self.render_builtin_player(ui, &ctx);
                } else if self.detail.is_some() {
                    let out = ScrollArea::vertical().id_salt("detail_scroll").show(ui, |ui| {
                        ui.multiply_opacity(0.55 + 0.45 * enter_ease);
                        self.render_detail_page(ui, &ctx);
                        ui.add_space(92.0);
                    });
                    self.detail_scroll_y = out.state.clamped_offset().y;
                } else {
                    let mut sa = ScrollArea::vertical().id_salt("main_content_scroll");
                    if self.scroll_to_top_active {
                        if ctx.input(|i| i.smooth_scroll_delta.y.abs() > 1.0) {
                            self.scroll_to_top_active = false;
                        } else {
                            let next_y = self.main_scroll_y * (1.0 - (self.last_anim_dt * 12.0).min(0.85));
                            if next_y < 1.5 {
                                sa = sa.vertical_scroll_offset(0.0);
                                self.scroll_to_top_active = false;
                            } else {
                                sa = sa.vertical_scroll_offset(next_y);
                                ctx.request_repaint();
                            }
                        }
                    }
                    let out = sa.show(ui, |ui| {
                        ui.multiply_opacity(0.55 + 0.45 * enter_ease);
                        if self.tab != NavTab::Home && enter_ease < 0.999 {
                            ui.add_space((1.0 - enter_ease) * 12.0);
                        }
                        match self.tab {
                            NavTab::Home => self.render_home(ui, &ctx),
                            NavTab::Search => self.render_search(ui),
                            NavTab::Library => self.render_library(ui),
                            NavTab::Downloads => self.render_downloads(ui, &ctx),
                            NavTab::Settings => self.render_settings(ui),
                        }
                        ui.add_space(132.0);
                    });
                    self.main_scroll_y = out.state.clamped_offset().y;
                }
            });

        if self.builtin_player.is_none() {
            self.render_library_floating_tabs(&ctx);
            self.render_home_source_fab(&ctx);
            self.render_floating_glass_nav(&ctx);
        }
        self.render_source_picker_modal(&ctx);
        self.render_support_modal(&ctx);
        self.render_home_guide_modal(&ctx);
        self.render_toast(&ctx);

        if self.home_cache_dirty && self.home_last_cache_save.elapsed() >= Duration::from_secs(2) {
            self.flush_home_cache();
        }
        if self.dirty_save {
            if let Ok(bytes) = serde_json::to_vec(&self.state) {
                save_state_bytes_async(bytes);
            }
            self.dirty_save = false;
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.record_playback_progress(true);
        if let Some(mut pl) = self.builtin_player.take() {
            pl.stop();
        }
        if self.home_cache_dirty {
            self.flush_home_cache();
        }
        let _ = save_state(&self.state);
    }
}

fn ease_out_cubic(t: f32) -> f32 {
    let x = 1.0 - t.clamp(0.0, 1.0);
    1.0 - x * x * x
}

/// Renders the exact 3-layer optical Liquid Glass recipe from liquid_glass_*.xml:
/// 1) translucent fill  2) dark inner refraction stroke  3) vertical dome sheen + crisp outer rim.
fn draw_optical_glass_rect(
    painter: &egui::Painter,
    rect: Rect,
    radius: CornerRadius,
    pal: Palette,
    clear: bool,
) {
    let fill = if clear { pal.glass_clear_fill } else { pal.glass_fill };
    painter.rect_filled(rect, radius, fill);
    draw_vertical_gradient(
        painter,
        Rect::from_min_size(rect.min, Vec2::new(rect.width(), rect.height() * 0.45)),
        pal.glass_sheen_top.gamma_multiply(if clear { 0.85 } else { 0.65 }),
        Color32::TRANSPARENT,
    );
    draw_vertical_gradient(
        painter,
        Rect::from_min_max(
            Pos2::new(rect.min.x + 8.0, rect.max.y - (rect.height() * 0.25).min(14.0)),
            Pos2::new(rect.max.x - 8.0, rect.max.y - 1.0),
        ),
        Color32::TRANSPARENT,
        pal.glass_sheen_bot.gamma_multiply(0.65),
    );
    painter.rect_stroke(
        rect.shrink(1.5),
        radius,
        Stroke::new(1.6, pal.glass_inner_rim),
        StrokeKind::Inside,
    );
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.05, pal.glass_outer_rim),
        StrokeKind::Inside,
    );
}

fn glass_header_frame(pal: Palette, margin: Margin) -> Frame {
    Frame::new()
        .fill(pal.bg)
        .stroke(Stroke::new(0.75, pal.hairline))
        .inner_margin(margin)
}

fn glass_capsule_frame(pal: Palette, margin: Margin) -> Frame {
    Frame::new()
        .fill(pal.glass_fill)
        .stroke(Stroke::new(1.05, pal.glass_outer_rim.gamma_multiply(0.88)))
        .corner_radius(CornerRadius::same(99))
        .inner_margin(margin)
}

fn glass_dropdown_pill_btn(
    ui: &mut egui::Ui,
    label: &str,
    pal: Palette,
    active: bool,
) -> bool {
    let fg = if active { Color32::WHITE } else { pal.text };
    let fill = if active { pal.accent } else { pal.card };
    let border = if active { pal.accent } else { pal.border };
    let galley = ui.painter().layout_no_wrap(label.into(), FontId::new(12.5, FontFamily::Name("medium".into())), fg);
    let w = galley.size().x + 38.0;
    let h = 34.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let bg = if resp.hovered() && !active { pal.elevated } else { fill };
    ui.painter().rect_filled(rect, CornerRadius::same(99), bg);
    ui.painter().rect_stroke(rect, CornerRadius::same(99), Stroke::new(0.85, border), StrokeKind::Inside);
    ui.painter().text(
        Pos2::new(rect.min.x + 14.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::new(12.5, FontFamily::Name("medium".into())),
        fg,
    );
    // Crisp vector downward chevron (zero tofu glyph!)
    let cx = rect.max.x - 14.0;
    let cy = rect.center().y;
    ui.painter().line_segment([Pos2::new(cx - 4.0, cy - 1.5), Pos2::new(cx, cy + 2.5)], Stroke::new(1.5, fg));
    ui.painter().line_segment([Pos2::new(cx, cy + 2.5), Pos2::new(cx + 4.0, cy - 1.5)], Stroke::new(1.5, fg));
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

fn format_player_time(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    let h = s / 3600;
    let m = (s % 3600) / 60;
    let sec = s % 60;
    if h > 0 {
        format!("{h}:{m:02}:{sec:02}")
    } else {
        format!("{m:02}:{sec:02}")
    }
}

fn glass_pill_btn(
    ui: &mut egui::Ui,
    label: &str,
    icon: Option<Icon>,
    pal: Palette,
    active: bool,
) -> bool {
    glass_pill_btn_resp(ui, label, icon, pal, active).clicked()
}

fn glass_pill_btn_resp(
    ui: &mut egui::Ui,
    label: &str,
    icon: Option<Icon>,
    pal: Palette,
    active: bool,
) -> egui::Response {
    let fg = if active {
        Color32::WHITE
    } else {
        pal.text
    };
    let fill = if active { pal.accent } else { pal.card };
    let border = if active { pal.accent } else { pal.border };
    let padding_left = if icon.is_some() { 26.0 } else { 14.0 };
    let text = med_text(label, 12.5, fg);
    let galley = ui.painter().layout_no_wrap(label.into(), FontId::new(12.5, FontFamily::Name("medium".into())), fg);
    let w = galley.size().x + padding_left + 14.0;
    let h = 34.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let bg = if resp.hovered() && !active { pal.elevated } else { fill };
    ui.painter().rect_filled(rect, CornerRadius::same(99), bg);
    ui.painter().rect_stroke(rect, CornerRadius::same(99), Stroke::new(0.85, border), StrokeKind::Inside);
    if let Some(ic) = icon {
        draw_icon(ui.painter(), Pos2::new(rect.min.x + 14.0, rect.center().y), 14.0, ic, fg, active);
        ui.painter().text(
            Pos2::new(rect.min.x + 26.0, rect.center().y),
            Align2::LEFT_CENTER,
            text.text(),
            FontId::new(12.5, FontFamily::Name("medium".into())),
            fg,
        );
    } else {
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            text.text(),
            FontId::new(12.5, FontFamily::Name("medium".into())),
            fg,
        );
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn glass_circle_icon_btn(
    ui: &mut egui::Ui,
    icon: Icon,
    size: f32,
    pal: Palette,
    active: bool,
) -> bool {
    glass_circle_icon_btn_resp(ui, icon, size, pal, active).clicked()
}

fn glass_circle_icon_btn_resp(
    ui: &mut egui::Ui,
    icon: Icon,
    size: f32,
    pal: Palette,
    active: bool,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let fill = if active {
        pal.accent.gamma_multiply(0.28)
    } else if resp.hovered() {
        pal.elevated
    } else {
        pal.glass_fill
    };
    let fg = if active { pal.accent } else { pal.text };
    ui.painter().circle_filled(rect.center(), size * 0.5, fill);
    ui.painter().circle_stroke(
        rect.center(),
        size * 0.5,
        Stroke::new(0.95, if active { pal.accent } else { pal.glass_outer_rim.gamma_multiply(0.75) }),
    );
    draw_icon(ui.painter(), rect.center(), size * 0.48, icon, fg, active);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn star_badge(ui: &mut egui::Ui, rating: &str, bg: Color32, fg: Color32) {
    Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(99))
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                icon_widget(ui, Icon::Star, 10.5, fg, true);
                ui.label(bold_text(rating, 10.5, fg));
            });
        });
}

fn plugin_tile_color(name: &str) -> Color32 {
    const PALETTE: [Color32; 8] = [
        Color32::from_rgb(0x00, 0x91, 0xFF),
        Color32::from_rgb(0x34, 0xC7, 0x59),
        Color32::from_rgb(0xFF, 0x9F, 0x0A),
        Color32::from_rgb(0xFF, 0x37, 0x5F),
        Color32::from_rgb(0xBF, 0x5A, 0xF2),
        Color32::from_rgb(0x00, 0xB4, 0xD8),
        Color32::from_rgb(0xFF, 0x45, 0x3A),
        Color32::from_rgb(0x38, 0xBD, 0xF8),
    ];
    let hash = name.bytes().fold(0usize, |acc, b| acc.wrapping_add(b as usize));
    PALETTE[hash % PALETTE.len()]
}

fn pill_badge(ui: &mut egui::Ui, text: &str, bg: Color32, fg: Color32) {
    Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(99))
        .inner_margin(Margin::symmetric(9, 3))
        .show(ui, |ui| {
            ui.label(bold_text(text, 10.5, fg));
        });
}

fn empty_card(ui: &mut egui::Ui, pal: Palette, msg: &str) {
    Frame::new()
        .fill(pal.card)
        .stroke(Stroke::new(0.75, pal.border))
        .corner_radius(CornerRadius::same(18))
        .inner_margin(Margin::symmetric(20, 26))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(msg).size(13.0).color(pal.muted));
            });
        });
}

fn settings_card(
    ui: &mut egui::Ui,
    pal: Palette,
    title: &str,
    content: impl FnOnce(&mut egui::Ui),
) {
    let resp = Frame::new()
        .fill(pal.card)
        .stroke(Stroke::new(0.8, pal.card_outer_rim))
        .corner_radius(CornerRadius::same(20))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(bold_text(title, 15.0, pal.text));
            ui.add_space(8.0);
            content(ui);
        })
        .response;
    // Subtle inner dark rim + top sheen mimicking liquid_glass_card.xml
    ui.painter().rect_stroke(
        resp.rect.shrink(1.5),
        CornerRadius::same(18),
        Stroke::new(1.1, pal.card_inner_rim),
        StrokeKind::Inside,
    );
    draw_vertical_gradient(
        ui.painter(),
        Rect::from_min_size(resp.rect.min + Vec2::new(6.0, 1.0), Vec2::new((resp.rect.width() - 12.0).max(0.0), 18.0)),
        Color32::from_rgba_unmultiplied(255, 255, 255, if pal.is_light { 38 } else { 14 }),
        Color32::TRANSPARENT,
    );
}

fn draw_vertical_gradient(painter: &egui::Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = Mesh::default();
    let idx = mesh.vertices.len() as u32;
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.add_triangle(idx, idx + 1, idx + 2);
    mesh.add_triangle(idx, idx + 2, idx + 3);
    painter.add(mesh);
}

fn draw_horizontal_gradient(painter: &egui::Painter, rect: Rect, left: Color32, right: Color32) {
    let mut mesh = Mesh::default();
    let idx = mesh.vertices.len() as u32;
    mesh.colored_vertex(rect.left_top(), left);
    mesh.colored_vertex(rect.right_top(), right);
    mesh.colored_vertex(rect.right_bottom(), right);
    mesh.colored_vertex(rect.left_bottom(), left);
    mesh.add_triangle(idx, idx + 1, idx + 2);
    mesh.add_triangle(idx, idx + 2, idx + 3);
    painter.add(mesh);
}

fn storage_legend_dot(ui: &mut egui::Ui, dot_color: Color32, text: &str, text_color: Color32) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        let (r, _) = ui.allocate_exact_size(Vec2::splat(9.0), Sense::hover());
        ui.painter().rect_filled(r, CornerRadius::same(3), dot_color);
        ui.label(RichText::new(text).size(11.5).color(text_color));
    });
}

fn dir_size_bytes(path: &std::path::Path) -> u64 {
    let mut total = 0u64;
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if let Ok(meta) = entry.metadata() {
            if meta.is_file() {
                total = total.saturating_add(meta.len());
            } else if meta.is_dir() {
                total = total.saturating_add(dir_size_bytes(&p));
            }
        }
    }
    total
}

fn disk_usage_bytes(path: &std::path::Path) -> (u64, u64) {
    #[cfg(target_os = "linux")]
    {
        let target = if path.exists() {
            path.to_path_buf()
        } else {
            dirs::home_dir().unwrap_or_else(|| std::path::PathBuf::from("/"))
        };
        if let Ok(out) = std::process::Command::new("df")
            .args(["-B1", "--output=used,avail"])
            .arg(&target)
            .output()
        {
            if let Ok(text) = String::from_utf8(out.stdout) {
                if let Some(line) = text.lines().nth(1) {
                    let mut it = line.split_whitespace();
                    let used = it.next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
                    let avail = it.next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
                    return (used, avail);
                }
            }
        }
    }
    (0, 0)
}

fn collect_quality_tags(streams: &[StreamLink]) -> Vec<String> {
    let mut tags: Vec<String> = Vec::new();
    for s in streams {
        if let Some(qt) = s.quality_tag() {
            if !tags.iter().any(|t| t == &qt) {
                tags.push(qt);
            }
        }
    }
    tags.sort_by(|a, b| StreamLink::quality_rank(b).cmp(&StreamLink::quality_rank(a)));
    tags
}

fn short_error_badge(err: &str) -> &'static str {
    let low = err.to_ascii_lowercase();
    if low.contains("zip archive") || low.contains("pk header") || low.contains("415") {
        "ZIP ARCHIVE"
    } else if low.contains("download quota") || low.contains("quota exceeded") {
        "QUOTA 403"
    } else if low.contains("file not found") || low.contains("404 inside 403") {
        "NOT FOUND"
    } else if err.contains("429") {
        "HTTP 429"
    } else if err.contains("403") {
        "HTTP 403"
    } else if err.contains("404") {
        "HTTP 404"
    } else if err.contains("410") {
        "HTTP 410"
    } else if err.contains("5XX")
        || err.contains("500")
        || err.contains("502")
        || err.contains("503")
        || err.contains("504")
    {
        "HTTP 5XX"
    } else if err.contains("SIGSEGV") {
        "CRASH"
    } else if low.contains("timed out") || low.contains("timeout") {
        "TIMEOUT"
    } else {
        "FAILED"
    }
}

fn clean_search_title(raw: &str) -> String {
    let mut s = raw.split("||").next().unwrap_or(raw).trim().to_string();
    // Cut at year tag like "(2026)" or release/quality markers when present after title text.
    if let Some(idx) = s.find('(') {
        let prefix = s[..idx].trim();
        if prefix.chars().count() >= 3 {
            s = prefix.to_string();
        }
    }
    if let Some(idx) = s.find('[') {
        let prefix = s[..idx].trim();
        if prefix.chars().count() >= 3 {
            s = prefix.to_string();
        }
    }
    s.trim().to_string()
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let mut iter = s.chars();
    let out: String = iter.by_ref().take(max_chars).collect();
    if iter.next().is_some() {
        format!("{out}…")
    } else {
        out
    }
}

fn load_logo_texture(ctx: &Context) -> Option<egui::TextureHandle> {
    let bytes = include_bytes!("../assets/icon-linux.png");
    let img = image::load_from_memory(bytes)
        .ok()?
        .resize(64, 64, image::imageops::FilterType::Triangle)
        .into_rgba8();
    let (w, h) = img.dimensions();
    let color = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &img.into_raw());
    Some(ctx.load_texture("stream_any_logo", color, egui::TextureOptions::LINEAR))
}

fn build_qr_matrix(data: &str) -> Option<(usize, Vec<bool>)> {
    let code = QrCode::new(data.as_bytes()).ok()?;
    let width = code.width();
    let bits = code
        .to_colors()
        .into_iter()
        .map(|c| c == QrColor::Dark)
        .collect();
    Some((width, bits))
}

/// Round-robin interleave search results across providers (exact APK `SearchViewModel.bundleSearch`).
fn bundle_interleaved(lists: &[&Vec<MediaItem>]) -> Vec<MediaItem> {
    if lists.len() == 1 {
        return lists[0].clone();
    }
    let mut out = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut idx = 0usize;
    loop {
        let mut added = 0usize;
        for sub in lists {
            if let Some(item) = sub.get(idx) {
                added += 1;
                if seen.insert(item.id.clone()) {
                    out.push(item.clone());
                }
            }
        }
        if added == 0 {
            break;
        }
        idx += 1;
    }
    out
}

/// Splits SEO-heavy release titles (e.g. `"Vrushakarma (2026) Dual Audio [Hindi] 480p | 720p x264"`)
/// into a crisp display headline and an optional release-tag subtitle so zero metadata is lost.
fn clean_display_title(raw: &str) -> (String, Option<String>) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return (String::new(), None);
    }
    let markers = [
        " Dual Audio",
        " Multi Audio",
        " Hindi",
        " English",
        " PrimeVideo",
        " Netflix",
        " Hotstar",
        " WEB-DL",
        " WeB-DL",
        " WEBRip",
        " BluRay",
        " HDRip",
        " TELESYNC",
        " HDTC",
        " 480p",
        " 720p",
        " 1080p",
        " 2160p",
        " 4K",
        " Complete",
        " Season ",
        " [",
        " {",
        " – ",
        " | ",
    ];
    let mut split_at: Option<usize> = None;
    for m in markers {
        if let Some(pos) = trimmed.find(m) {
            // Keep at least a short movie name before cutting (and keep `(YYYY)` year if immediately before marker).
            if pos >= 3 {
                split_at = Some(split_at.map_or(pos, |cur| cur.min(pos)));
            }
        }
    }
    if let Some(pos) = split_at {
        let head = trimmed[..pos].trim().trim_end_matches(|c| c == ':' || c == '-' || c == '—').trim();
        let tail = trimmed[pos..].trim();
        if !head.is_empty() && !tail.is_empty() && head.len() < trimmed.len() {
            return (head.to_string(), Some(tail.to_string()));
        }
    }
    (trimmed.to_string(), None)
}

fn episode_watch_key(item_id: &str, ep: &EpisodeItem) -> String {
    format!(
        "{item_id}|s{}|e{}|{}",
        ep.season.unwrap_or(1),
        ep.episode.unwrap_or(0),
        ep.dub_status.as_deref().unwrap_or("none").to_ascii_lowercase()
    )
}

fn format_episode_badge(ep: &EpisodeItem) -> String {
    match (ep.season, ep.episode) {
        (Some(s), Some(e)) => format!("S{s:02}E{e:02}"),
        (_, Some(e)) => format!("Ep {e}"),
        _ => "Ep 1".to_string(),
    }
}

fn collect_dub_statuses(episodes: &[EpisodeItem]) -> Vec<String> {
    let mut out = Vec::new();
    for e in episodes {
        if let Some(d) = e.dub_status.as_deref().filter(|s| !s.trim().is_empty()) {
            if !out.iter().any(|x: &String| x.eq_ignore_ascii_case(d)) {
                out.push(d.to_string());
            }
        }
    }
    // Prefer Subbed before Dubbed consistently
    out.sort_by_key(|d| {
        if d.eq_ignore_ascii_case("Subbed") {
            0
        } else if d.eq_ignore_ascii_case("Dubbed") {
            1
        } else {
            2
        }
    });
    out
}

fn collect_season_numbers(episodes: &[&EpisodeItem]) -> Vec<u32> {
    let mut out = Vec::new();
    for e in episodes {
        if let Some(s) = e.season {
            if !out.contains(&s) {
                out.push(s);
            }
        }
    }
    out.sort_unstable();
    out
}

fn season_display_label(season: u32, seasons_meta: &[SeasonInfo]) -> String {
    if let Some(meta) = seasons_meta.iter().find(|m| m.season == season) {
        return meta.label();
    }
    format!("Season {season}")
}

/// Deterministic sort key placing healthy fastest-responding providers first,
/// untested providers next, and failing/timed-out providers last.
fn provider_sort_key(
    name: &str,
    latency_ms: &HashMap<String, u64>,
    failures: &HashMap<String, u32>,
) -> (u32, u8, u64, String) {
    let fail_bucket = failures.get(name).copied().unwrap_or(0).min(5);
    let ms = latency_ms.get(name).copied().unwrap_or(0);
    let unmeasured = if ms > 0 { 0u8 } else { 1u8 };
    let sort_ms = if ms > 0 { ms } else { u64::MAX / 2 };
    (fail_bucket, unmeasured, sort_ms, name.to_ascii_lowercase())
}

/// Computes aspect-fill ("cover") UVs so thumbnails and hero backdrops never stretch or distort.
fn cover_uv(tex: &egui::TextureHandle, rect: Rect) -> Rect {
    let tex_sz = tex.resolution_vec2();
    if tex_sz.x <= 0.0 || tex_sz.y <= 0.0 || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    }
    let tex_aspect = tex_sz.x / tex_sz.y;
    let dst_aspect = rect.width() / rect.height();
    if dst_aspect > tex_aspect {
        let vis_h = (tex_aspect / dst_aspect).clamp(0.15, 1.0);
        let top = ((1.0 - vis_h) * 0.28).clamp(0.0, 1.0 - vis_h);
        Rect::from_min_max(Pos2::new(0.0, top), Pos2::new(1.0, top + vis_h))
    } else {
        let vis_w = (dst_aspect / tex_aspect).clamp(0.15, 1.0);
        let left = (1.0 - vis_w) * 0.5;
        Rect::from_min_max(Pos2::new(left, 0.0), Pos2::new(left + vis_w, 1.0))
    }
}

/// Draws a multi-band rounded-bottom dark scrim so gradient shadows respect `CornerRadius`.
fn draw_rounded_bottom_scrim(painter: &egui::Painter, rect: Rect, radius: u8, max_alpha: u8) {
    let bands = 6usize;
    let h = rect.height() / bands as f32;
    for i in 0..bands {
        let t0 = i as f32 / bands as f32;
        let t1 = (i + 1) as f32 / bands as f32;
        let a = ((t0 + t1) * 0.5 * (t0 + t1) * 0.5 * max_alpha as f32).round() as u8;
        let band_rect = Rect::from_min_max(
            Pos2::new(rect.min.x, rect.min.y + i as f32 * h),
            Pos2::new(rect.max.x, (rect.min.y + (i + 1) as f32 * h).min(rect.max.y) + 0.5),
        );
        let cr = if i + 1 == bands {
            CornerRadius { nw: 0, ne: 0, sw: radius, se: radius }
        } else {
            CornerRadius::ZERO
        };
        painter.rect_filled(band_rect, cr, Color32::from_rgba_unmultiplied(0, 0, 0, a));
    }
}

/// Draws a texture aspect-filled ("cover") across `rect` with center-upper framing so hero
/// backdrops never stretch or leave an abrupt vertical black cut.
fn draw_cover_image(painter: &egui::Painter, tex: &egui::TextureHandle, rect: Rect, alpha: u8) {
    let uv = cover_uv(tex, rect);
    painter.image(
        tex.id(),
        rect,
        uv,
        Color32::from_rgba_unmultiplied(255, 255, 255, alpha),
    );
}

/// High-contrast frosted optical-glass FAB pill so underlying card text never bleeds through.
fn frosted_fab_btn(ui: &mut egui::Ui, label: &str, icon: Option<Icon>, pal: Palette) -> bool {
    let fill = if pal.is_light {
        Color32::from_rgba_unmultiplied(248, 248, 252, 242)
    } else {
        Color32::from_rgba_unmultiplied(22, 24, 30, 236)
    };
    let fg = if pal.is_light { Color32::BLACK } else { Color32::WHITE };
    let text_w = label.chars().count() as f32 * 6.8;
    let pad_l = if icon.is_some() { 30.0 } else { 14.0 };
    let desired_w = (pad_l + text_w + 16.0).max(if icon.is_some() { 76.0 } else { 52.0 });
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(desired_w, 38.0), Sense::click());
    let painter = ui.painter();
    painter.rect_filled(
        rect.translate(Vec2::new(0.0, 4.0)),
        CornerRadius::same(99),
        Color32::from_rgba_unmultiplied(0, 0, 0, if pal.is_light { 36 } else { 135 }),
    );
    painter.rect_filled(rect, CornerRadius::same(99), fill);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        painter.rect_filled(
            rect,
            CornerRadius::same(99),
            Color32::from_rgba_unmultiplied(255, 255, 255, 18),
        );
    }
    painter.rect_stroke(
        rect,
        CornerRadius::same(99),
        Stroke::new(1.0, pal.glass_outer_rim.gamma_multiply(0.85)),
        StrokeKind::Inside,
    );
    let text_x = if let Some(ic) = icon {
        draw_icon(painter, Pos2::new(rect.min.x + 17.0, rect.center().y), 14.0, ic, fg, true);
        rect.min.x + 30.0
    } else {
        rect.center().x
    };
    let align = if icon.is_some() { Align2::LEFT_CENTER } else { Align2::CENTER_CENTER };
    painter.text(
        Pos2::new(text_x, rect.center().y),
        align,
        label,
        FontId::new(12.2, FontFamily::Name("bold".into())),
        fg,
    );
    resp.clicked()
}

#[cfg(test)]
mod app_tests {
    use super::*;

    fn dummy_item(id: &str, source: &str) -> MediaItem {
        MediaItem {
            id: id.into(),
            source: source.into(),
            title: id.into(),
            kind: MediaKind::Movie,
            year: None,
            rating: None,
            poster_url: None,
            description: None,
            genres: Vec::new(),
            direct_stream_url: None,
            referer: None,
            user_agent: None,
            addon_manifest_url: None,
            external_url: None,
            backdrop_url: None,
            runtime: None,
            trailer_url: None,
            playable: false,
        }
    }

    #[test]
    fn clean_display_title_splits_seo_release_tags() {
        let (h, t) = clean_display_title(
            "Vrushakarma (2026) Dual Audio [Hindi.ORG + Telugu] WeB-DL 480p [580MB] | 720p [1.5GB]",
        );
        assert_eq!(h, "Vrushakarma (2026)");
        assert!(t.unwrap().starts_with("Dual Audio"));

        let (h2, t2) = clean_display_title("Dune: Part Three");
        assert_eq!(h2, "Dune: Part Three");
        assert!(t2.is_none());
    }

    #[test]
    fn bundle_interleaved_round_robins_and_deduplicates() {
        let a = vec![dummy_item("a1", "A"), dummy_item("a2", "A")];
        let b = vec![dummy_item("b1", "B"), dummy_item("a1", "B"), dummy_item("b2", "B")];
        let out = bundle_interleaved(&[&a, &b]);
        let ids: Vec<&str> = out.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, vec!["a1", "b1", "a2", "b2"]);
    }

    #[test]
    fn provider_sort_ranks_fastest_first_and_failing_last() {
        let mut lat = HashMap::new();
        lat.insert("Slow".into(), 2400);
        lat.insert("Fast".into(), 190);
        lat.insert("Dead".into(), 8000);
        let mut fails = HashMap::new();
        fails.insert("Dead".into(), 2);
        let mut names = vec![
            "Untested".to_string(),
            "Dead".to_string(),
            "Slow".to_string(),
            "Fast".to_string(),
        ];
        names.sort_by(|a, b| provider_sort_key(a, &lat, &fails).cmp(&provider_sort_key(b, &lat, &fails)));
        assert_eq!(names, vec!["Fast", "Slow", "Untested", "Dead"]);
    }

    #[test]
    fn season_dub_selectors_group_and_label_cleanly() {
        let mk = |s: Option<u32>, e: u32, dub: Option<&str>| EpisodeItem {
            id: format!("{s:?}-{e}-{dub:?}"),
            season: s,
            episode: Some(e),
            title: format!("Ep {e}"),
            summary: None,
            air_date: None,
            direct_url: None,
            poster_url: None,
            runtime_mins: Some(24),
            rating: None,
            dub_status: dub.map(String::from),
            date_ms: None,
        };
        let eps = vec![
            mk(Some(2), 1, Some("Dubbed")),
            mk(Some(1), 1, Some("Subbed")),
            mk(Some(1), 2, Some("Subbed")),
            mk(Some(2), 1, Some("Subbed")),
        ];
        assert_eq!(collect_dub_statuses(&eps), vec!["Subbed", "Dubbed"]);
        let refs: Vec<&EpisodeItem> = eps.iter().collect();
        assert_eq!(collect_season_numbers(&refs), vec![1, 2]);
        let meta = vec![SeasonInfo {
            season: 2,
            name: Some("Entertainment District".into()),
            display_season: Some(2),
        }];
        assert_eq!(season_display_label(1, &meta), "Season 1");
        assert_eq!(season_display_label(2, &meta), "Season 2 • Entertainment District");
    }
}
