use std::collections::HashMap;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use egui::{
    Align, Align2, Area, Button, Color32, Context, CornerRadius, Frame, Id, Layout, Margin,
    Order, Pos2, Rect, RichText, ScrollArea, Shadow, Stroke, StrokeKind, TextEdit, Vec2,
};
use qrcode::{Color as QrColor, QrCode};

use crate::images::ImageCache;
use crate::memory::{format_bytes, process_rss_bytes};
use crate::models::{
    APP_NAME, APP_VERSION, AccentPreset, AppEvent, ContentCategory, EpisodeItem,
    GITHUB_RELEASES_URL, LibraryEntry, LibraryStatus, MEGIX_REPO_URL, MediaItem, MediaKind,
    NavTab, PersistedState, PlayerPreference, ReleaseInfo, RepoFetchResult, RepositoryInfo,
    SUPPORT_UPI_ID, SUPPORT_UPI_URI, StreamLink, ThemeMode,
};
use crate::player::{DetectedPlayers, launch_stream};
use crate::providers::{
    check_github_update, fetch_addon_streams, fetch_catalog, fetch_details, install_http_addon,
    load_m3u_from_file, load_m3u_from_url, search_source,
};
use crate::repos::{builtin_repositories, download_plugin_file, megix_preinstalled_plugins};
use crate::storage::{downloads_dir, load_state, now_unix_secs, save_state};
use crate::theme::Palette;
use crate::worker::WorkerPool;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ExtTab {
    Repos,
    Addons,
    Playlists,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LibFilter {
    All,
    Status(LibraryStatus),
    History,
}

struct DetailState {
    item: MediaItem,
    description: Option<String>,
    episodes: Vec<EpisodeItem>,
    streams: Vec<StreamLink>,
    loading: bool,
    error: Option<String>,
}

pub struct StreamAnyApp {
    state: PersistedState,
    palette: Palette,
    tab: NavTab,
    category: ContentCategory,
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

    quick_url: String,
    quick_title: String,
    quick_referer: String,
    show_quick_bar: bool,

    repo_cache: HashMap<String, RepoFetchResult>,
    repo_loading: HashMap<String, bool>,
    repo_errors: HashMap<String, String>,
    selected_repo_url: Option<String>,
    repo_filter: String,
    plugin_filter: String,
    custom_repo_name: String,
    custom_repo_url: String,

    addon_url_input: String,
    addon_busy: bool,
    m3u_url_input: String,
    m3u_busy: bool,

    detail: Option<DetailState>,
    show_support: bool,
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
        let state = load_state();
        let palette = Palette::build(state.settings.theme, state.settings.accent);
        palette.apply_to_egui(&cc.egui_ctx);

        let (tx, rx) = mpsc::channel();
        let pool = WorkerPool::new(3, tx, cc.egui_ctx.clone());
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

        let last_applied_theme = (state.settings.theme, state.settings.accent);

        let mut app = Self {
            state,
            palette,
            tab: NavTab::Home,
            category: ContentCategory::Movies,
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
            search_source: "movies".into(),
            search_results: Vec::new(),
            search_loading: false,
            search_error: None,
            quick_url: String::new(),
            quick_title: String::new(),
            quick_referer: String::new(),
            show_quick_bar: false,
            repo_cache,
            repo_loading: HashMap::new(),
            repo_errors: HashMap::new(),
            selected_repo_url: Some(MEGIX_REPO_URL.to_string()),
            repo_filter: String::new(),
            plugin_filter: String::new(),
            custom_repo_name: String::new(),
            custom_repo_url: String::new(),
            addon_url_input: String::new(),
            addon_busy: false,
            m3u_url_input: String::new(),
            m3u_busy: false,
            detail: None,
            show_support: false,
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

        app.load_category(ContentCategory::Movies, false);
        app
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

    fn load_category(&mut self, cat: ContentCategory, force: bool) {
        if !force && self.catalogs.contains_key(&cat) {
            return;
        }
        if *self.catalog_loading.get(&cat).unwrap_or(&false) {
            return;
        }
        self.catalog_loading.insert(cat, true);
        self.catalog_errors.remove(&cat);
        let addons = self.state.addons.clone();
        let playlists = self.state.playlists.clone();
        self.pool.spawn(move |sender| {
            let items = fetch_catalog(cat, &addons, &playlists);
            sender.send(AppEvent::CatalogLoaded {
                category: cat,
                items,
            });
        });
    }

    fn run_search(&mut self) {
        let q = self.search_query.trim().to_string();
        if q.is_empty() {
            return;
        }
        self.search_loading = true;
        self.search_error = None;
        let source = self.search_source.clone();
        let addons = self.state.addons.clone();
        let playlists = self.state.playlists.clone();
        self.pool.spawn(move |sender| {
            let items = search_source(&q, &source, &addons, &playlists);
            sender.send(AppEvent::SearchLoaded {
                query: q,
                source,
                items,
            });
        });
    }

    fn open_detail(&mut self, item: MediaItem) {
        let initial_streams = item
            .direct_stream_url
            .clone()
            .map(|url| {
                vec![StreamLink {
                    title: item.title.clone(),
                    url,
                    source_name: item.source.clone(),
                    quality: None,
                    referer: item.referer.clone(),
                    user_agent: item.user_agent.clone(),
                }]
            })
            .unwrap_or_default();

        self.detail = Some(DetailState {
            description: item.description.clone(),
            item: item.clone(),
            episodes: Vec::new(),
            streams: initial_streams,
            loading: true,
            error: None,
        });

        let addons = self.state.addons.clone();
        let id = item.id.clone();
        self.pool.spawn(move |sender| {
            let (description, episodes, streams, error) = fetch_details(&item, &addons);
            sender.send(AppEvent::DetailsLoaded {
                item_id: id,
                description,
                episodes,
                streams,
                error,
            });
        });
    }

    fn play_link(&mut self, link: &StreamLink, record_item: Option<&MediaItem>) {
        match launch_stream(
            link,
            self.state.settings.player,
            &self.state.settings.custom_player_path,
            &self.players,
        ) {
            Ok(msg) => {
                if let Some(item) = record_item {
                    self.push_history(item.clone());
                }
                self.notify(msg);
            }
            Err(err) => self.notify(err),
        }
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
                AppEvent::DetailsLoaded {
                    item_id,
                    description,
                    episodes,
                    streams,
                    error,
                } => {
                    if let Some(d) = &mut self.detail {
                        if d.item.id == item_id {
                            d.loading = false;
                            if description.is_some() {
                                d.description = description;
                            }
                            d.episodes = episodes;
                            if !streams.is_empty() {
                                d.streams = streams;
                            }
                            d.error = error;
                        }
                    }
                }
                AppEvent::StreamsLoaded { item_id, streams } => {
                    if let Some(d) = &mut self.detail {
                        if d.item.id == item_id {
                            match streams {
                                Ok(list) => {
                                    if list.is_empty() {
                                        self.notify("No addon streams returned for this title.");
                                    } else {
                                        d.streams = list;
                                    }
                                }
                                Err(e) => self.notify(e),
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
                    plugin_name,
                    result,
                } => match result {
                    Ok(path) => self.notify(format!("Saved {plugin_name} → {path}")),
                    Err(e) => self.notify(format!("Download failed: {e}")),
                },
                AppEvent::PlaylistLoaded { result } => {
                    self.m3u_busy = false;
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
                AppEvent::Toast(msg) => self.notify(msg),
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

    fn render_top_header(&mut self, ui: &mut egui::Ui) {
        let pal = self.palette;
        Frame::new()
            .fill(pal.surface)
            .stroke(Stroke::new(0.75, pal.hairline))
            .inner_margin(Margin::symmetric(18, 10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if let Some(logo) = &self.app_logo {
                        ui.add(
                            egui::Image::new(logo)
                                .fit_to_exact_size(Vec2::splat(28.0))
                                .corner_radius(CornerRadius::same(7)),
                        );
                    }
                    ui.label(
                        RichText::new(APP_NAME)
                            .size(18.0)
                            .strong()
                            .color(pal.text),
                    );
                    pill_badge(ui, "RUST LOW-RAM", pal.accent.gamma_multiply(0.18), pal.accent);

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let support_btn = Button::new(
                            RichText::new("Support UPI")
                                .size(12.0)
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(pal.accent)
                        .corner_radius(CornerRadius::same(99))
                        .min_size(Vec2::new(0.0, 28.0));
                        if ui.add(support_btn).clicked() {
                            self.show_support = true;
                        }

                        if ui
                            .add(
                                Button::new(RichText::new("Quick Play").size(12.0).color(pal.text))
                                    .fill(pal.elevated)
                                    .stroke(Stroke::new(0.75, pal.border))
                                    .corner_radius(CornerRadius::same(99))
                                    .min_size(Vec2::new(0.0, 28.0)),
                            )
                            .clicked()
                        {
                            self.show_quick_bar = !self.show_quick_bar;
                        }

                        if let Some(rss) = self.rss_bytes {
                            pill_badge(
                                ui,
                                &format!("RAM {}", format_bytes(rss)),
                                pal.elevated,
                                pal.muted,
                            );
                        }
                    });
                });
            });
    }

    fn render_quick_play_bar(&mut self, ui: &mut egui::Ui) {
        let pal = self.palette;
        Frame::new()
            .fill(pal.card)
            .stroke(Stroke::new(0.75, pal.border))
            .corner_radius(CornerRadius::same(16))
            .inner_margin(Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Direct URL:").strong().color(pal.text));
                    ui.add(
                        TextEdit::singleline(&mut self.quick_url)
                            .hint_text("https://.../video.mp4 or .m3u8")
                            .desired_width(320.0),
                    );
                    ui.add(
                        TextEdit::singleline(&mut self.quick_title)
                            .hint_text("Title (optional)")
                            .desired_width(150.0),
                    );
                    ui.add(
                        TextEdit::singleline(&mut self.quick_referer)
                            .hint_text("Referer header (optional)")
                            .desired_width(180.0),
                    );
                    if ui
                        .add(
                            Button::new(RichText::new("Play").strong().color(Color32::WHITE))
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
                            };
                            let link = StreamLink {
                                title,
                                url,
                                source_name: "Direct URL".into(),
                                quality: None,
                                referer,
                                user_agent: None,
                            };
                            self.play_link(&link, Some(&item));
                        }
                    }
                    if ui.button("Save").clicked() {
                        let url = self.quick_url.trim().to_string();
                        if !url.is_empty() {
                            let title = if self.quick_title.trim().is_empty() {
                                "Saved Stream".to_string()
                            } else {
                                self.quick_title.trim().to_string()
                            };
                            let item = MediaItem {
                                id: format!("direct:{url}"),
                                source: "Direct URL".into(),
                                title,
                                kind: MediaKind::DirectStream,
                                year: None,
                                rating: None,
                                poster_url: None,
                                description: Some(format!("Saved direct stream: {url}")),
                                genres: vec!["Saved".into()],
                                direct_stream_url: Some(url),
                                referer: if self.quick_referer.trim().is_empty() {
                                    None
                                } else {
                                    Some(self.quick_referer.trim().to_string())
                                },
                                user_agent: None,
                                addon_manifest_url: None,
                                external_url: None,
                            };
                            self.set_library_status(item, LibraryStatus::Favorite);
                        }
                    }
                });
            });
    }

    fn render_home(&mut self, ui: &mut egui::Ui) {
        let pal = self.palette;

        if self.state.settings.show_guide_banner {
            Frame::new()
                .fill(pal.card)
                .stroke(Stroke::new(0.75, pal.border))
                .corner_radius(CornerRadius::same(18))
                .inner_margin(Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new("Welcome to Stream Any Desktop")
                                    .strong()
                                    .size(15.0)
                                    .color(pal.text),
                            );
                            ui.label(
                                RichText::new(
                                    "Native low-memory Rust client with Pure Dark & AMOLED themes. Browse Movies, Series & Anime, import M3U playlists, connect HTTP JSON addons, or explore all 32 CloudStream repositories under Extensions.",
                                )
                                .size(12.5)
                                .color(pal.muted),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button("Skip").clicked() {
                                self.state.settings.show_guide_banner = false;
                                self.dirty_save = true;
                            }
                        });
                    });
                });
            ui.add_space(10.0);
        }

        if self.show_quick_bar {
            self.render_quick_play_bar(ui);
            ui.add_space(10.0);
        }

        // Category pills + Refresh
        ui.horizontal_wrapped(|ui| {
            for cat in ContentCategory::ALL {
                let selected = self.category == cat;
                let btn = Button::new(
                    RichText::new(cat.label())
                        .size(13.0)
                        .strong()
                        .color(if selected { Color32::WHITE } else { pal.text }),
                )
                .fill(if selected { pal.accent } else { pal.card })
                .stroke(Stroke::new(0.75, if selected { pal.accent } else { pal.border }))
                .corner_radius(CornerRadius::same(99))
                .min_size(Vec2::new(0.0, 32.0));
                if ui.add(btn).clicked() {
                    self.category = cat;
                    self.load_category(cat, false);
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add(
                        Button::new(RichText::new("Refresh").size(12.5).color(pal.text))
                            .fill(pal.elevated)
                            .corner_radius(CornerRadius::same(99))
                            .min_size(Vec2::new(0.0, 30.0)),
                    )
                    .clicked()
                {
                    self.load_category(self.category, true);
                }
            });
        });

        ui.add_space(12.0);

        let is_loading = *self.catalog_loading.get(&self.category).unwrap_or(&false);
        let error = self.catalog_errors.get(&self.category).cloned();
        let items = self.catalogs.get(&self.category).cloned().unwrap_or_default();

        if is_loading && items.is_empty() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new(format!("Loading {}…", self.category.label())).color(pal.muted));
            });
            return;
        }
        if let Some(err) = error {
            ui.colored_label(Color32::from_rgb(0xFF, 0x45, 0x3A), err);
            ui.add_space(8.0);
        }
        if items.is_empty() {
            let msg = match self.category {
                ContentCategory::Streams => "No M3U playlists imported yet. Go to Extensions → M3U Playlists, or use Quick Play above.",
                ContentCategory::Addons => "No HTTP addons installed yet. Add any Stremio-compatible manifest URL under Extensions → HTTP Addons.",
                _ => "No items loaded. Click Refresh to try again.",
            };
            empty_card(ui, pal, msg);
            return;
        }

        self.render_media_grid(ui, &items);
    }

    fn render_search(&mut self, ui: &mut egui::Ui) {
        let pal = self.palette;
        ui.heading(RichText::new("Search").color(pal.text));
        ui.add_space(8.0);

        ui.horizontal_wrapped(|ui| {
            let resp = ui.add(
                TextEdit::singleline(&mut self.search_query)
                    .hint_text("Search movies, series, anime, M3U streams, or addons…")
                    .desired_width(420.0),
            );
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let go = ui
                .add(
                    Button::new(RichText::new("Search").strong().color(Color32::WHITE))
                        .fill(pal.accent)
                        .corner_radius(CornerRadius::same(99))
                        .min_size(Vec2::new(88.0, 32.0)),
                )
                .clicked();
            if enter || go {
                self.run_search();
            }
        });

        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            for (key, label) in [
                ("movies", "Movies"),
                ("series", "Series"),
                ("anime", "Anime"),
                ("streams", "M3U Streams"),
                ("addons", "HTTP Addons"),
            ] {
                let selected = self.search_source == key;
                let btn = Button::new(
                    RichText::new(label)
                        .size(12.5)
                        .strong()
                        .color(if selected { Color32::WHITE } else { pal.text }),
                )
                .fill(if selected { pal.accent } else { pal.card })
                .stroke(Stroke::new(0.75, if selected { pal.accent } else { pal.border }))
                .corner_radius(CornerRadius::same(99));
                if ui.add(btn).clicked() {
                    self.search_source = key.into();
                    if !self.search_query.trim().is_empty() {
                        self.run_search();
                    }
                }
            }
        });

        ui.add_space(12.0);

        if self.search_loading {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new("Searching…").color(pal.muted));
            });
            return;
        }
        if let Some(err) = &self.search_error {
            ui.colored_label(Color32::from_rgb(0xFF, 0x45, 0x3A), err);
        }
        if self.search_results.is_empty() {
            empty_card(
                ui,
                pal,
                "Type a title and press Enter or click Search to query live catalogs.",
            );
            return;
        }
        let items = self.search_results.clone();
        self.render_media_grid(ui, &items);
    }

    fn render_library(&mut self, ui: &mut egui::Ui) {
        let pal = self.palette;
        ui.heading(RichText::new("Library").color(pal.text));
        ui.add_space(8.0);

        ui.horizontal_wrapped(|ui| {
            let filters = [
                (LibFilter::All, "All".to_string()),
                (LibFilter::Status(LibraryStatus::Watching), LibraryStatus::Watching.label().into()),
                (LibFilter::Status(LibraryStatus::PlanToWatch), LibraryStatus::PlanToWatch.label().into()),
                (LibFilter::Status(LibraryStatus::Completed), LibraryStatus::Completed.label().into()),
                (LibFilter::Status(LibraryStatus::Favorite), LibraryStatus::Favorite.label().into()),
                (LibFilter::History, "History".to_string()),
            ];
            for (f, label) in filters {
                let selected = self.lib_filter == f;
                if ui
                    .add(
                        Button::new(
                            RichText::new(label)
                                .size(12.5)
                                .strong()
                                .color(if selected { Color32::WHITE } else { pal.text }),
                        )
                        .fill(if selected { pal.accent } else { pal.card })
                        .stroke(Stroke::new(0.75, if selected { pal.accent } else { pal.border }))
                        .corner_radius(CornerRadius::same(99)),
                    )
                    .clicked()
                {
                    self.lib_filter = f;
                }
            }
            if self.lib_filter == LibFilter::History && !self.state.history.is_empty() {
                if ui.button("Clear History").clicked() {
                    self.state.history.clear();
                    self.dirty_save = true;
                }
            }
        });

        ui.add_space(12.0);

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
        };

        if items.is_empty() {
            empty_card(
                ui,
                pal,
                "Nothing saved here yet. Open any movie, series, anime, or stream to add it to your Library.",
            );
            return;
        }
        self.render_media_grid(ui, &items);
    }

    fn render_extensions(&mut self, ui: &mut egui::Ui) {
        let pal = self.palette;
        ui.heading(RichText::new("Extensions & Sources").color(pal.text));
        ui.add_space(6.0);

        ui.horizontal_wrapped(|ui| {
            for (t, label) in [
                (ExtTab::Repos, format!("CloudStream Repos ({})", self.all_repositories().len())),
                (ExtTab::Addons, format!("HTTP Addons ({})", self.state.addons.len())),
                (ExtTab::Playlists, format!("M3U Playlists ({})", self.state.playlists.len())),
            ] {
                let selected = self.ext_tab == t;
                if ui
                    .add(
                        Button::new(
                            RichText::new(label)
                                .size(13.0)
                                .strong()
                                .color(if selected { Color32::WHITE } else { pal.text }),
                        )
                        .fill(if selected { pal.accent } else { pal.card })
                        .stroke(Stroke::new(0.75, if selected { pal.accent } else { pal.border }))
                        .corner_radius(CornerRadius::same(99)),
                    )
                    .clicked()
                {
                    self.ext_tab = t;
                }
            }
        });
        ui.add_space(10.0);

        match self.ext_tab {
            ExtTab::Repos => self.render_repos_tab(ui),
            ExtTab::Addons => self.render_addons_tab(ui),
            ExtTab::Playlists => self.render_playlists_tab(ui),
        }
    }

    fn render_repos_tab(&mut self, ui: &mut egui::Ui) {
        let pal = self.palette;
        Frame::new()
            .fill(pal.card)
            .stroke(Stroke::new(0.75, pal.border))
            .corner_radius(CornerRadius::same(14))
            .inner_margin(Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(
                        "All 32 built-in CloudStream repositories are mirrored below (Megix Repo first). Note: .cs3 plugins contain Android DEX bytecode and execute natively on Stream Any Android; on Desktop you can browse/download .cs3 packages, while native low-RAM playback uses HTTP Addons and M3U Playlists.",
                    )
                    .size(12.0)
                    .color(pal.muted),
                );
            });
        ui.add_space(8.0);

        // Add custom repo row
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
            if ui
                .add(
                    Button::new(RichText::new("Add Repo").strong().color(Color32::WHITE))
                        .fill(pal.accent)
                        .corner_radius(CornerRadius::same(99)),
                )
                .clicked()
            {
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
                            description: "Added manually on Desktop".into(),
                            icon_url: None,
                            builtin: false,
                            preinstalled: false,
                        },
                    );
                    self.custom_repo_name.clear();
                    self.custom_repo_url.clear();
                    self.selected_repo_url = Some(url.clone());
                    self.dirty_save = true;
                    self.trigger_fetch_repo(url);
                }
            }
        });
        ui.add_space(10.0);

        let all_repos = self.all_repositories();
        let needle = self.repo_filter.trim().to_lowercase();
        let filtered_repos: Vec<RepositoryInfo> = all_repos
            .into_iter()
            .filter(|r| {
                needle.is_empty()
                    || r.name.to_lowercase().contains(&needle)
                    || r.description.to_lowercase().contains(&needle)
            })
            .collect();

        ui.columns(2, |cols| {
            // Left: Repo list
            cols[0].add(
                TextEdit::singleline(&mut self.repo_filter)
                    .hint_text("Filter repositories…")
                    .desired_width(f32::INFINITY),
            );
            cols[0].add_space(6.0);

            ScrollArea::vertical()
                .id_salt("repos_list_scroll")
                .max_height(470.0)
                .show(&mut cols[0], |ui| {
                    for repo in &filtered_repos {
                        let selected = self.selected_repo_url.as_deref() == Some(repo.url.as_str());
                        Frame::new()
                            .fill(if selected { pal.elevated } else { pal.card })
                            .stroke(Stroke::new(
                                if selected { 1.2 } else { 0.75 },
                                if selected { pal.accent } else { pal.border },
                            ))
                            .corner_radius(CornerRadius::same(14))
                            .inner_margin(Margin::symmetric(12, 9))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.horizontal_wrapped(|ui| {
                                            ui.label(
                                                RichText::new(&repo.name)
                                                    .strong()
                                                    .size(13.0)
                                                    .color(pal.text),
                                            );
                                            if repo.preinstalled {
                                                pill_badge(
                                                    ui,
                                                    "PRE-INSTALLED",
                                                    Color32::from_rgb(0x34, 0xC7, 0x59)
                                                        .gamma_multiply(0.18),
                                                    Color32::from_rgb(0x34, 0xC7, 0x59),
                                                );
                                            }
                                        });
                                        ui.label(
                                            RichText::new(&repo.description)
                                                .size(11.5)
                                                .color(pal.muted),
                                        );
                                    });
                                });
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    if ui.small_button("Inspect").clicked() {
                                        self.selected_repo_url = Some(repo.url.clone());
                                        if !self.repo_cache.contains_key(&repo.url) {
                                            self.trigger_fetch_repo(repo.url.clone());
                                        }
                                    }
                                    if ui.small_button("Refresh").clicked() {
                                        self.selected_repo_url = Some(repo.url.clone());
                                        self.trigger_fetch_repo(repo.url.clone());
                                    }
                                    if !repo.builtin && ui.small_button("Remove").clicked() {
                                        let u = repo.url.clone();
                                        self.state.custom_repos.retain(|r| r.url != u);
                                        self.dirty_save = true;
                                    }
                                });
                            });
                        ui.add_space(6.0);
                    }
                });

            // Right: Selected repo plugins
            let Some(sel_url) = self.selected_repo_url.clone() else {
                empty_card(&mut cols[1], pal, "Select a repository to inspect its plugins.");
                return;
            };
            let loading = *self.repo_loading.get(&sel_url).unwrap_or(&false);
            let err = self.repo_errors.get(&sel_url).cloned();
            let cached = self.repo_cache.get(&sel_url).cloned();

            cols[1].horizontal(|ui| {
                ui.add(
                    TextEdit::singleline(&mut self.plugin_filter)
                        .hint_text("Filter plugins…")
                        .desired_width(ui.available_width() - 95.0),
                );
                if ui.button("Open Folder").clicked() {
                    let dir = downloads_dir().join("cs3-plugins");
                    let _ = std::fs::create_dir_all(&dir);
                    let _ = open::that(dir);
                }
            });
            cols[1].add_space(6.0);

            if loading {
                cols[1].horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new("Fetching repo JSON…").color(pal.muted));
                });
            }
            if let Some(e) = err {
                cols[1].colored_label(Color32::from_rgb(0xFF, 0x45, 0x3A), e);
            }
            if let Some(data) = cached {
                let pf = self.plugin_filter.trim().to_lowercase();
                ScrollArea::vertical()
                    .id_salt("plugins_list_scroll")
                    .max_height(470.0)
                    .show(&mut cols[1], |ui| {
                        for plugin in data.plugins.iter().filter(|p| {
                            pf.is_empty()
                                || p.name.to_lowercase().contains(&pf)
                                || p.internal_name.to_lowercase().contains(&pf)
                        }) {
                            Frame::new()
                                .fill(pal.card)
                                .stroke(Stroke::new(0.75, pal.border))
                                .corner_radius(CornerRadius::same(12))
                                .inner_margin(Margin::symmetric(12, 8))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.vertical(|ui| {
                                            ui.horizontal_wrapped(|ui| {
                                                ui.label(
                                                    RichText::new(&plugin.name)
                                                        .strong()
                                                        .color(pal.text),
                                                );
                                                if let Some(v) = plugin.version {
                                                    pill_badge(
                                                        ui,
                                                        &format!("v{v}"),
                                                        pal.elevated,
                                                        pal.muted,
                                                    );
                                                }
                                                if plugin.preinstalled {
                                                    pill_badge(
                                                        ui,
                                                        "MEGIX",
                                                        pal.accent.gamma_multiply(0.18),
                                                        pal.accent,
                                                    );
                                                }
                                            });
                                            if let Some(desc) = &plugin.description {
                                                if !desc.is_empty() {
                                                    ui.label(
                                                        RichText::new(desc)
                                                            .size(11.5)
                                                            .color(pal.muted),
                                                    );
                                                }
                                            }
                                            if !plugin.tv_types.is_empty() {
                                                ui.label(
                                                    RichText::new(plugin.tv_types.join(" • "))
                                                        .size(11.0)
                                                        .color(pal.muted),
                                                );
                                            }
                                        });
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if ui.small_button("Download .cs3").clicked() {
                                                let p_clone = plugin.clone();
                                                let name = plugin.name.clone();
                                                self.notify(format!("Downloading {name}…"));
                                                self.pool.spawn(move |sender| {
                                                    let result = download_plugin_file(&p_clone);
                                                    sender.send(AppEvent::PluginDownloaded {
                                                        plugin_name: name,
                                                        result,
                                                    });
                                                });
                                            }
                                        });
                                    });
                                });
                            ui.add_space(6.0);
                        }
                    });
            } else if !loading {
                empty_card(
                    &mut cols[1],
                    pal,
                    "Click Inspect or Refresh on a repository to load its plugins.",
                );
            }
        });
    }

    fn render_addons_tab(&mut self, ui: &mut egui::Ui) {
        let pal = self.palette;
        Frame::new()
            .fill(pal.card)
            .stroke(Stroke::new(0.75, pal.border))
            .corner_radius(CornerRadius::same(14))
            .inner_margin(Margin::symmetric(14, 12))
            .show(ui, |ui| {
                ui.label(
                    RichText::new("Native Desktop HTTP Addons (Stremio JSON Protocol)")
                        .strong()
                        .color(pal.text),
                );
                ui.label(
                    RichText::new(
                        "Connect any HTTP JSON addon manifest.json URL for low-memory native catalogs, metadata, and stream links directly in Rust — no JVM or Android emulator needed.",
                    )
                    .size(12.0)
                    .color(pal.muted),
                );
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        TextEdit::singleline(&mut self.addon_url_input)
                            .hint_text("https://your-addon.example/manifest.json")
                            .desired_width(400.0),
                    );
                    if ui
                        .add_enabled(
                            !self.addon_busy,
                            Button::new(RichText::new("Install Addon").strong().color(Color32::WHITE))
                                .fill(pal.accent)
                                .corner_radius(CornerRadius::same(99)),
                        )
                        .clicked()
                    {
                        let url = self.addon_url_input.trim().to_string();
                        if !url.is_empty() {
                            self.addon_busy = true;
                            self.pool.spawn(move |sender| {
                                let result = install_http_addon(&url);
                                sender.send(AppEvent::AddonInstalled { result });
                            });
                        }
                    }
                    if self.addon_busy {
                        ui.spinner();
                    }
                });
            });

        ui.add_space(10.0);
        if self.state.addons.is_empty() {
            empty_card(ui, pal, "No HTTP addons installed yet.");
            return;
        }
        let mut remove_url = None;
        for addon in &self.state.addons {
            Frame::new()
                .fill(pal.card)
                .stroke(Stroke::new(0.75, pal.border))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(format!("{} (v{})", addon.name, addon.version))
                                    .strong()
                                    .color(pal.text),
                            );
                            if !addon.description.is_empty() {
                                ui.label(RichText::new(&addon.description).size(12.0).color(pal.muted));
                            }
                            ui.label(RichText::new(&addon.manifest_url).size(11.0).color(pal.muted));
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button("Remove").clicked() {
                                remove_url = Some(addon.manifest_url.clone());
                            }
                        });
                    });
                });
            ui.add_space(6.0);
        }
        if let Some(u) = remove_url {
            self.state.addons.retain(|a| a.manifest_url != u);
            self.catalogs.remove(&ContentCategory::Addons);
            self.dirty_save = true;
        }
    }

    fn render_playlists_tab(&mut self, ui: &mut egui::Ui) {
        let pal = self.palette;
        Frame::new()
            .fill(pal.card)
            .stroke(Stroke::new(0.75, pal.border))
            .corner_radius(CornerRadius::same(14))
            .inner_margin(Margin::symmetric(14, 12))
            .show(ui, |ui| {
                ui.label(RichText::new("M3U / M3U8 Playlists").strong().color(pal.text));
                ui.label(
                    RichText::new(
                        "Import local .m3u/.m3u8 files or remote playlist URLs (supports tvg-logo, group-title, Referer, and User-Agent headers).",
                    )
                    .size(12.0)
                    .color(pal.muted),
                );
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        TextEdit::singleline(&mut self.m3u_url_input)
                            .hint_text("https://.../playlist.m3u8")
                            .desired_width(360.0),
                    );
                    if ui
                        .add_enabled(
                            !self.m3u_busy,
                            Button::new(RichText::new("Import URL").strong().color(Color32::WHITE))
                                .fill(pal.accent)
                                .corner_radius(CornerRadius::same(99)),
                        )
                        .clicked()
                    {
                        let url = self.m3u_url_input.trim().to_string();
                        if !url.is_empty() {
                            self.m3u_busy = true;
                            self.m3u_url_input.clear();
                            self.pool.spawn(move |sender| {
                                let result = load_m3u_from_url(&url);
                                sender.send(AppEvent::PlaylistLoaded { result });
                            });
                        }
                    }
                    if ui.button("Open Local File…").clicked() {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("M3U Playlist", &["m3u", "m3u8", "txt"])
                            .pick_file()
                        {
                            self.m3u_busy = true;
                            self.pool.spawn(move |sender| {
                                let result = load_m3u_from_file(&path);
                                sender.send(AppEvent::PlaylistLoaded { result });
                            });
                        }
                    }
                    if self.m3u_busy {
                        ui.spinner();
                    }
                });
            });

        ui.add_space(10.0);
        if self.state.playlists.is_empty() {
            empty_card(ui, pal, "No M3U playlists loaded yet.");
            return;
        }
        let mut remove_src = None;
        let mut browse_streams = false;
        for pl in &self.state.playlists {
            Frame::new()
                .fill(pal.card)
                .stroke(Stroke::new(0.75, pal.border))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(format!("{} ({} streams)", pl.name, pl.entries.len()))
                                    .strong()
                                    .color(pal.text),
                            );
                            ui.label(RichText::new(&pl.source).size(11.5).color(pal.muted));
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button("Remove").clicked() {
                                remove_src = Some(pl.source.clone());
                            }
                            if ui.small_button("Browse on Home").clicked() {
                                browse_streams = true;
                            }
                        });
                    });
                });
            ui.add_space(6.0);
        }
        if browse_streams {
            self.category = ContentCategory::Streams;
            self.tab = NavTab::Home;
            self.load_category(ContentCategory::Streams, true);
        }
        if let Some(s) = remove_src {
            self.state.playlists.retain(|p| p.source != s);
            self.catalogs.remove(&ContentCategory::Streams);
            self.dirty_save = true;
        }
    }

    fn render_settings(&mut self, ui: &mut egui::Ui) {
        let pal = self.palette;
        ui.heading(RichText::new("Settings").color(pal.text));
        ui.add_space(10.0);

        // Appearance (Pure Dark / AMOLED / Light / Dracula / Silent Blue + Accents)
        settings_card(ui, pal, "Appearance & Themes", |ui| {
            ui.label(RichText::new("Theme Mode").size(12.5).color(pal.muted));
            ui.horizontal_wrapped(|ui| {
                for mode in ThemeMode::ALL {
                    let selected = self.state.settings.theme == mode;
                    let btn = Button::new(
                        RichText::new(mode.label())
                            .strong()
                            .color(if selected { Color32::WHITE } else { pal.text }),
                    )
                    .fill(if selected { pal.accent } else { pal.elevated })
                    .stroke(Stroke::new(0.75, if selected { pal.accent } else { pal.border }))
                    .corner_radius(CornerRadius::same(99));
                    if ui.add(btn).clicked() {
                        self.state.settings.theme = mode;
                        self.dirty_save = true;
                    }
                }
            });

            ui.add_space(10.0);
            ui.label(RichText::new("Accent Color").size(12.5).color(pal.muted));
            ui.horizontal_wrapped(|ui| {
                for preset in AccentPreset::ALL {
                    let [r, g, b] = preset.rgb();
                    let swatch = Color32::from_rgb(r, g, b);
                    let selected = self.state.settings.accent == preset;
                    let btn = Button::new(
                        RichText::new(preset.label())
                            .size(12.0)
                            .color(if selected { Color32::WHITE } else { pal.text }),
                    )
                    .fill(if selected { swatch } else { pal.elevated })
                    .stroke(Stroke::new(if selected { 1.5 } else { 0.75 }, swatch))
                    .corner_radius(CornerRadius::same(99));
                    if ui.add(btn).clicked() {
                        self.state.settings.accent = preset;
                        self.dirty_save = true;
                    }
                }
            });
        });
        ui.add_space(10.0);

        // External Player
        settings_card(ui, pal, "Video Player (Low Memory External Playback)", |ui| {
            ui.label(RichText::new(self.players.summary()).size(12.0).color(pal.muted));
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                for pref in PlayerPreference::ALL {
                    let selected = self.state.settings.player == pref;
                    if ui
                        .add(
                            Button::new(
                                RichText::new(pref.label())
                                    .size(12.0)
                                    .color(if selected { Color32::WHITE } else { pal.text }),
                            )
                            .fill(if selected { pal.accent } else { pal.elevated })
                            .corner_radius(CornerRadius::same(99)),
                        )
                        .clicked()
                    {
                        self.state.settings.player = pref;
                        self.dirty_save = true;
                    }
                }
            });
            if self.state.settings.player == PlayerPreference::Custom {
                ui.add_space(6.0);
                if ui
                    .add(
                        TextEdit::singleline(&mut self.state.settings.custom_player_path)
                            .hint_text("/usr/bin/mpv or C:\\mpv\\mpv.exe")
                            .desired_width(360.0),
                    )
                    .changed()
                {
                    self.dirty_save = true;
                }
            }
            ui.add_space(6.0);
            if ui.button("Re-detect Players").clicked() {
                self.players = DetectedPlayers::detect();
                self.notify(self.players.summary());
            }
        });
        ui.add_space(10.0);

        // Low-memory diagnostics & controls
        settings_card(ui, pal, "Memory & Performance", |ui| {
            let rss_text = self
                .rss_bytes
                .map(format_bytes)
                .unwrap_or_else(|| "N/A".into());
            ui.label(
                RichText::new(format!(
                    "Process RAM (RSS): {rss_text}   •   Poster Cache: {} ({} images)",
                    format_bytes(self.images.used_bytes() as u64),
                    self.images.count()
                ))
                .strong()
                .color(pal.text),
            );
            ui.add_space(4.0);
            let mut limit = self.state.settings.max_image_cache_mb;
            if ui
                .add(egui::Slider::new(&mut limit, 8..=128).text("Max Poster Cache (MB)"))
                .changed()
            {
                self.state.settings.max_image_cache_mb = limit;
                self.images.set_limit_mb(limit);
                self.dirty_save = true;
            }
            if ui
                .checkbox(
                    &mut self.state.settings.prefer_low_ram_cards,
                    "Ultra-Low-RAM mode (skip downloading poster thumbnails)",
                )
                .changed()
            {
                self.dirty_save = true;
            }
            ui.horizontal(|ui| {
                if ui.button("Clear Poster Cache").clicked() {
                    self.images.clear();
                    self.notify("Cleared poster image cache");
                }
                if ui.button("Show Welcome Guide").clicked() {
                    self.state.settings.show_guide_banner = true;
                    self.dirty_save = true;
                    self.tab = NavTab::Home;
                }
            });
        });
        ui.add_space(10.0);

        // Support & Updates
        settings_card(ui, pal, "Support & Updates", |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!("Stream Any Desktop v{APP_VERSION} • Rust + egui (Glow)"))
                        .color(pal.text),
                );
                if ui.button("Show Support UPI QR").clicked() {
                    self.show_support = true;
                }
                if ui
                    .add_enabled(!self.update_checking, Button::new("Check GitHub Releases"))
                    .clicked()
                {
                    self.update_checking = true;
                    self.update_error = None;
                    self.pool.spawn(move |sender| {
                        sender.send(AppEvent::UpdateChecked {
                            result: check_github_update(),
                        });
                    });
                }
                if ui.button("Open Releases").clicked() {
                    let _ = open::that(GITHUB_RELEASES_URL);
                }
                if self.update_checking {
                    ui.spinner();
                }
            });
            if let Some(info) = &self.update_info {
                ui.add_space(4.0);
                let msg = if info.has_newer {
                    format!("Update available: {} (current v{APP_VERSION})", info.tag_name)
                } else {
                    format!("Up to date (latest: {})", info.tag_name)
                };
                ui.horizontal(|ui| {
                    ui.label(RichText::new(msg).color(pal.accent));
                    if info.has_newer && ui.button("Open Release").clicked() {
                        let _ = open::that(&info.html_url);
                    }
                });
            }
            if let Some(err) = &self.update_error {
                ui.colored_label(Color32::from_rgb(0xFF, 0x9F, 0x0A), err);
            }
        });
    }

    fn render_media_grid(&mut self, ui: &mut egui::Ui, items: &[MediaItem]) {
        let pal = self.palette;
        let card_w = 172.0_f32;
        let spacing = 12.0_f32;
        let avail = ui.available_width();
        let cols = ((avail + spacing) / (card_w + spacing)).floor().max(1.0) as usize;
        let actual_w = ((avail - spacing * (cols as f32 - 1.0)) / cols as f32).max(130.0);
        let poster_h = actual_w * 1.38;

        for row in items.chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(spacing, spacing);
                for item in row {
                    let frame_resp = Frame::new()
                        .fill(pal.card)
                        .stroke(Stroke::new(0.75, pal.border))
                        .corner_radius(CornerRadius::same(16))
                        .inner_margin(Margin::same(8))
                        .show(ui, |ui| {
                            ui.set_width(actual_w - 16.0);
                            let poster_size = Vec2::new(actual_w - 16.0, poster_h);
                            let tex = if !self.state.settings.prefer_low_ram_cards {
                                item.poster_url
                                    .as_deref()
                                    .and_then(|u| self.images.get_or_fetch(u, &self.pool))
                            } else {
                                None
                            };
                            if let Some(texture) = tex {
                                ui.add(
                                    egui::Image::new(texture)
                                        .fit_to_exact_size(poster_size)
                                        .corner_radius(CornerRadius::same(11)),
                                );
                            } else {
                                let (rect, _) =
                                    ui.allocate_exact_size(poster_size, egui::Sense::hover());
                                ui.painter().rect_filled(
                                    rect,
                                    CornerRadius::same(11),
                                    pal.elevated,
                                );
                                ui.painter().text(
                                    rect.center(),
                                    Align2::CENTER_CENTER,
                                    item.kind.label(),
                                    egui::FontId::proportional(13.0),
                                    pal.muted,
                                );
                            }

                            ui.add_space(6.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&item.title)
                                        .size(13.0)
                                        .strong()
                                        .color(pal.text),
                                )
                                .truncate(),
                            );
                            let mut meta = Vec::new();
                            if let Some(y) = &item.year {
                                meta.push(y.as_str());
                            }
                            if let Some(r) = &item.rating {
                                meta.push(r.as_str());
                            }
                            if meta.is_empty() {
                                meta.push(item.source.as_str());
                            }
                            ui.add(
                                egui::Label::new(
                                    RichText::new(meta.join(" • "))
                                        .size(11.5)
                                        .color(pal.muted),
                                )
                                .truncate(),
                            );
                        });
                    let interact = frame_resp.response.interact(egui::Sense::click());
                    if interact.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        ui.painter().rect_stroke(
                            frame_resp.response.rect,
                            CornerRadius::same(16),
                            Stroke::new(1.5, pal.accent),
                            StrokeKind::Inside,
                        );
                    }
                    if interact.clicked() {
                        self.open_detail(item.clone());
                    }
                }
            });
            ui.add_space(spacing);
        }
    }

    fn render_floating_glass_nav(&mut self, ctx: &Context) {
        let pal = self.palette;
        let capsule_w = 490.0_f32.min(ctx.content_rect().width() - 28.0);
        let capsule_h = 56.0_f32;

        Area::new(Id::unique("liquid_glass_bottom_nav"))
            .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -14.0))
            .order(Order::Foreground)
            .show(ctx, |ui| {
                let outer = Frame::new()
                    .fill(pal.glass_fill)
                    .stroke(Stroke::new(1.2, pal.glass_outer_rim))
                    .corner_radius(CornerRadius::same(99))
                    .shadow(Shadow {
                        offset: [0, 8],
                        blur: 24,
                        spread: 0,
                        color: Color32::from_rgba_unmultiplied(0, 0, 0, 125),
                    })
                    .inner_margin(Margin::symmetric(8, 5));

                outer.show(ui, |ui| {
                    ui.set_min_size(Vec2::new(capsule_w, capsule_h - 10.0));
                    let rect = ui.max_rect();
                    // Subtle dark inner total-internal-reflection rim
                    ui.painter().rect_stroke(
                        rect.shrink(1.5),
                        CornerRadius::same(99),
                        Stroke::new(1.5, pal.glass_inner_rim),
                        StrokeKind::Inside,
                    );

                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(4.0, 0.0);
                        let tabs = [
                            (NavTab::Home, "Home"),
                            (NavTab::Search, "Search"),
                            (NavTab::Library, "Library"),
                            (NavTab::Extensions, "Extensions"),
                            (NavTab::Settings, "Settings"),
                        ];
                        let item_w = ((capsule_w - 16.0 - 16.0) / tabs.len() as f32).max(60.0);
                        for (t, label) in tabs {
                            let active = self.tab == t;
                            let btn = Button::new(
                                RichText::new(label)
                                    .size(13.0)
                                    .strong()
                                    .color(if active {
                                        if pal.is_light { Color32::BLACK } else { Color32::WHITE }
                                    } else {
                                        pal.muted
                                    }),
                            )
                            .fill(if active {
                                pal.glass_active_pill
                            } else {
                                Color32::TRANSPARENT
                            })
                            .stroke(if active {
                                Stroke::new(0.75, pal.glass_outer_rim.gamma_multiply(0.55))
                            } else {
                                Stroke::NONE
                            })
                            .corner_radius(CornerRadius::same(99))
                            .min_size(Vec2::new(item_w, 40.0));
                            if ui.add(btn).clicked() {
                                self.tab = t;
                            }
                        }
                    });
                });
            });
    }

    fn render_detail_modal(&mut self, ctx: &Context) {
        let Some(d) = self.detail.as_ref() else {
            return;
        };
        let pal = self.palette;
        let item = d.item.clone();
        let description = d.description.clone();
        let episodes = d.episodes.clone();
        let streams = d.streams.clone();
        let loading = d.loading;
        let error = d.error.clone();

        let mut open = true;
        let mut play_req: Option<StreamLink> = None;
        let mut status_req: Option<LibraryStatus> = None;
        let mut resolve_addons_req = false;

        egui::Window::new(&item.title)
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(680.0)
            .max_height(560.0)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .frame(
                Frame::new()
                    .fill(pal.surface)
                    .stroke(Stroke::new(1.0, pal.border))
                    .corner_radius(CornerRadius::same(22))
                    .inner_margin(Margin::same(18)),
            )
            .show(ctx, |ui| {
                ScrollArea::vertical().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let poster_size = Vec2::new(130.0, 185.0);
                        let tex = if !self.state.settings.prefer_low_ram_cards {
                            item.poster_url
                                .as_deref()
                                .and_then(|u| self.images.get_or_fetch(u, &self.pool))
                        } else {
                            None
                        };
                        if let Some(t) = tex {
                            ui.add(
                                egui::Image::new(t)
                                    .fit_to_exact_size(poster_size)
                                    .corner_radius(CornerRadius::same(12)),
                            );
                        }
                        ui.add_space(10.0);
                        ui.vertical(|ui| {
                            ui.horizontal_wrapped(|ui| {
                                pill_badge(ui, item.kind.label(), pal.accent.gamma_multiply(0.18), pal.accent);
                                pill_badge(ui, &item.source, pal.elevated, pal.muted);
                                if let Some(y) = &item.year {
                                    pill_badge(ui, y, pal.elevated, pal.text);
                                }
                                if let Some(r) = &item.rating {
                                    pill_badge(ui, r, pal.elevated, pal.text);
                                }
                            });
                            if !item.genres.is_empty() {
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(item.genres.join(" • "))
                                        .size(12.0)
                                        .color(pal.muted),
                                );
                            }
                            ui.add_space(8.0);
                            if let Some(desc) = &description {
                                ui.label(RichText::new(desc).size(12.5).color(pal.text));
                            }
                            ui.add_space(10.0);
                            let current = self.library_status_for(&item.id);
                            ui.horizontal_wrapped(|ui| {
                                for s in LibraryStatus::ALL {
                                    let active = current == Some(s);
                                    if ui
                                        .add(
                                            Button::new(
                                                RichText::new(s.label())
                                                    .size(11.5)
                                                    .color(if active { Color32::WHITE } else { pal.text }),
                                            )
                                            .fill(if active { pal.accent } else { pal.elevated })
                                            .corner_radius(CornerRadius::same(99)),
                                        )
                                        .clicked()
                                    {
                                        status_req = Some(s);
                                    }
                                }
                            });
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                if !self.state.addons.is_empty()
                                    && ui.button("Query HTTP Addons for Streams").clicked()
                                {
                                    resolve_addons_req = true;
                                }
                                if let Some(ext) = &item.external_url {
                                    if ui.button("Open Info Page").clicked() {
                                        let _ = open::that(ext);
                                    }
                                }
                            });
                        });
                    });

                    ui.add_space(12.0);
                    ui.separator();
                    ui.add_space(6.0);
                    ui.label(RichText::new("Playable Streams").strong().color(pal.text));
                    if loading {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(RichText::new("Loading episodes & streams…").color(pal.muted));
                        });
                    }
                    if let Some(e) = error {
                        ui.colored_label(Color32::from_rgb(0xFF, 0x9F, 0x0A), e);
                    }
                    if streams.is_empty() && !loading {
                        ui.label(
                            RichText::new(
                                "No direct stream links attached yet. Install a compatible HTTP JSON addon under Extensions or use Quick Play to launch any stream URL.",
                            )
                            .size(12.0)
                            .color(pal.muted),
                        );
                    }
                    for s in &streams {
                        Frame::new()
                            .fill(pal.card)
                            .stroke(Stroke::new(0.75, pal.border))
                            .corner_radius(CornerRadius::same(12))
                            .inner_margin(Margin::symmetric(12, 8))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.label(
                                            RichText::new(&s.title)
                                                .strong()
                                                .size(12.5)
                                                .color(pal.text),
                                        );
                                        let q = s.quality.as_deref().unwrap_or("");
                                        ui.label(
                                            RichText::new(format!("{} {q}", s.source_name))
                                                .size(11.0)
                                                .color(pal.muted),
                                        );
                                    });
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui
                                            .add(
                                                Button::new(
                                                    RichText::new("Play")
                                                        .strong()
                                                        .color(Color32::WHITE),
                                                )
                                                .fill(pal.accent)
                                                .corner_radius(CornerRadius::same(99)),
                                            )
                                            .clicked()
                                        {
                                            play_req = Some(s.clone());
                                        }
                                    });
                                });
                            });
                        ui.add_space(4.0);
                    }

                    if !episodes.is_empty() {
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new(format!("Episodes ({})", episodes.len()))
                                .strong()
                                .color(pal.text),
                        );
                        ui.add_space(4.0);
                        for ep in episodes.iter().take(60) {
                            let label = match (ep.season, ep.episode) {
                                (Some(s), Some(e)) => format!("S{s:02}E{e:02} — {}", ep.title),
                                (_, Some(e)) => format!("Ep {e} — {}", ep.title),
                                _ => ep.title.clone(),
                            };
                            Frame::new()
                                .fill(pal.card)
                                .stroke(Stroke::new(0.5, pal.hairline))
                                .corner_radius(CornerRadius::same(10))
                                .inner_margin(Margin::symmetric(10, 6))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(label).size(12.0).color(pal.text));
                                        if let Some(date) = &ep.air_date {
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    ui.label(
                                                        RichText::new(date)
                                                            .size(11.0)
                                                            .color(pal.muted),
                                                    );
                                                },
                                            );
                                        }
                                    });
                                });
                            ui.add_space(3.0);
                        }
                    }
                });
            });

        if !open {
            self.detail = None;
        }
        if let Some(s) = status_req {
            self.set_library_status(item.clone(), s);
        }
        if let Some(link) = play_req {
            self.play_link(&link, Some(&item));
        }
        if resolve_addons_req {
            let addons = self.state.addons.clone();
            let raw_id = item
                .id
                .strip_prefix("imdb:")
                .unwrap_or(&item.id)
                .to_string();
            let mtype = match item.kind {
                MediaKind::Series => "series",
                _ => "movie",
            };
            let item_id = item.id.clone();
            self.notify("Querying installed HTTP addons…");
            self.pool.spawn(move |sender| {
                let streams = fetch_addon_streams(&addons, mtype, &raw_id);
                sender.send(AppEvent::StreamsLoaded {
                    item_id,
                    streams: Ok(streams),
                });
            });
        }
    }

    fn render_support_modal(&mut self, ctx: &Context) {
        if !self.show_support {
            return;
        }
        let pal = self.palette;
        let mut open = true;
        egui::Window::new("Support Stream Any")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .frame(
                Frame::new()
                    .fill(pal.surface)
                    .stroke(Stroke::new(1.0, pal.border))
                    .corner_radius(CornerRadius::same(24))
                    .inner_margin(Margin::same(22)),
            )
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new("Scan to Support via UPI")
                            .size(16.0)
                            .strong()
                            .color(pal.text),
                    );
                    ui.add_space(10.0);
                    if let Some((dim, bits)) = &self.qr_matrix {
                        let cell = 5.0_f32;
                        let pad = 12.0_f32;
                        let total = (*dim as f32) * cell + pad * 2.0;
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::splat(total), egui::Sense::hover());
                        ui.painter()
                            .rect_filled(rect, CornerRadius::same(16), Color32::WHITE);
                        for y in 0..*dim {
                            for x in 0..*dim {
                                if bits[y * *dim + x] {
                                    let r = Rect::from_min_size(
                                        Pos2::new(
                                            rect.min.x + pad + x as f32 * cell,
                                            rect.min.y + pad + y as f32 * cell,
                                        ),
                                        Vec2::splat(cell + 0.35),
                                    );
                                    ui.painter().rect_filled(r, CornerRadius::ZERO, Color32::BLACK);
                                }
                            }
                        }
                    }
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(SUPPORT_UPI_ID)
                            .strong()
                            .size(15.0)
                            .color(pal.accent),
                    );
                    ui.add_space(8.0);
                    if ui.button("Copy UPI ID").clicked() {
                        ui.ctx().copy_text(SUPPORT_UPI_ID.to_string());
                        self.notify("Copied UPI ID to clipboard");
                    }
                });
            });
        if !open {
            self.show_support = false;
        }
    }

    fn render_toast(&mut self, ctx: &Context) {
        let Some((msg, shown_at)) = self.toast.clone() else {
            return;
        };
        if shown_at.elapsed() > Duration::from_secs(3) {
            self.toast = None;
            return;
        }
        let pal = self.palette;
        Area::new(Id::unique("stream_any_toast"))
            .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 62.0))
            .order(Order::Tooltip)
            .show(ctx, |ui| {
                Frame::new()
                    .fill(pal.elevated)
                    .stroke(Stroke::new(1.0, pal.border))
                    .corner_radius(CornerRadius::same(99))
                    .inner_margin(Margin::symmetric(16, 8))
                    .show(ui, |ui| {
                        ui.label(RichText::new(msg).size(12.5).strong().color(pal.text));
                    });
            });
        ctx.request_repaint_after(Duration::from_millis(250));
    }
}

impl eframe::App for StreamAnyApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.drain_events(&ctx);
        self.sync_theme(&ctx);

        if self.last_rss_poll.elapsed() > Duration::from_secs(2) {
            self.rss_bytes = process_rss_bytes();
            self.last_rss_poll = Instant::now();
        }

        let pal = self.palette;
        egui::CentralPanel::default()
            .frame(Frame::new().fill(pal.bg))
            .show(ui, |ui| {
                self.render_top_header(ui);

                ScrollArea::vertical()
                    .id_salt("main_content_scroll")
                    .show(ui, |ui| {
                        Frame::new()
                            .inner_margin(Margin {
                                left: 18,
                                right: 18,
                                top: 14,
                                bottom: 96, // Space above floating Liquid Glass capsule
                            })
                            .show(ui, |ui| match self.tab {
                                NavTab::Home => self.render_home(ui),
                                NavTab::Search => self.render_search(ui),
                                NavTab::Library => self.render_library(ui),
                                NavTab::Extensions => self.render_extensions(ui),
                                NavTab::Settings => self.render_settings(ui),
                            });
                    });
            });

        self.render_floating_glass_nav(&ctx);
        self.render_detail_modal(&ctx);
        self.render_support_modal(&ctx);
        self.render_toast(&ctx);

        if self.dirty_save {
            if save_state(&self.state).is_ok() {
                self.dirty_save = false;
            }
        }
    }
}

fn pill_badge(ui: &mut egui::Ui, text: &str, bg: Color32, fg: Color32) {
    Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(99))
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(10.5).strong().color(fg));
        });
}

fn empty_card(ui: &mut egui::Ui, pal: Palette, msg: &str) {
    Frame::new()
        .fill(pal.card)
        .stroke(Stroke::new(0.75, pal.border))
        .corner_radius(CornerRadius::same(16))
        .inner_margin(Margin::symmetric(20, 22))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(msg).color(pal.muted));
            });
        });
}

fn settings_card(
    ui: &mut egui::Ui,
    pal: Palette,
    title: &str,
    content: impl FnOnce(&mut egui::Ui),
) {
    Frame::new()
        .fill(pal.card)
        .stroke(Stroke::new(0.75, pal.border))
        .corner_radius(CornerRadius::same(18))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).size(15.0).strong().color(pal.text));
            ui.add_space(6.0);
            content(ui);
        });
}

fn load_logo_texture(ctx: &Context) -> Option<egui::TextureHandle> {
    let bytes = include_bytes!("../assets/icon-linux.png");
    let img = image::load_from_memory(bytes).ok()?.resize(64, 64, image::imageops::FilterType::Triangle).into_rgba8();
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
