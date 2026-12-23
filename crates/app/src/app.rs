//! Main window: layout, dialogs and the widget wiring that dispatches the
//! user's actions into [`crate::backend`].
//!
//! Layout (per the reference screenshots):
//!   • Top toolbar: app logo on the left + icon-buttons (each with a small
//!     drop-down of related operations) on the right.
//!   • Category row: Movies | TV shows | Movie sets.
//!   • Central left pane: a plain list for Movies, a **tree** for TV shows
//!     (show → seasons → episodes) and for Movie sets (set → member titles).
//!   • Central right pane: a five-tab view (Movies, TV) or 3-tab view
//!     (Movie sets). The Artwork tab groups items by language.
//!   • Bottom status bar with library stats, selection summary, and memory.

use std::collections::HashSet;

use egui::{Color32, CornerRadius};

use crate::model::{Category, PanelTab, Row, SortField};

/// GPU-side icons we rasterise at startup from `assets/png/*.png`.
/// Each is a `(name, width, height, texture_handle)` tuple; widgets
/// look them up by name when drawing a button or selector row.
#[derive(Clone)]
pub struct Icons {
    pub map: std::collections::HashMap<&'static str, egui::TextureHandle>,
}

impl Icons {
    /// The GPU texture id for `name`, for direct painter use. `None` if absent.
    pub fn tex_id(&self, name: &str) -> Option<epaint::TextureId> {
        Some(self.map.get(name)?.id())
    }

    /// Build an `egui::Image` widget at a given pixel size from the
    /// named texture. Returns `None` if the texture wasn't registered.
    pub fn image(&self, name: &str, size: f32) -> Option<egui::Image<'_>> {
        let handle = self.map.get(name)?;
        Some(
            egui::Image::from_texture(handle)
                .max_size(egui::vec2(size, size))
                .maintain_aspect_ratio(true),
        )
    }

    /// Load every icon PNG into textures and return a shared `Icons` registry.
    /// Each PNG is embedded at compile time and decoded on the fly with the
    /// `image` crate; egui uploads the result as a `TextureHandle` that
    /// widgets can reference by name.
    pub fn preload(ctx: &egui::Context) -> Self {
        let mut map = std::collections::HashMap::new();
        Self::register(ctx, &mut map, "refresh",         include_bytes!("../assets/png/refresh.png"));
        Self::register(ctx, &mut map, "search",          include_bytes!("../assets/png/search.png"));
        Self::register(ctx, &mut map, "edit",            include_bytes!("../assets/png/edit.png"));
        Self::register(ctx, &mut map, "rename",          include_bytes!("../assets/png/rename.png"));
        Self::register(ctx, &mut map, "new_set",         include_bytes!("../assets/png/new_set.png"));
        Self::register(ctx, &mut map, "help",            include_bytes!("../assets/png/help.png"));
        Self::register(ctx, &mut map, "add",             include_bytes!("../assets/png/add.png"));
        Self::register(ctx, &mut map, "remove",          include_bytes!("../assets/png/remove.png"));
        Self::register(ctx, &mut map, "close",           include_bytes!("../assets/png/close.png"));
        Self::register(ctx, &mut map, "nfo",             include_bytes!("../assets/png/nfo.png"));
        Self::register(ctx, &mut map, "play_folder",     include_bytes!("../assets/png/play_folder.png"));
        Self::register(ctx, &mut map, "category_movies", include_bytes!("../assets/png/category_movies.png"));
        Self::register(ctx, &mut map, "category_tv",     include_bytes!("../assets/png/category_tv.png"));
        Self::register(ctx, &mut map, "category_sets",   include_bytes!("../assets/png/category_sets.png"));
        Self { map }
    }

    fn register(ctx: &egui::Context, map: &mut std::collections::HashMap<&'static str, egui::TextureHandle>, name: &'static str, bytes: &[u8]) {
        if let Ok(img) = image::load_from_memory(bytes) {
            let rgba = img.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            let color_image = epaint::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
            map.insert(name, ctx.load_texture(name, color_image, Default::default()));
        }
    }
}

/// Category → icon name.
pub fn icon_for_category(c: Category) -> &'static str {
    match c {
        Category::Movies    => "category_movies",
        Category::TvShows   => "category_tv",
        Category::MovieSets => "category_sets",
    }
}

// ── palette (dark neutral, per the reference shots) ─────────────────────
const BG: Color32       = Color32::from_rgb(36, 39, 44);
const PANEL: Color32    = Color32::from_rgb(45, 49, 56);
const PANEL_HI: Color32 = Color32::from_rgb(60, 65, 74);
const EDGE: Color32     = Color32::from_rgb(24, 26, 30);
const TEXT: Color32     = Color32::from_rgb(222, 226, 232);
const TEXT_DIM: Color32 = Color32::from_rgb(150, 156, 166);
const ACCENT: Color32   = Color32::from_rgb(76, 148, 228);
const ROW_SEL: Color32  = Color32::from_rgb(52, 78, 118);
const THUMB: Color32    = Color32::from_rgb(64, 70, 80);

pub fn install_visuals(ctx: &egui::Context) {
    ctx.global_style_mut(|s| {
        let mut v = egui::Visuals::dark();
        v.window_fill          = BG;
        v.panel_fill           = BG;
        v.window_stroke        = egui::Stroke::new(1.0f32, EDGE);
        v.override_text_color  = Some(TEXT);
        v.selection.bg_fill    = ROW_SEL;
        v.selection.stroke     = egui::Stroke::new(1.0f32, ACCENT);
        v.hyperlink_color      = ACCENT;

        let base = egui::style::WidgetVisuals {
            weak_bg_fill: PANEL,
            bg_fill:      PANEL,
            fg_stroke:    egui::Stroke::new(1.0f32, TEXT),
            bg_stroke:    egui::Stroke::new(1.0f32, EDGE),
            corner_radius: CornerRadius::same(3),
            expansion:    0.0f32,
        };
        let hov = egui::style::WidgetVisuals {
            weak_bg_fill: PANEL_HI,
            bg_fill:      PANEL_HI,
            fg_stroke:    egui::Stroke::new(1.0f32, TEXT),
            bg_stroke:    egui::Stroke::new(1.0f32, ACCENT),
            corner_radius: CornerRadius::same(3),
            expansion:    0.0f32,
        };
        let act = egui::style::WidgetVisuals {
            weak_bg_fill: ROW_SEL,
            bg_fill:      ROW_SEL,
            fg_stroke:    egui::Stroke::new(1.0f32, TEXT),
            bg_stroke:    egui::Stroke::new(1.0f32, ACCENT),
            corner_radius: CornerRadius::same(3),
            expansion:    0.0f32,
        };
        v.widgets.noninteractive = base;
        v.widgets.inactive       = base;
        v.widgets.hovered        = hov;
        v.widgets.active         = act;

        s.visuals = v;
        s.wrap_mode = Some(egui::TextWrapMode::Truncate);
        s.spacing.item_spacing   = egui::vec2(5.0, 4.0);
        s.spacing.button_padding = egui::vec2(8.0, 3.0);
    });
}

// ── state ──────────────────────────────────────────────────────────────

/// A tree node we keep track of for expand/collapse state.
#[derive(Hash, PartialEq, Eq, Clone, Copy, Debug)]
pub enum Node {
    Show(u64),
    Season(u64, u32),
    #[allow(dead_code)] // reserved for per-episode expand state
    Episode(u64, u32, u32),
    Set(u64),
    Member(u64, usize),
}

impl Node {
    /// A unique widget id for this node (used as the row's click target so
    /// egui's duplicate-id check never fires for identically-named rows).
    pub fn as_id(&self) -> egui::Id {
        let tag: u64 = match self {
            Node::Show(_) => 1,
            Node::Season(_, _) => 2,
            Node::Episode(_, _, _) => 3,
            Node::Set(_) => 4,
            Node::Member(_, _) => 5,
        };
        let payload: u64 = match self {
            Node::Show(a) => *a,
            Node::Season(a, b) => (*a).wrapping_mul(31).wrapping_add(*b as u64),
            Node::Episode(a, b, c) => (*a).wrapping_mul(31).wrapping_add(*b as u64).wrapping_mul(31).wrapping_add(*c as u64),
            Node::Set(a) => *a,
            Node::Member(a, b) => (*a).wrapping_mul(31).wrapping_add(*b as u64),
        };
        egui::Id::unique(format!("node:{tag}:{payload:#x}"))
    }
}

#[allow(dead_code)] // several provider-toggle fields are UI state the backend gates on API keys instead
pub struct App {
    pub icons: Icons,
    /// Artwork images decoded from disk, keyed by file path.
    pub image_cache: std::collections::HashMap<String, egui::TextureHandle>,
    pub category: Category,
    pub panel: PanelTab,
    /// Where the tmm-storage JSON database lives (movies/, tvshows/, media_files/).
    pub storage_dir: std::path::PathBuf,
    pub rows: Vec<Row>,
    pub selected: u64,
    /// The episode of the selected TV show (season number, 1-based index
    /// into that season's episodes), shown in the Details pane. `None` =
    /// the show itself is selected.
    pub sel_episode: Option<(u32, usize)>,
    /// The member of the selected Movie set (1-based index into
    /// `members`/`member_details`), shown in the Details pane.
    pub sel_member: Option<usize>,
    pub multi: HashSet<u64>,
    /// Job 10: which column the main list is sorted by.
    pub list_sort: SortField,
    /// Job 10: ascending (false) or descending sort direction.
    pub list_sort_asc: bool,
    pub search: String,
    pub filter: String,
    pub status: String,
    pub expanded: HashSet<Node>,

    // dialogs
    /// Job 19: which toolbar slot's action menu is open (its icon name —
    /// "refresh", "search", "edit", …) — `None` when all are closed.
    pub toolbar_open_menu: Option<String>,
    /// Job 26: the right-click context menu on the media list. `Some(pos)`
    /// is the screen position where the pointer was when the user
    /// right-clicked a row; `None` when it's closed.
    pub ctx_menu_at: Option<egui::Pos2>,
    pub opts_open: bool,
    pub opt_source: String,
    /// Job 21: movie library folders are a list, like the TV-show folders.
    /// Persisted as `settings.json` (see [`crate::settings`]).
    pub opt_folder: Vec<String>,
    pub opt_tv_folders: Vec<String>,
    pub opt_tvdb: bool,
    pub opt_imdb: bool,
    pub opt_tmdb: bool,
    /// Providers that don't need an API key (default on when relevant).
    pub opt_ofdb: bool,
    pub opt_omdb: bool,
    pub opt_moviemeter: bool,
    pub opt_mpdbtv: bool,
    pub opt_tvmaze: bool,
    pub opt_anidb: bool,
    pub opt_animeofflinedb: bool,
    pub opt_fernsehserien: bool,
    pub opt_omdb_tv: bool,
    pub opt_thetvdb: bool,
    pub opt_thesportsdb: bool,
    pub opt_language: String,
    pub opt_artwork: bool,
    pub opt_subtitles: bool,
    pub opt_trailers: bool,
    pub opt_adult: bool,
    /// TMDB API key (from Options). Passed to the real scraper on search.
    pub opt_tmdb_key: String,
    /// Per-provider API keys (from Options). Empty means the provider is
    /// treated as "needs a key but none set" and skipped by the universal
    /// facade.
    pub opt_omdb_key: String,
    pub opt_moviemeter_key: String,
    pub opt_trakt_key: String,
    pub opt_tvdb_key: String,
    pub opt_fanarttv_key: String,
    pub opt_subdl_key: String,
    pub opt_opensubtitles_key: String,
    pub opt_opensubtitles_com_key: String,
    pub opt_mdblist_key: String,
    pub opt_thesportsdb_key: String,
    pub opt_anidb_key: String,
    pub add_open: bool,
    pub add_title: String,
    pub add_year: String,
    pub del_open: bool,
    /// Export-list dialog (Job 28: CSV/M3U/JMTE export of the selection).
    pub export_open: bool,
    pub export_path: String,
    pub export_format: usize,

    // ── Bulk edit dialog (Java: MovieBulkEditAction / BulkEditDialog) ──
    /// Open flag for the Bulk-edit window (Edit → Bulk edit).
    pub bulk_open: bool,
    /// Which fields the bulk edit applies to (unapplied fields untouched).
    pub bulk_year: bool,
    pub bulk_language: bool,
    pub bulk_genres: bool,
    pub bulk_watched: bool,
    pub bulk_rating: bool,
    /// Working values.
    pub bulk_year_value: String,
    pub bulk_language_value: String,
    pub bulk_genres_value: String,
    pub bulk_watched_value: bool,
    pub bulk_rating_value: String,

    // ── Rename preview dialog (Job 18: Java MovieRenamePreviewAction) ──
    /// Open flag for the "Preview rename" window.
    pub rename_preview_open: bool,
    /// One line of the preview table (one per movie / TV show).
    pub rename_preview_rows: Vec<crate::model::RenamePreviewEntry>,
    /// The real action to run when the user presses "Apply"
    /// ("Rename video" / "Rename subs").
    pub rename_preview_action: String,
    /// Selected row of the preview table (drives the per-entry details pane).
    pub rename_preview_selected: usize,
    /// Row indices (into `rename_preview_rows`) checked by the user — the
    /// "Rename" button applies only these.
    pub rename_preview_checked: HashSet<usize>,
    /// "Hide unchanged files" filter (Java `renamer.hideunchanged`).
    pub rename_preview_hide_unchanged: bool,
    /// Per-entry preview details (one per checked movie / TV show), in the
    /// same order as the preview was generated: old folder, new folder,
    /// data source.
    pub rename_preview_details: Vec<crate::model::RenamePreviewDetail>,
    /// Row ids (into `rows`) of the checked preview entries; the real
    /// rename ("Preview rename" action) is scoped to exactly these.
    pub rename_preview_scope: Option<HashSet<u64>>,

    // ── Subtitle search (Job 27) ─────────────────────────────────────
    /// Open flag for the Subtitle search window.
    pub subs_open: bool,
    /// The query the subtitle search runs on (prefilled with the selection).
    pub subs_query: String,
    /// IMDb id of the selected entry, when it has one — providers that
    /// support id lookup give far better results with it.
    pub subs_imdb_id: String,
    /// Per-provider results; a provider with an `error` contributed nothing.
    pub subs_results: Vec<crate::backend::SubtitleProviderResult>,
    /// Status of the last subtitle download ("", or a short summary line).
    pub subs_download_status: String,
    /// Whether a search has been run at least once (so the dialog can show
    /// "no results yet" vs "no results").
    pub subs_searched: bool,

    // ── Edit cast dialog ──────────────────────────────────────────────
    /// Open flag for the Edit cast window (Edit → Edit cast).
    pub cast_open: bool,
    /// Working copy of the selected entry's people (person-edit panel of
    /// the Java movie/show editor).
    pub cast_entries: Vec<crate::model::CastEntry>,
    /// The entry being edited: its Row id, uuid, category + title.
    pub cast_row_id: u64,
    pub cast_uuid: String,
    pub cast_category: crate::model::Category,
    pub cast_title: String,
    /// "Add person" form: name, role, person type.
    pub cast_add_name: String,
    pub cast_add_role: String,
    pub cast_add_type: String,
    /// Index of the currently selected person row.
    pub cast_selected: usize,

    // ── Edit files dialog (Java MediaFileEditorPanel) ─────────────────
    pub files_open: bool,
    /// Working copy of the entry's media-file records.
    pub files_entries: Vec<crate::model::FileEntry>,
    /// The entry being edited: uuid + title (Save uses the uuid as the
    /// media-file parent id).
    pub files_uuid: String,
    pub files_title: String,
    /// Index of the currently selected file row.
    pub files_selected: usize,

    // ── Edit details dialog ───────────────────────────────────────────
    /// Open flag for the Edit details window (Edit → Edit details).
    pub edit_open: bool,
    /// Pre-filled working copies of the selected row's stored values.
    pub edit_title: String,
    pub edit_plot: String,
    pub edit_year: String,

    // ── Search & Identify dialog ──────────────────────────────────────
    pub search_open: bool,
    /// Entities to identify, in order (their Row ids). The dialog steps
    /// through them with Next/Back when there is more than one.
    pub search_queue: Vec<u64>,
    /// Index into `search_queue` of the item currently being searched.
    pub search_index: usize,
    /// The query being searched (prefilled from the entry's title).
    pub search_query: String,
    pub search_scraper: String,
    pub search_language: String,
    /// Live results for the current item.
    pub search_hits: Vec<crate::model::SearchHit>,
    /// The result currently selected in the list.
    pub search_selected: Option<usize>,
    /// Error text from the last search (no key / offline / …).
    pub search_error: Option<String>,
    /// Non-fatal notes from the last search (e.g. "provider X skipped — no
    /// API key"). Shown next to the results without suppressing them.
    pub search_warnings: Vec<String>,
    /// Which queue entries have a confirmed match, keyed by the queue
    /// entry's Row id. Used by the Back button to restore the previously
    /// confirmed hit, and by the footer to render the "confirmed" state.
    pub search_confirmed: std::collections::HashMap<u64, usize>,
}

impl App {
    pub fn new(movies: Vec<Row>, tv: Vec<Row>, sets: Vec<Row>, icons: Icons) -> Self {
        let mut rows = Vec::new();
        rows.extend(movies);
        rows.extend(tv);
        rows.extend(sets);
        let first = rows.iter().find(|r| r.category == Category::Movies).map(|r| r.id).unwrap_or(0);
        App {
            icons,
            image_cache: std::collections::HashMap::new(),
            category: Category::Movies,
            panel: PanelTab::Details,
            storage_dir: std::path::PathBuf::new(),
            rows,
            selected: first,
            sel_episode: None,
            sel_member: None,
            multi: HashSet::new(),
            list_sort: SortField::Name,
            list_sort_asc: true,
            search: String::new(),
            filter: "All".into(),
            status: "Ready.".into(),
            expanded: HashSet::new(),
            toolbar_open_menu: None,
            ctx_menu_at: None,
            opts_open: false,
            // Empty until `apply_settings` seeds them from settings.json
            // (Job 20). They used to be hard-coded `D:\...` placeholders,
            // which is why the Options window never showed the folders the
            // library actually uses.
            opt_source: "tmdb".into(),
            opt_folder: Vec::new(),
            opt_tv_folders: Vec::new(),
            opt_tvdb: false,
            opt_imdb: false,
            opt_tmdb: true,
            opt_ofdb: false,
            opt_omdb: false,
            opt_moviemeter: false,
            opt_mpdbtv: false,
            opt_tvmaze: false,
            opt_anidb: false,
            opt_animeofflinedb: false,
            opt_fernsehserien: false,
            opt_omdb_tv: false,
            opt_thetvdb: false,
            opt_thesportsdb: false,
            opt_language: "EN".into(),
            opt_artwork: true,
            opt_subtitles: true,
            opt_trailers: false,
            opt_adult: false,
            opt_tmdb_key: String::new(),
            opt_omdb_key: String::new(),
            opt_moviemeter_key: String::new(),
            opt_trakt_key: String::new(),
            opt_tvdb_key: String::new(),
            opt_fanarttv_key: String::new(),
            opt_subdl_key: String::new(),
            opt_opensubtitles_key: String::new(),
            opt_opensubtitles_com_key: String::new(),
            opt_mdblist_key: String::new(),
            opt_thesportsdb_key: String::new(),
            opt_anidb_key: String::new(),
            add_open: false,
            add_title: String::new(),
            add_year: String::new(),
            del_open: false,
            export_open: false,
            export_path: String::new(),
            export_format: 0,
            rename_preview_open: false,
            rename_preview_rows: Vec::new(),
            rename_preview_action: String::new(),
            rename_preview_selected: 0,
            rename_preview_checked: HashSet::new(),
            rename_preview_hide_unchanged: false,
            rename_preview_details: Vec::new(),
            rename_preview_scope: None,
            subs_open: false,
            subs_query: String::new(),
            subs_imdb_id: String::new(),
            subs_results: Vec::new(),
            subs_download_status: String::new(),
            subs_searched: false,
            cast_open: false,
            cast_entries: Vec::new(),
            cast_row_id: 0,
            cast_uuid: String::new(),
            cast_category: Category::Movies,
            cast_title: String::new(),
            cast_add_name: String::new(),
            cast_add_role: String::new(),
            cast_add_type: "Actor".into(),
            cast_selected: 0,
            files_open: false,
            files_entries: Vec::new(),
            files_uuid: String::new(),
            files_title: String::new(),
            files_selected: 0,
            bulk_open: false,
            bulk_year: false,
            bulk_language: false,
            bulk_genres: false,
            bulk_watched: false,
            bulk_rating: false,
            bulk_year_value: String::new(),
            bulk_language_value: String::new(),
            bulk_genres_value: String::new(),
            // Defaults to "mark watched" — the common case for the
            // bulk-edit action (Java BulkEditDialog).
            bulk_watched_value: true,
            bulk_rating_value: String::new(),
            edit_open: false,
            edit_title: String::new(),
            edit_plot: String::new(),
            edit_year: String::new(),
            search_open: false,
            search_queue: Vec::new(),
            search_index: 0,
            search_query: String::new(),
            search_scraper: "themoviedb.org".into(),
            search_language: "en".into(),
            search_hits: Vec::new(),
            search_selected: None,
            search_error: None,
            search_warnings: Vec::new(),
            search_confirmed: std::collections::HashMap::new(),
        }
    }

    /// Open the Subtitle search window for the current selection.
    ///
    /// The Subdl / OpenSubtitles providers are implemented in the scraper
    /// crate but were unreachable from the UI, so the keys collected in
    /// Options did nothing. This is the entry point that makes them live.
    pub fn open_subtitle_search(&mut self) {
        // Prefill with the selected entry's title, and carry its IMDb id so
        // the providers can use id lookup instead of a fuzzy title match.
        self.subs_query = self
            .selected_row()
            .map(|r| r.title.clone())
            .unwrap_or_default();
        self.subs_imdb_id = self
            .selected_row()
            .map(|r| imdb_id_from_external(&r.external_id))
            .unwrap_or_default();
        self.subs_results.clear();
        self.subs_searched = false;
        self.subs_open = true;
        self.toolbar_open_menu = None;
    }

    /// Run the subtitle search against the configured providers.
    pub fn run_subtitle_search(&mut self) {
        let keys = crate::backend::SubtitleKeys {
            subdl: self.opt_subdl_key.trim().to_string(),
            opensubtitles: self.opt_opensubtitles_key.trim().to_string(),
            opensubtitles_com: self.opt_opensubtitles_com_key.trim().to_string(),
        };
        let imdb = if self.subs_imdb_id.trim().is_empty() {
            None
        } else {
            Some(self.subs_imdb_id.trim())
        };
        let lang = self.opt_language.trim();
        self.subs_results = crate::backend::search_subtitles(&self.subs_query, imdb, lang, &keys);
        self.subs_searched = true;
        let total: usize = self.subs_results.iter().map(|r| r.hits.len()).sum();
        let skipped = self
            .subs_results
            .iter()
            .filter(|r| r.error.is_some())
            .count();
        self.status = if total == 0 {
            format!(
                "Subtitle search: no results ({skipped} provider(s) contributed nothing)"
            )
        } else {
            format!("Subtitle search: {total} result(s)")
        };
    }

    /// Seed the Options fields from the persisted settings (Job 20).
    ///
    /// Called once at startup from `main`, so the Options window opens on
    /// the folders and API keys that are actually in use rather than on
    /// placeholder text.
    pub fn apply_settings(&mut self, s: &crate::settings::UserSettings) {
        self.opt_source = s.source.clone();
        self.opt_language = s.language.clone();
        self.opt_tmdb = s.use_tmdb;
        self.opt_tvdb = s.use_tvdb;
        self.opt_imdb = s.use_imdb;
        self.opt_adult = s.allow_adult;
        self.opt_artwork = s.dl_artwork;
        self.opt_subtitles = s.dl_subtitles;
        self.opt_trailers = s.dl_trailers;
        self.opt_folder = s.movie_folders.clone();
        self.opt_tv_folders = s.tv_folders.clone();
        self.opt_tmdb_key = s.tmdb_api_key.clone();
        self.opt_omdb_key = s.omdb_api_key.clone();
        self.opt_moviemeter_key = s.moviemeter_api_key.clone();
        self.opt_trakt_key = s.trakt_api_key.clone();
        self.opt_tvdb_key = s.tvdb_api_key.clone();
        self.opt_thesportsdb_key = s.thesportsdb_api_key.clone();
        self.opt_anidb_key = s.anidb_api_key.clone();
        self.opt_fanarttv_key = s.fanarttv_api_key.clone();
        self.opt_subdl_key = s.subdl_api_key.clone();
        self.opt_opensubtitles_key = s.opensubtitles_api_key.clone();
        self.opt_opensubtitles_com_key = s.opensubtitles_com_api_key.clone();
        self.opt_mdblist_key = s.mdblist_api_key.clone();
    }

    /// Collect the current Options-window state into a [`crate::settings::UserSettings`].
    pub fn current_settings(&self) -> crate::settings::UserSettings {
        let mut s = crate::settings::UserSettings::default();
        s.source = self.opt_source.trim().to_string();
        s.language = self.opt_language.trim().to_string();
        s.use_tmdb = self.opt_tmdb;
        s.use_tvdb = self.opt_tvdb;
        s.use_imdb = self.opt_imdb;
        s.allow_adult = self.opt_adult;
        s.dl_artwork = self.opt_artwork;
        s.dl_subtitles = self.opt_subtitles;
        s.dl_trailers = self.opt_trailers;
        s.movie_folders = trimmed_nonempty(&self.opt_folder);
        s.tv_folders = trimmed_nonempty(&self.opt_tv_folders);
        s.tmdb_api_key = self.opt_tmdb_key.trim().to_string();
        s.omdb_api_key = self.opt_omdb_key.trim().to_string();
        s.moviemeter_api_key = self.opt_moviemeter_key.trim().to_string();
        s.trakt_api_key = self.opt_trakt_key.trim().to_string();
        s.tvdb_api_key = self.opt_tvdb_key.trim().to_string();
        s.thesportsdb_api_key = self.opt_thesportsdb_key.trim().to_string();
        s.anidb_api_key = self.opt_anidb_key.trim().to_string();
        s.fanarttv_api_key = self.opt_fanarttv_key.trim().to_string();
        s.subdl_api_key = self.opt_subdl_key.trim().to_string();
        s.opensubtitles_api_key = self.opt_opensubtitles_key.trim().to_string();
        s.opensubtitles_com_api_key = self.opt_opensubtitles_com_key.trim().to_string();
        s.mdblist_api_key = self.opt_mdblist_key.trim().to_string();
        s
    }

    /// The directory the settings file lives in.
    ///
    /// Falls back to the process-wide default data dir when no storage dir
    /// has been set (unit tests build an `App` without one).
    fn settings_dir_for_ui(&self) -> std::path::PathBuf {
        if self.storage_dir.as_os_str().is_empty() {
            crate::default_data_dir()
        } else {
            self.storage_dir.clone()
        }
    }

    /// Write the current Options state to `<storage_dir>/settings.json` and
    /// report the outcome in the status bar. Returns `true` on success.
    ///
    /// The live `App` fields are already updated as the user types, so this
    /// only has to persist; on failure the in-memory state is kept and the
    /// user is told why nothing will survive the restart.
    pub fn save_settings(&mut self) -> bool {
        let dir = self.settings_dir_for_ui();
        let settings = self.current_settings();
        match crate::settings::save(&dir, &settings) {
            Ok(()) => {
                self.status = format!("Options saved to {}", dir.join("settings.json").display());
                true
            }
            Err(e) => {
                self.status = format!("Options NOT saved: {e}");
                false
            }
        }
    }

    pub fn visible_rows(&self) -> Vec<Row> {
        let q = self.search.trim().to_lowercase();
        let mut rows: Vec<Row> = self
            .rows
            .iter()
            .filter(|r| r.category == self.category)
            .filter(|r| q.is_empty() || r.title.to_lowercase().contains(&q))
            .cloned()
            .collect();
        // Job 10: sort by the selected column (Name by default).
        sort_rows(&mut rows, self.list_sort, self.list_sort_asc);
        rows
    }


    pub fn selected_row(&self) -> Option<&Row> {
        self.rows.iter().find(|r| r.id == self.selected)
    }

    pub fn sel_size(&self) -> f64 {
        self.selected_row()
            .map(|r| r.media_files.iter().map(|f| f.size_kib).sum::<f64>())
            .unwrap_or(0.0)
    }

    /// The entry currently being searched (from the queue at `search_index`).
    pub fn search_current_row(&self) -> Option<&Row> {
        let id = self.search_queue.get(self.search_index)?;
        self.rows.iter().find(|r| r.id == *id)
    }

    /// Open the Search & Identify dialog for the current selection
    /// (multiple rows → Next/Back flow; one row → single OK/Cancel).
    pub fn open_search(&mut self) {
        let ids: Vec<u64> = {
            let mut v: Vec<u64> = self.multi.iter().copied().collect();
            if v.is_empty() {
                if let Some(r) = self.selected_row() {
                    v.push(r.id);
                }
            }
            // Keep only rows of the active category, and preserve a stable
            // display order (by position in `rows`).
            v.sort_by_key(|id| self.rows.iter().position(|r| r.id == *id).unwrap_or(usize::MAX));
            v
        };
        if ids.is_empty() {
            self.status = "Search & Identify: nothing selected in this category.".into();
            return;
        }
        // Prefill the dialog's scraper + language from the Options panel so
        // the search runs with the user's configured source and language.
        self.search_scraper = match self.opt_source.trim().to_lowercase().as_str() {
            "tmdb" | "themoviedb.org" | "" => "themoviedb.org".into(),
            "imdb" => "imdb".into(),
            "tvdb" => "thetvdb".into(),
            other => other.to_string(),
        };
        let lang = self.opt_language.trim().to_lowercase();
        self.search_language = if lang.is_empty() { "en".into() } else { lang };
        self.search_queue = ids;
        self.search_index = 0;
        self.search_selected = None;
        self.search_error = None;
        self.search_warnings.clear();
        self.search_confirmed.clear();
        self.load_search_item();
        self.search_open = true;
        self.status = "Search & Identify: search started.".into();
    }

    /// Populate the query + results for the entry at `search_index` and
    /// (re)run the real TMDB search.
    pub fn load_search_item(&mut self) {
        let Some(row) = self.search_current_row().cloned() else {
            self.search_hits.clear();
            return;
        };
        // Prefill the query with the entry's title, falling back to the file
        // name (directory/file name, per the reference behaviour).
        if !row.title.is_empty() {
            self.search_query = row.title.clone();
        } else if let Some(base) = row.file_path.rsplit('/').next().or(row.file_path.rsplit('\\').next()) {
            self.search_query = base.to_string();
        } else {
            self.search_query.clear();
        }
        self.search_hits.clear();
        self.search_selected = None;
        self.search_error = None;
        self.search_warnings.clear();
        self.run_search_now();
        // If this entry was already confirmed (Back navigation), re-select
        // the confirmed hit so the preview shows the stored match.
        if let Some(&ci) = self.search_confirmed.get(&row.id) {
            if let Some(h) = self.search_hits.get(ci) {
                if let Some(pos) = self.search_hits.iter().position(|x| x.id == h.id && x.title == h.title) {
                    self.search_selected = Some(pos);
                }
            }
        }
    }

    /// Run the real TMDB search for the current item, in the background-safe
    /// (synchronous) style used elsewhere in this app.
    pub fn run_search_now(&mut self) {
        let category = self.search_current_row().map(|r| r.category).unwrap_or(self.category);
        let q = self.search_query.trim();
        if q.is_empty() {
            self.search_hits.clear();
            self.search_error = Some("Enter a title to search for.".into());
            self.search_warnings.clear();
            return;
        }
        let provider = self.search_scraper.trim().to_string();
        let lang = self.search_language.trim();
        let lang = if lang.is_empty() { None } else { Some(lang) };
        let keys = crate::backend::ProviderKeys {
            tmdb: self.opt_tmdb_key.trim().to_string(),
            omdb: self.opt_omdb_key.trim().to_string(),
            moviemeter: self.opt_moviemeter_key.trim().to_string(),
            trakt: self.opt_trakt_key.trim().to_string(),
            tvdb: self.opt_tvdb_key.trim().to_string(),
            thesportsdb: self.opt_thesportsdb_key.trim().to_string(),
            anidb: self.opt_anidb_key.trim().to_string(),
        };
        let opts = crate::backend::SearchOpts { allow_adult: self.opt_adult };
        let outcome = crate::backend::run_search(category, &provider, q, lang, &keys, &opts);
        self.search_hits = outcome.hits;
        self.search_error = outcome.error;
        self.search_warnings = outcome.warnings;
        self.search_selected = if self.search_hits.is_empty() {
            None
        } else {
            Some(0)
        };
        self.status = match self.search_error.as_deref() {
            Some(e) => format!("Search & Identify: {e}"),
            None if !self.search_warnings.is_empty() => format!(
                "Search & Identify: {} match(es) for '{}' — {}",
                self.search_hits.len(),
                q,
                self.search_warnings.join("; ")
            ),
            None => format!("Search & Identify: {} match(es) for '{}'", self.search_hits.len(), q),
        };
    }

    /// Advance to the next entry in the queue (after confirming the current one).
    pub fn search_next(&mut self) {
        if self.search_index + 1 < self.search_queue.len() {
            self.search_index += 1;
            self.load_search_item();
        }
    }

    /// Go back to the previous entry in the queue (reverts to that entry,
    /// restoring its previously confirmed match if there was one).
    pub fn search_back(&mut self) {
        if self.search_index > 0 {
            self.search_index -= 1;
            self.load_search_item();
        }
    }

    /// Confirm the currently selected hit for the entry being searched:
    /// persist it to storage, reflect it on the in-memory row, and record the
    /// confirmation so Back/Next navigation can restore it. Returns a status
    /// message for the caller to display.
    pub fn confirm_search_current(&mut self) -> String {
        let Some(i) = self.search_selected else {
            return "Select a result to confirm.".into();
        };
        let Some(h) = self.search_hits.get(i).cloned() else {
            return "No result selected.".into();
        };
        let (uuid, cat, rid) = match self.search_current_row() {
            Some(r) => (r.uuid.clone(), r.category, r.id),
            None => (String::new(), self.category, 0),
        };
        let sd = self.storage_dir.clone();
        let key = self.opt_tmdb_key.clone();
        let msg = crate::backend::confirm_match(cat, &uuid, &h, &key, &sd);
        // Remember the confirmed hit for this entry so Back can restore it.
        self.search_confirmed.insert(rid, i);
        // Reflect the confirmed match in the in-memory row immediately (the
        // storage record was already saved).
        if let Some(r) = self.rows.iter_mut().find(|r| r.uuid == uuid) {
            let id_str = if h.provider_id.is_empty() { h.id.to_string() } else { h.provider_id.clone() };
            if !r.external_id.contains(&id_str) {
                r.external_id = format!("{} {}", h.provider.to_uppercase(), id_str);
            }
            if r.plot.is_empty() && !h.overview.is_empty() {
                r.plot = h.overview.clone();
            }
            if r.year.is_none() && h.year > 0 {
                r.year = Some(h.year);
            }
            if r.title.is_empty() {
                r.title = h.title.clone();
            }
        }
        msg
    }
}

impl App {
    /// Open the Edit details window for the selected entry, pre-filling the
    /// edit boxes with the values currently stored on that row.
    pub fn open_edit(&mut self) {
        let Some(r) = self.selected_row().cloned() else {
            self.status = "Edit: nothing selected.".into();
            return;
        };
        self.edit_title = r.title.clone();
        self.edit_plot = r.plot.clone();
        self.edit_year = r.year.map(|y| y.to_string()).unwrap_or_default();
        self.edit_open = true;
    }

    /// Open the Rename preview dialog (Java `MovieRenamePreviewAction` /
    /// `TvShowRenamePreviewAction`) for the current selection — or for every
    /// row of the active category when nothing is explicitly multi-selected.
    ///
    /// The preview itself is a dry-run of the real rename engine: it computes
    /// where every file would end up *without touching disk*. Pressing
    /// "Rename" in the dialog re-runs the engine for the selected rows with
    /// the same profile, this time for real.
    pub fn open_rename_preview(&mut self) {
        if self.multi.is_empty() && self.selected_row().is_none() {
            self.status = "Rename preview: nothing selected in this category.".into();
            return;
        }
        if self.category == crate::model::Category::MovieSets {
            self.status = "Rename preview only applies to movies and TV shows.".into();
            return;
        }
        // The Java preview dialog applies the "Rename video" profile to the
        // whole selection (subs-only has no preview variant in the original).
        let action = "Rename video".to_string();
        let (rows, details, entry_rows) = crate::backend::rename_preview(self, &action);
        let n = rows.len();
        if n == 0 {
            self.status =
                "Rename preview: nothing to rename (all files already match the profile, or no media files).".into();
            return;
        }
        self.rename_preview_open = true;
        self.rename_preview_rows = rows;
        self.rename_preview_details = details;
        self.rename_preview_selected = 0;
        self.rename_preview_checked = (0..n).collect();
        self.rename_preview_action = action;
        // Scope the real rename to exactly these rows (the Java preview
        // dialog renames only the rows the user keeps checked).
        self.rename_preview_scope = Some(entry_rows.into_iter().collect());
        self.status = format!(
            "Rename preview: {n} item(s) — press Rename to apply (or Close to discard)."
        );
    }

    /// Open the Edit cast dialog (person-edit panel of the Java
    /// `MovieEditorDialog` / `TvShowEditorDialog`) for the selected entry.
    pub fn open_cast(&mut self) {
        let Some(r) = self.selected_row().cloned() else {
            self.status = "Edit cast: nothing selected.".into();
            return;
        };
        if r.category == crate::model::Category::MovieSets {
            self.status = "Edit cast applies to movies and TV shows only.".into();
            return;
        }
        self.cast_row_id = r.id;
        self.cast_uuid = r.uuid.clone();
        self.cast_category = r.category;
        self.cast_title = r.title.clone();
        self.cast_entries =
            crate::backend::load_cast(r.category, &r.uuid, &self.storage_dir);
        self.cast_add_name.clear();
        self.cast_add_role.clear();
        self.cast_add_type = "Actor".into();
        self.cast_selected = 0;
        self.cast_open = true;
    }

    /// Save the Edit cast list: persist to tmm-storage + DB and refresh the
    /// rows so the Cast tab shows the change immediately.
    pub fn save_cast_dialog(&mut self) {
        let entries = self.cast_entries.clone();
        let cat = self.cast_category;
        let uuid = self.cast_uuid.clone();
        let dir = self.storage_dir.clone();
        self.cast_open = false;
        self.status = crate::backend::save_cast(cat, &uuid, &entries, &dir);
        let _ = crate::backend::rebuild_rows_public(self);
    }

    /// Open the Edit files dialog (Java `MediaFileEditorPanel`) for the
    /// selected entry: load its media-file records for editing.
    pub fn open_files(&mut self) {
        let Some(r) = self.selected_row().cloned() else {
            self.status = "Edit files: nothing selected.".into();
            return;
        };
        if r.category == crate::model::Category::MovieSets {
            self.status = "Edit files applies to movies and TV shows only.".into();
            return;
        }
        self.files_uuid = r.uuid.clone();
        self.files_title = r.title.clone();
        self.files_entries =
            crate::backend::load_files(r.category, &r.uuid, &self.storage_dir);
        self.files_selected = 0;
        self.files_open = true;
    }

    /// Save the Edit files list: persist the edited media-file records to
    /// the MediaFile store + DB, then refresh the rows so the Files tab
    /// reflects the change.
    pub fn save_files_dialog(&mut self) {
        let entries = self.files_entries.clone();
        let uuid = self.files_uuid.clone();
        let dir = self.storage_dir.clone();
        self.files_open = false;
        self.status = crate::backend::save_files(&entries, Some(&uuid), &dir);
        let _ = crate::backend::rebuild_rows_public(self);
    }

    /// Save the Edit details values: persist them to tmm-storage (when the
    /// row has a UUID) and update the in-memory row immediately.
    pub fn save_edit(&mut self) {
        let Some(r) = self.selected_row().cloned() else {
            self.edit_open = false;
            return;
        };
        let title = self.edit_title.trim().to_string();
        let plot = self.edit_plot.trim().to_string();
        let year: Option<i32> = self.edit_year.trim().parse().ok();

        // 1) Persist to storage (movies / TV shows only).
        let msg = crate::backend::save_details(
            r.category,
            &r.uuid,
            title.as_str(),
            plot.as_str(),
            year,
            &self.storage_dir,
        );

        // 2) Reflect the changes on the in-memory row so the details panel
        //    updates without a full refresh.
        if let Some(row) = self.rows.iter_mut().find(|row| row.id == r.id) {
            if !title.is_empty() {
                row.title = title.clone();
                row.sort_title = title;
            }
            row.plot = plot;
            if year.is_some() {
                row.year = year;
            }
        }
        self.edit_open = false;
        self.status = msg;
    }
}

// ── small helpers ──────────────────────────────────────────────────────

fn pair(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.add_sized(
            egui::vec2(110.0, 16.0),
            egui::Label::new(egui::RichText::new(label).color(TEXT_DIM)),
        );
        ui.add(egui::Label::new(egui::RichText::new(value)));
    });
}

/// Load an image from `path` into the app's texture cache (decoding once)
/// and return the texture handle. `None` if missing/undecodable.
fn cached_texture(app: &mut App, ctx: &egui::Context, path: &str) -> Option<epaint::TextureHandle> {
    if path.is_empty() {
        return None;
    }
    if let Some(tex) = app.image_cache.get(path) {
        return Some(tex.clone());
    }
    let Ok(bytes) = std::fs::read(path) else { return None };
    let Ok(img) = image::load_from_memory(&bytes) else { return None };
    let rgba = img.to_rgba8();
    let sw = rgba.width() as usize;
    let sh = rgba.height() as usize;
    let color = epaint::ColorImage::from_rgba_unmultiplied([sw, sh], rgba.as_raw());
    let tex = ctx.load_texture(path, color, Default::default());
    app.image_cache.insert(path.to_string(), tex.clone());
    Some(tex)
}

/// Draw `path` centered inside a `box_w`×`box_h` region, scaled down (never
/// up) to fit the box while keeping its aspect ratio. This explicit sizing
/// avoids egui's `shrink_to_fit()` collapsing the image to a sliver in a
/// vertical layout. Falls back to the greyed placeholder if the image can't
/// be loaded.
fn art_box_img(
    ui: &mut egui::Ui,
    app: &mut App,
    box_w: f32,
    box_h: f32,
    label: &str,
    sub: &str,
    path: &str,
) {
    let tex = {
        let ctx = ui.ctx();
        cached_texture(app, ctx, path)
    };
    let (rect, _) = ui.allocate_exact_size(egui::vec2(box_w, box_h), egui::Sense::hover());
    ui.painter().rect_filled(rect, 4.0, THUMB);
    match tex {
        Some(tex) => {
            let s = tex.size();
            // Fit inside the box, keep aspect ratio, never enlarge.
            let scale = (box_w / s[0] as f32).min(box_h / s[1] as f32).min(1.0);
            let w = s[0] as f32 * scale;
            let h = s[1] as f32 * scale;
            let img_rect = egui::Rect::from_center_size(rect.center(), egui::vec2(w, h));
            ui.painter().image(
                tex.id(),
                img_rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
            if !sub.is_empty() {
                ui.add(egui::Label::new(egui::RichText::new(sub).color(TEXT_DIM).size(9.5)).wrap_mode(egui::TextWrapMode::Truncate));
            }
        }
        None => {
            ui.painter().rect_stroke(rect, 4.0, egui::Stroke::new(1.0f32, EDGE), egui::StrokeKind::Middle);
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                label,
                egui::FontId::proportional(11.0),
                TEXT_DIM,
            );
            if !sub.is_empty() {
                ui.add(egui::Label::new(egui::RichText::new(sub).color(TEXT_DIM).size(9.5)));
            }
        }
    }
}

/// Job 10: sort the main list in place by the chosen column.
/// The primary key is the selected column; the secondary is the title
/// (a stable, sensible order when the primary keys are equal).
pub fn sort_rows(rows: &mut [Row], field: SortField, asc: bool) {
    let cmp = |a: &Row, b: &Row| -> std::cmp::Ordering {
        let c = match field {
            SortField::Name => {
                let ka = a.sort_title.to_lowercase();
                let kb = b.sort_title.to_lowercase();
                ka.cmp(&kb).then_with(|| a.year.unwrap_or(0).cmp(&b.year.unwrap_or(0)))
            }
            SortField::Year => {
                let ya = a.year.unwrap_or(0) as i64;
                let yb = b.year.unwrap_or(0) as i64;
                ya.cmp(&yb).then_with(|| {
                    let ka = a.sort_title.to_lowercase();
                    let kb = b.sort_title.to_lowercase();
                    ka.cmp(&kb)
                })
            }
            SortField::Metadata => metadata_bits(a).cmp(&metadata_bits(b)).then_with(|| {
                let ka = a.sort_title.to_lowercase();
                let kb = b.sort_title.to_lowercase();
                ka.cmp(&kb)
            }),
        };
        if asc {
            c
        } else {
            c.reverse()
        }
    };
    rows.sort_by(cmp);
}

/// Job 10: metadata-availability score for a row (0..7): how many of
/// plot / year / external-id / artwork / crew / ratings / genres are present.
pub fn metadata_bits(r: &Row) -> u8 {
    let mut bits = 0u8;
    if !r.plot.is_empty() {
        bits += 1;
    }
    if r.year.is_some() {
        bits += 1;
    }
    if !r.external_id.is_empty() {
        bits += 1;
    }
    if r.artwork.iter().any(|a| !a.path.is_empty()) {
        bits += 1;
    }
    if !r.crew.is_empty() {
        bits += 1;
    }
    if !r.ratings.is_empty() {
        bits += 1;
    }
    if !r.genres.is_empty() {
        bits += 1;
    }
    bits
}

/// A small square avatar (actor head-shot) drawn into `side`×`side`,
/// aspect-preserved. Placeholder if the image is unavailable.
fn avatar_box(ui: &mut egui::Ui, app: &mut App, side: f32, path: &str) {
    let tex = {
        let ctx = ui.ctx();
        cached_texture(app, ctx, path)
    };
    let (rect, _) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::hover());
    ui.painter().rect_filled(rect, 6.0, THUMB);
    if let Some(tex) = tex {
        let s = tex.size();
        let aspect = if s[1] > 0 { s[0] as f32 / s[1] as f32 } else { 1.0 };
        let w = side.min(side * aspect);
        let h = side.min(side / aspect);
        ui.painter().image(
            tex.id(),
            egui::Rect::from_center_size(rect.center(), egui::vec2(w, h)),
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
    }
}

/// Color used for error / "missing" text (a muted red that reads on the
/// dark panel fill).
const FLAG_ERROR: Color32 = Color32::from_rgb(205, 90, 90);

fn tab_btn(ui: &mut egui::Ui, label: &str, active: bool) -> bool {
    let btn = egui::Button::new(egui::RichText::new(label).color(if active { TEXT } else { TEXT_DIM }))
        .fill(if active { PANEL_HI } else { Color32::TRANSPARENT })
        .stroke(egui::Stroke::new(if active { 1.0f32 } else { 0.0f32 }, if active { ACCENT } else { EDGE }))
        .min_size(egui::vec2(0.0, 24.0))
        .corner_radius(CornerRadius::same(3.0 as u8));
    ui.add(btn).clicked()
}

/// Tree row: caret + label + tail. Returns `(clicked, row_rect_local)` —
/// the row rect in the *current Ui's local* coordinate space (the space the
/// painter draws into), so callers can overlay indicators on it directly.
///
/// Why this is hand-rolled: egui 0.28 builds a `ui.horizontal` container's
/// `Response` with `Sense::hover()` only, so `resp.response.clicked()` on the
/// container is *always* false — that is why the plain label rows used to be
/// completely click-dead.  We render the labels normally (they are hover-sense
/// and truncate for free) and then drive a `Sense::click()` interaction over
/// the whole row rect ourselves.  A hover-sense widget never registers as a
/// click, so it cannot steal the click from the row rect.
/// The real implementation, taking an explicit interaction `id` so callers
/// can disambiguate rows (the label text alone is NOT unique — two movies
/// can share a title, which used to trip egui's duplicate-id check).
fn tree_row_id(
    ui: &mut egui::Ui,
    id: egui::Id,
    depth: u32,
    expandable: bool,
    expanded: bool,
    selected: bool,
    label: &str,
    tail: &str,
    // Optional right-aligned indicator glyphs painted over the row (e.g.
    // the per-episode NFO/Artwork/Sub/Audio flags). Each is a
    // `(glyph, color)` pair drawn right-to-left at the row's right edge.
    indicators: Option<&[(String, Color32)]>,
) -> (bool, egui::Rect) {
    let indent = 8.0 + (depth as f32) * 16.0;
    let line_h = 20.0;
    let row_w = f32::max(ui.available_width() - indent, 40.0);

    // Remember where the row starts, render its contents (labels truncate for
    // free), then capture the union rect and make the full row clickable.
    let row_top = ui.cursor().min;
    let content = ui.horizontal(|ui| {
        ui.add_space(indent);
        if expandable {
            ui.add(egui::Label::new(egui::RichText::new(if expanded { "▾" } else { "▸" }).color(TEXT_DIM).monospace()));
        } else {
            ui.add_space(12.0);
        }
        let mut lab = egui::RichText::new(label).size(if depth == 0 { 12.0 } else { 11.0 });
        if selected {
            lab = lab.color(TEXT);
        }
        ui.add(egui::Label::new(lab).truncate());
        if !tail.is_empty() {
            let tl = egui::RichText::new(tail).color(TEXT_DIM).size(10.5);
            ui.add(egui::Label::new(tl).truncate());
        }
    });
    let row_rect = egui::Rect::from_min_max(
        row_top,
        row_top + egui::vec2(f32::max(row_w, content.response.rect.width()), line_h),
    );

    // Selection background + accent bar (painter only, no layout effect).
    if selected {
        ui.painter().rect_filled(row_rect, 0.0, ROW_SEL);
        ui.painter().vline(
            row_rect.min.x,
            egui::Rangef::new(f32::from(row_rect.min.y), f32::from(row_rect.max.y)),
            egui::Stroke::new(2.0f32, ACCENT),
        );
    }

    // Right-aligned indicator glyphs (e.g. the per-episode NFO/Artwork/Sub/
    // Audio flags). Painted inside the same scope as the row so they fall
    // inside the painter's current clip rect.
    if let Some(flags) = indicators {
        let mut x = row_rect.max.x - 5.0;
        let cy = row_rect.center().y;
        let gap = 13.0;
        for (glyph, color) in flags.iter().rev() {
            if !glyph.is_empty() {
                ui.painter().text(
                    egui::pos2(x, cy),
                    egui::Align2::CENTER_CENTER,
                    glyph,
                    egui::FontId::proportional(11.0),
                    *color,
                );
            }
            x -= gap;
        }
    }

    let clicked = ui.interact(row_rect, id, egui::Sense::click()).clicked();
    (clicked, row_rect)
}

// ── inspector views ────────────────────────────────────────────────────

/// The details of a single episode (shown when an episode row is selected),
/// mirroring the original UI: title, season/episode, abstract, aired date,
/// director, guest stars, other crew, the episode's artwork, and the video
/// file's availability.
fn view_details_episode(ui: &mut egui::Ui, app: &mut App, d: &crate::model::EpisodeDetail) {
    ui.add(
        egui::Label::new(
            egui::RichText::new(format!("S{} E{:02}  {}", d.season, d.number, d.title))
                .strong()
                .size(15.0),
        )
        .wrap_mode(egui::TextWrapMode::Extend),
    );
    if !d.original_title.is_empty() {
        ui.add(
            egui::Label::new(egui::RichText::new(format!("Original title: {}", d.original_title)).italics().color(TEXT_DIM))
                .wrap_mode(egui::TextWrapMode::Extend),
        );
    }
    ui.add_space(4.0);

    ui.horizontal(|ui| {
        // Poster / fanart of the episode itself.
        let poster = d
            .artwork
            .iter()
            .find(|a| a.to_lowercase().contains("poster"))
            .or_else(|| d.artwork.first())
            .cloned();
        ui.vertical(|ui| {
            match poster {
                Some(p) => art_box_img(ui, app, 92.0, 132.0, "Poster", "", p.as_str()),
                None => art_box_img(ui, app, 92.0, 132.0, "Poster", "", ""),
            }
            // Fanart (wide) below the poster.
            if let Some(fan) = d.artwork.iter().find(|a| a.to_lowercase().contains("fanart")) {
                art_box_img(ui, app, 130.0, 73.0, "Fanart", "", fan);
            }
        });
        ui.add_space(8.0);
        ui.vertical(|ui| {
            pair(ui, "Season", &d.season.to_string());
            pair(ui, "Episode", &d.number.to_string());
            if !d.aired.is_empty() {
                pair(ui, "Aired", &d.aired);
            }
            if !d.runtime.is_empty() {
                pair(ui, "Runtime", &d.runtime);
            }
            if !d.director.is_empty() {
                pair(ui, "Director", &d.director);
            }
            if !d.guest_stars.is_empty() {
                pair(ui, "Guest stars", &d.guest_stars.join(", "));
            }
            if d.watched {
                pair(ui, "Watched", "yes");
            }
        });
    });
    ui.add_space(8.0);
    if !d.plot.is_empty() {
        ui.add(egui::Label::new(egui::RichText::new(d.plot.clone())).wrap_mode(egui::TextWrapMode::Extend));
    }
    if !d.crew.is_empty() {
        ui.add_space(8.0);
        ui.add(egui::Label::new(egui::RichText::new("Crew").strong().size(12.0).color(TEXT_DIM)));
        ui.add_space(2.0);
        for c in &d.crew {
            ui.add(egui::Label::new(egui::RichText::new(c.clone()).size(11.5)).wrap_mode(egui::TextWrapMode::Extend));
        }
    }
    ui.add_space(8.0);
    pair(ui, "File", &d.path);
}

/// The details of one movie inside a Movie set (shown when a member row is
/// selected): abstract, release date, director, actors, certification,
/// runtime and the movie's artwork.
fn view_details_member(ui: &mut egui::Ui, app: &mut App, d: &crate::model::SetMemberDetail) {
    ui.add(
        egui::Label::new(
            egui::RichText::new(if d.year.is_empty() { d.title.clone() } else { format!("{} ({})", d.title, d.year) })
                .strong()
                .size(15.0),
        )
        .wrap_mode(egui::TextWrapMode::Extend),
    );
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let poster = d.artwork.iter().find(|a| a.to_lowercase().contains("poster")).or_else(|| d.artwork.first()).cloned();
        ui.vertical(|ui| {
            match poster {
                Some(p) => art_box_img(ui, app, 92.0, 132.0, "Poster", "", p.as_str()),
                None => art_box_img(ui, app, 92.0, 132.0, "Poster", "", ""),
            }
            if let Some(fan) = d.artwork.iter().find(|a| a.to_lowercase().contains("fanart")) {
                art_box_img(ui, app, 130.0, 73.0, "Fanart", "", fan);
            }
        });
        ui.add_space(8.0);
        ui.vertical(|ui| {
            if !d.year.is_empty() {
                pair(ui, "Year", &d.year);
            }
            if !d.certification.is_empty() {
                pair(ui, "Certification", &d.certification);
            }
            if !d.runtime.is_empty() {
                pair(ui, "Runtime", &d.runtime);
            }
            if !d.director.is_empty() {
                pair(ui, "Director", &d.director);
            }
            if !d.actors.is_empty() {
                pair(ui, "Actors", &d.actors.join(", "));
            }
        });
    });
    ui.add_space(8.0);
    if !d.plot.is_empty() {
        ui.add(egui::Label::new(egui::RichText::new(d.plot.clone())).wrap_mode(egui::TextWrapMode::Extend));
    }
    ui.add_space(8.0);
    if !d.external_id.is_empty() {
        pair(ui, "External ID", &d.external_id);
    }
    if !d.path.is_empty() {
        pair(ui, "File", &d.path);
    }
}

/// Look up the detail record for the currently selected episode of `r`.
fn episode_detail_for(r: &Row, sel: Option<(u32, usize)>) -> Option<crate::model::EpisodeDetail> {
    let (snum, idx) = sel?;
    let s = r.seasons.iter().find(|s| s.number == snum)?;
    s.episode_details.get(idx).cloned()
}

fn view_details(ui: &mut egui::Ui, app: &mut App, r: &Row) {
    // Episode selected (TV show): show the episode's own metadata.
    if let Some(d) = episode_detail_for(r, app.sel_episode) {
        view_details_episode(ui, app, &d);
        return;
    }
    // Movie-set member selected: show that movie's metadata.
    if let Some(i) = app.sel_member {
        if let Some(d) = r.member_details.get(i) {
            view_details_member(ui, app, d);
            return;
        }
    }
    if r.category == Category::MovieSets {
        ui.add(egui::Label::new(egui::RichText::new(r.title.clone()).strong().size(15.0)));
        ui.add_space(4.0);
        ui.add(egui::Label::new(egui::RichText::new(r.plot.clone())).wrap_mode(egui::TextWrapMode::Extend));
        ui.add_space(8.0);
        if let Some(a) = r.artwork.first() {
            art_box_img(ui, app, 130.0, 190.0, a.label.as_str(), a.dimensions.as_str(), a.path.as_str());
        }
        ui.add_space(8.0);
        pair(ui, "Name", &r.title);
        pair(ui, "Range", &r.runtime);
        pair(ui, "Movies in set", &r.members.len().to_string());
        ui.add_space(4.0);
        ui.add(egui::Label::new(egui::RichText::new("Contents").strong().color(TEXT_DIM)));
        ui.add_space(2.0);
        for (i, m) in r.members.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.add(egui::Label::new(egui::RichText::new(format!("{:>2}.", i + 1)).color(TEXT_DIM).monospace()));
                ui.add(egui::Label::new(egui::RichText::new(m.clone())));
            });
        }
        pair(ui, "Added", &r.date_added);
        return;
    }

    ui.add(egui::Label::new(
        egui::RichText::new(format!("{} ({})", r.title, r.year.map(|y| y.to_string()).unwrap_or_default()))
            .strong()
            .size(15.0),
    ));
    if !r.tagline.is_empty() {
        ui.add(egui::Label::new(egui::RichText::new(r.tagline.clone()).italics().color(TEXT_DIM)).wrap_mode(egui::TextWrapMode::Extend));
    }
    ui.add_space(4.0);

    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            let poster = r
                .artwork
                .iter()
                .find(|a| a.label.to_ascii_lowercase().contains("poster"))
                .or_else(|| r.artwork.first());
            if let Some(a) = poster {
                art_box_img(ui, app, 92.0, 132.0, "Poster", a.dimensions.as_str(), a.path.as_str());
            } else {
                art_box_img(ui, app, 92.0, 132.0, "Poster", "", "");
            }
        });
        ui.add_space(8.0);
        ui.vertical(|ui| {
            ui.horizontal_wrapped(|ui| {
                if !r.certification.is_empty() {
                    ui.add(egui::Button::new(format!("  {}  ", r.certification)));
                }
                if !r.runtime.is_empty() {
                    ui.add(egui::Button::new(format!("  {}  ", r.runtime)));
                }
                if r.year.is_some() {
                    ui.add(egui::Button::new(format!("  {}  ", r.year.unwrap())));
                }
            });
            ui.add_space(6.0);
            pair(ui, "Sort title", &r.sort_title);
            if r.year.is_some() {
                pair(ui, "Year", r.year.map(|y| y.to_string()).as_deref().unwrap_or("-"));
            }
            if r.category == Category::TvShows {
                pair(ui, "Seasons", &r.seasons_total.to_string());
                pair(ui, "Episodes", &r.episodes_total.to_string());
                pair(ui, "Status", &r.show_status);
            }
            if !r.certification.is_empty() {
                pair(ui, "Certification", &r.certification);
            }
            if !r.runtime.is_empty() {
                pair(ui, "Runtime", &r.runtime);
            }
        });
    });
    ui.add_space(8.0);
    pair(ui, "External ID", &r.external_id);
    pair(ui, "Added", &r.date_added);
    if !r.plot.is_empty() {
        ui.add_space(8.0);
        ui.add(egui::Label::new(egui::RichText::new(r.plot.clone())).wrap_mode(egui::TextWrapMode::Extend));
    }
    // Ratings and genres come from the tmm-rust backend (tmm-core).
    if !r.ratings.is_empty() || !r.genres.is_empty() {
        ui.add_space(8.0);
        ui.add(egui::Label::new(egui::RichText::new("Ratings & genres").strong().size(12.0).color(TEXT_DIM)));
        ui.add_space(2.0);
        for rt in &r.ratings {
            ui.horizontal(|ui| {
                ui.add(egui::Label::new(
                    egui::RichText::new(format!("{:<5}", rt.source)).color(TEXT_DIM).monospace(),
                ));
                let label = if rt.user {
                    format!("★ {}  (your rating)", rt.value.round())
                } else if rt.votes.is_some() {
                    format!("★ {}  ({v} votes)", rt.value.round(), v = rt.votes.unwrap())
                } else {
                    format!("★ {}", rt.value.round())
                };
                ui.add(egui::Label::new(egui::RichText::new(label).color(ACCENT).size(11.0)));
            });
        }
        if !r.genres.is_empty() {
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                for g in &r.genres {
                    ui.add(egui::Button::new(format!(" {g} ")));
                }
            });
        }
    }
}

fn view_cast(ui: &mut egui::Ui, app: &mut App, r: &Row) {
    let crew: Vec<(String, String)> = if let Some(i) = app.sel_member {
        // Movie-set member: its actors + director.
        match r.member_details.get(i) {
            Some(d) => d
                .actors
                .iter()
                .map(|a| (a.clone(), "Actor".to_string()))
                .chain(
                    d.director
                        .split(", ")
                        .filter(|s| !s.is_empty())
                        .map(|s| (s.to_string(), "Director".to_string())),
                )
                .collect(),
            None => Vec::new(),
        }
    } else if let Some(d) = episode_detail_for(r, app.sel_episode) {
        // Episode: guest stars + other crew.
        d.guest_stars
            .iter()
            .map(|a| (a.clone(), "Guest star".to_string()))
            .chain(
                d.crew
                    .iter()
                    .map(|c| c.rsplit_once(" (").map(|(n, role)| (n.to_string(), role.to_string())).unwrap_or_else(|| (c.clone(), "Crew".to_string()))),
            )
            .collect()
    } else {
        r.crew.iter().map(|c| (c.name.clone(), c.role.clone())).collect()
    };
    if crew.is_empty() {
        ui.add(egui::Label::new(egui::RichText::new("No cast / crew data for this entry.").color(TEXT_DIM)));
        return;
    }
    // Job 12: characterart (person head-shots) come from the dedicated
    // `characterart` map (populated from the CHARACTERART media files),
    // keyed by the lower-cased person name.
    let actor_art: std::collections::HashMap<String, String> =
        r.characterart.clone();
    egui::ScrollArea::vertical().id_salt("cast_list").auto_shrink([true, false]).show(ui, |ui| {
        for (i, (name, role)) in crew.iter().enumerate() {
            if i > 0 {
                ui.add(egui::Separator::default().horizontal().spacing(6.0));
                ui.add_space(2.0);
            }
            ui.horizontal(|ui| {
                if let Some(path) = actor_art.get(&name.to_lowercase()) {
                    avatar_box(ui, app, 42.0, path);
                } else {
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(42.0, 42.0), egui::Sense::hover());
                    ui.painter().rect_filled(rect, 6.0, THUMB);
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        name.chars().next().unwrap_or('?').to_string(),
                        egui::FontId::proportional(18.0),
                        TEXT_DIM,
                    );
                }
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    ui.add(egui::Label::new(egui::RichText::new(name.clone()).strong()).wrap_mode(egui::TextWrapMode::Extend));
                    ui.add(egui::Label::new(egui::RichText::new(role.clone()).color(TEXT_DIM)).wrap_mode(egui::TextWrapMode::Extend));
                });
            });
            ui.add_space(4.0);
        }
    });
}

fn view_files(ui: &mut egui::Ui, r: &Row) {
    if r.media_files.is_empty() {
        ui.add(egui::Label::new(egui::RichText::new("No media files registered for this entry.").color(TEXT_DIM)));
        return;
    }
    egui::Grid::new("files").striped(true).spacing(egui::vec2(6.0, 3.0)).show(ui, |ui| {
        for h in ["File", "M-Type", "Size", "Video", "Audio", "Resolution", "Runtime", "Sub", "Created"] {
            ui.add(egui::Label::new(egui::RichText::new(h).strong().size(11.0)));
        }
        ui.end_row();
        for f in &r.media_files {
            ui.label(f.filename.clone());
            ui.label(f.mtype.clone());
            ui.label(crate::model::size_label(f.size_kib));
            ui.label(f.video_codec.clone());
            ui.label(f.audio_codec.clone());
            ui.label(f.resolution.clone());
            ui.label(f.runtime.clone());
            ui.label(f.subtitle.clone());
            ui.label(f.created.clone());
            ui.end_row();
        }
    });
}

fn view_artwork(ui: &mut egui::Ui, app: &mut App, r: &Row) {
    if r.artwork.is_empty() {
        ui.add(egui::Label::new(egui::RichText::new("No artwork registered for this entry.").color(TEXT_DIM)));
        return;
    }

    let mut groups: Vec<String> = Vec::new();
    for a in &r.artwork {
        if !groups.iter().any(|g| *g == a.language) {
            groups.push(a.language.clone());
        }
    }
    for lang in groups {
        let items: Vec<_> = r.artwork.iter().filter(|a| a.language == lang).collect();
        ui.add(
            egui::Label::new(
                egui::RichText::new(if lang.is_empty() { "General" } else { &lang })
                    .strong()
                    .size(12.0)
                    .color(ACCENT),
            ),
        );
        ui.horizontal_wrapped(|ui| {
            for a in &items {
                art_box_img(ui, app, 96.0, 140.0, a.label.as_str(), a.dimensions.as_str(), a.path.as_str());
            }
        });
        ui.add_space(8.0);
    }
    let has_real = r.artwork.iter().any(|a| !a.path.is_empty());
    if !has_real {
        ui.add(
            egui::Label::new(
                egui::RichText::new("No artwork files on disk next to this entry's media.")
                    .color(TEXT_DIM)
                    .size(10.5),
            ),
        );
    }
}

fn view_trailer(ui: &mut egui::Ui, r: &Row) {
    if r.trailers.is_empty() {
        ui.add(egui::Label::new(egui::RichText::new("No trailer registered for this entry.").color(TEXT_DIM)));
        return;
    }
    ui.add(egui::Label::new(egui::RichText::new("Trailer preview would play here (online source).").color(TEXT_DIM)));
    ui.add_space(4.0);
    egui::Grid::new("trailers").striped(true).spacing(egui::vec2(6.0, 3.0)).show(ui, |ui| {
        for h in ["Player", "Quality", "Trailer"] {
            ui.add(egui::Label::new(egui::RichText::new(h).strong()));
        }
        ui.end_row();
        for t in &r.trailers {
            ui.label(t.source.clone());
            ui.label(t.quality.clone());
            ui.label(t.name.clone());
            ui.end_row();
        }
    });
}

// ── left trees ─────────────────────────────────────────────────────────

fn tree_movies(ui: &mut egui::Ui, app: &mut App) {
    let rows = app.visible_rows();
    let ctrl = ui.input(|i| i.modifiers.ctrl);
    egui::ScrollArea::vertical().id_salt("tree_movies").auto_shrink([false, false]).show(ui, |ui| {
        for (i, r) in rows.iter().enumerate() {
            let sel = app.multi.contains(&r.id) || app.selected == r.id;
            // Job 10: year + certification + metadata-availability count
            // (0..7) so the "bits" column is visible per row.
            let tail = format!(
                "{} · {} · {} bits",
                r.year.map(|y| y.to_string()).unwrap_or_default(),
                r.certification,
                metadata_bits(r)
            );
            if tree_row_id(ui, ui.scope_id().with("movie_row").with(i), 0, false, false, sel, r.title.as_str(), &tail, None).0 {
                if ctrl {
                    if app.multi.contains(&r.id) {
                        app.multi.remove(&r.id);
                    } else {
                        app.multi.insert(r.id);
                    }
                } else {
                    app.multi.clear();
                    app.multi.insert(r.id);
                }
                app.selected = r.id;
            }
        }
    });
}

fn tree_tv(ui: &mut egui::Ui, app: &mut App) {
    let rows = app.visible_rows();
    let ctrl = ui.input(|i| i.modifiers.ctrl);
    egui::ScrollArea::vertical().id_salt("tree_tv").auto_shrink([false, false]).show(ui, |ui| {
        for r in &rows {
            let sk = Node::Show(r.id);
            let open = app.expanded.contains(&sk);
            let sel = app.multi.contains(&r.id);
            let tail = format!("S{} E{} · {}", r.seasons_total, r.episodes_total, r.show_status);
            if tree_row_id(ui, sk.as_id(), 0, true, open, sel, r.title.as_str(), &tail, None).0 {
                if open {
                    app.expanded.remove(&sk);
                } else {
                    app.expanded.insert(sk);
                }
                if ctrl {
                    if app.multi.contains(&r.id) {
                        app.multi.remove(&r.id);
                    } else {
                        app.multi.insert(r.id);
                    }
                } else {
                    app.multi.clear();
                    app.multi.insert(r.id);
                }
                app.selected = r.id;
                app.sel_episode = None;
                app.sel_member = None;
            }
            if open {
                for s in &r.seasons {
                    let sek = Node::Season(r.id, s.number);
                    let sopen = app.expanded.contains(&sek);
                    let tail = format!("{} eps", s.episodes.len());
                    if tree_row_id(ui, sek.as_id(), 1, true, sopen, false, &format!("Season {}", s.number), &tail, None).0 {
                        if sopen {
                            app.expanded.remove(&sek);
                        } else {
                            app.expanded.insert(sek);
                        }
                        app.selected = r.id;
                        app.sel_episode = None;
                    }
                    if sopen {
                        for (ei, e) in s.episodes.iter().enumerate() {
                            // Watched marker (√ is in the default font; the
                            // dedicated ✓ glyph is not).
                            let mark = if e.watched { "√" } else { "" };
                            let tail = if mark.is_empty() {
                                e.runtime.clone()
                            } else {
                                format!("{} {mark}", e.runtime)
                            };
                            // Right-side indicators (per the reference UI):
                            // NFO · Artwork · Sub · Audio. Green ✓ = present,
                            // red ✗ = missing, empty field = unknown.
                            const FLAG_OK: Color32 = Color32::from_rgb(90, 190, 90);
                            const FLAG_NO: Color32 = Color32::from_rgb(200, 80, 80);
                            // √ = present, × = missing (both in the default
                            // font; the dedicated ✓/✗ glyphs are not).
                            let glyph = |s: crate::model::FlagState| -> (String, Color32) {
                                match s.as_option() {
                                    Some(true) => ("√".to_string(), FLAG_OK),
                                    Some(false) => ("×".to_string(), FLAG_NO),
                                    None => (String::new(), Color32::TRANSPARENT),
                                }
                            };
                            let indicators: Vec<(String, Color32)> = [
                                e.flags.nfo, e.flags.artwork,
                                e.flags.subtitles, e.flags.audio,
                            ]
                            .iter()
                            .map(|s| glyph(*s))
                            .collect();
                            if tree_row_id(
                                ui,
                                ui.scope_id().with("ep").with(r.id).with(s.number).with(ei),
                                2, false, false,
                                app.sel_episode == Some((s.number, ei)),
                                &format!("E{:02} {}", e.number, e.title),
                                &tail,
                                Some(&indicators),
                            ).0
                            {
                                // Selecting an episode shows that episode's
                                // metadata in the Details pane (abstract,
                                // aired date, guest stars, director, fanart,
                                // …). The show row stays the multi-select
                                // anchor.
                                app.selected = r.id;
                                app.sel_episode = Some((s.number, ei));
                                app.sel_member = None;
                            }
                        }
                    }
                }
            }
        }
    });
}

fn tree_sets(ui: &mut egui::Ui, app: &mut App) {
    let rows = app.visible_rows();
    let ctrl = ui.input(|i| i.modifiers.ctrl);
    egui::ScrollArea::vertical().id_salt("tree_sets").auto_shrink([false, false]).show(ui, |ui| {
        for r in &rows {
            let sk = Node::Set(r.id);
            let open = app.expanded.contains(&sk);
            let sel = app.multi.contains(&r.id);
            let tail = format!("{} movies · {}", r.members.len(), r.runtime);
            if tree_row_id(ui, sk.as_id(), 0, true, open, sel, r.title.as_str(), &tail, None).0 {
                if open {
                    app.expanded.remove(&sk);
                } else {
                    app.expanded.insert(sk);
                }
                if ctrl {
                    if app.multi.contains(&r.id) {
                        app.multi.remove(&r.id);
                    } else {
                        app.multi.insert(r.id);
                    }
                } else {
                    app.multi.clear();
                    app.multi.insert(r.id);
                }
                app.selected = r.id;
                app.sel_member = None;
                app.sel_episode = None;
            }
            if open {
                for (i, m) in r.members.iter().enumerate() {
                    let mk = Node::Member(r.id, i);
                    let tail = r
                        .member_details
                        .get(i)
                        .map(|d| d.year.clone())
                        .filter(|y| !y.is_empty())
                        .map(|y| format!("({y})"))
                        .unwrap_or_default();
                    if tree_row_id(ui, mk.as_id(), 1, false, false, app.sel_member == Some(i), m, &tail, None).0 {
                        app.selected = r.id;
                        app.sel_member = Some(i);
                        app.sel_episode = None;
                    }
                }
            }
        }
    });
}

// ── right pane: tabs + content ─────────────────────────────────────────

fn right_pane(ui: &mut egui::Ui, app: &mut App) {
    let tabs = app.category.panels();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for p in tabs {
            if tab_btn(ui, p.label(), app.panel == *p) {
                app.panel = *p;
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add(egui::Button::new("↻ Refresh").fill(Color32::TRANSPARENT)).clicked() {
                match app.category {
                    Category::Movies => crate::backend::refresh(app, "Refresh movies"),
                    Category::TvShows => crate::backend::refresh(app, "Refresh TV shows"),
                    Category::MovieSets => crate::backend::refresh(app, "Refresh sets"),
                }
            }
        });
    });
    ui.add_space(4.0);

    egui::ScrollArea::vertical().id_salt("details_pane").show(ui, |ui| {
        // Clone the row: the view fns may borrow `app` mutably (texture cache).
        let row: Option<Row> = app.selected_row().cloned();
        match row {
            Some(r) => {
                let r = &r;
                match app.panel {
                    PanelTab::Details => view_details(ui, app, r),
                    PanelTab::Cast => view_cast(ui, app, r),
                    PanelTab::MediaFiles => view_files(ui, r),
                    PanelTab::Artwork => view_artwork(ui, app, r),
                    PanelTab::Trailer => view_trailer(ui, r),
                }
            }
            None => {
                ui.add(egui::Label::new(egui::RichText::new("Select an entry from the list to show its details.").color(TEXT_DIM)));
                ui.add_space(10.0);
                let (rect, _) = ui.allocate_exact_size(egui::vec2(150.0, 215.0), egui::Sense::hover());
                ui.painter().rect_filled(rect, 4.0, THUMB);
                ui.painter().rect_stroke(rect, 4.0, egui::Stroke::new(1.0f32, EDGE), egui::StrokeKind::Middle);
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "Poster",
                    egui::FontId::proportional(11.0),
                    TEXT_DIM,
                );
            }
        }
        ui.add_space(12.0);
    });
}

// ── dialogs ────────────────────────────────────────────────────────────

/// Draw an editable list of folders (one `TextEdit` per folder with a `×`
/// remove button) and return the index the user asked to remove, if any.
///
/// Shared by the movie and TV-show folder sections of the Options window so
/// the two lists behave identically (Job 21).
fn folder_list(
    ui: &mut egui::Ui,
    folders: &mut Vec<String>,
    empty_hint: &str,
) -> Option<usize> {
    let mut to_remove: Option<usize> = None;
    if folders.is_empty() {
        ui.add(
            egui::Label::new(
                egui::RichText::new(format!("({empty_hint})")).color(TEXT_DIM).size(11.0),
            ),
        );
        return None;
    }
    for (i, f) in folders.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ui.add_sized(
                egui::vec2(80.0, 16.0),
                egui::Label::new(egui::RichText::new("Folder:").color(TEXT_DIM)),
            );
            ui.add(egui::TextEdit::singleline(f).min_size(egui::vec2(300.0, 18.0)));
            if ui.add(egui::Button::new("×").fill(Color32::TRANSPARENT)).clicked() {
                to_remove = Some(i);
            }
        });
    }
    to_remove
}

/// Pull the IMDb id out of a row's `external_id` display string.
///
/// `Row::external_id` is a human-readable summary built by the backend
/// (e.g. `"TMDB 27205 · IMDB tt1375666"` or `"TVDB 81189 · TMDB 1396 ·
/// IMDB tt0903747"`), not a single id, so the IMDb part has to be picked
/// out of it. Returns an empty string when there is none — providers then
/// fall back to a title search, which still works.
fn imdb_id_from_external(external_id: &str) -> String {
    external_id
        .split(|c| c == '·' || c == '\n')
        .filter_map(|part| part.trim().strip_prefix("IMDB "))
        .next()
        .map(|id| id.trim().to_string())
        .filter(|id| id.starts_with("tt") && id.len() > 2)
        .unwrap_or_default()
}

/// Trim every entry and drop the blanks/whitespace-only ones.
///
/// Used when the Options window's folder lists are persisted: an empty
/// `TextEdit` the user added and left blank must not end up as a bogus
/// folder in `settings.json`.
fn trimmed_nonempty(list: &[String]) -> Vec<String> {
    list.iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
}

fn ctx_of(ui: &egui::Ui) -> &egui::Context {
    ui.ctx()
}

fn dlg_options(ui: &mut egui::Ui, app: &mut App) {
    if !app.opts_open {
        return;
    }
    egui::Window::new("Options")
        .min_size(egui::vec2(440.0, 0.0))
        .collapsible(false)
        .resizable(true)
        .default_pos(egui::pos2(200.0, 120.0))
        .show(ctx_of(ui), |ui| {
            ui.add(egui::Label::new(egui::RichText::new("General").strong().size(13.0)));
            ui.add_space(4.0);
            // Source + Language: egui 0.28 ComboBox::show_ui is `FnOnce`,
            // so we can `*app` out via `&mut` capture and write the result
            // back in the same frame.
            ui.horizontal(|ui| {
                ui.add_sized(egui::vec2(80.0, 16.0), egui::Label::new(egui::RichText::new("Source:").color(TEXT_DIM)));
                let cur = app.opt_source.clone();
                let mut next_src: Option<String> = None;
                let _ = egui::ComboBox::from_id_salt("dialog_opts_source")
                    .selected_text(cur.clone())
                    .width(160.0)
                    .show_ui(ui, |ui| {
                        for s in ["tmdb", "tvdb", "imdb"] {
                            if ui.selectable_label(cur == s, s.to_string()).clicked() {
                                next_src = Some(s.to_string());
                                break;
                            }
                        }
                        // Keep the popup open until the user clicks away so
                        // they can switch between sources. The next frame's
                        // `.selected_text(cur)` will render the new pick
                        // because we write it into app.opt_source below.
                        None::<()>
                    });
                if let Some(v) = next_src {
                    app.opt_source = v;
                    app.status = format!("Source set to {}", app.opt_source);
                }
                ui.add_space(12.0);

                ui.add_sized(egui::vec2(80.0, 16.0), egui::Label::new(egui::RichText::new("Language:").color(TEXT_DIM)));
                let cur = app.opt_language.clone();
                let mut next_lang: Option<String> = None;
                let _ = egui::ComboBox::from_id_salt("dialog_opts_language")
                    .selected_text(cur.clone())
                    .width(90.0)
                    .show_ui(ui, |ui| {
                        for s in ["EN", "DE", "FR", "ES"] {
                            if ui.selectable_label(cur == s, s.to_string()).clicked() {
                                next_lang = Some(s.to_string());
                                break;
                            }
                        }
                        None::<()>
                    });
                if let Some(v) = next_lang {
                    app.opt_language = v;
                }
            });
            ui.add_space(6.0);
            ui.checkbox(&mut app.opt_tmdb, "Enable TMDB as default source");
            ui.checkbox(&mut app.opt_tvdb, "Enable TVDB as source");
            ui.checkbox(&mut app.opt_imdb, "Enable IMDB as source");
            ui.add_space(4.0);
            ui.checkbox(&mut app.opt_adult, "Allow adult metadata (TMDB)");
            ui.add_space(8.0);

            // ── Movie folders (Job 21: a list, like TV shows) ──
            ui.add(egui::Label::new(egui::RichText::new("Movies").strong().size(13.0)));
            ui.add_space(4.0);
            if let Some(i) = folder_list(ui, &mut app.opt_folder, "no movie folders configured") {
                app.opt_folder.remove(i);
            }
            if ui.add(egui::Button::new("＋ Add movie folder")).clicked() {
                app.opt_folder.push(String::new());
            }
            ui.add_space(8.0);

            // ── TV shows directories (multi, addable/removable) ──
            ui.add(egui::Label::new(egui::RichText::new("TV shows").strong().size(13.0)));
            ui.add_space(4.0);
            if let Some(i) = folder_list(ui, &mut app.opt_tv_folders, "no TV show folders configured") {
                app.opt_tv_folders.remove(i);
            }
            if ui.add(egui::Button::new("＋ Add TV show folder")).clicked() {
                app.opt_tv_folders.push(String::new());
            }
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                ui.add(egui::Label::new(egui::RichText::new("Download:").color(TEXT_DIM)));
                ui.checkbox(&mut app.opt_artwork, "Artwork");
                ui.checkbox(&mut app.opt_subtitles, "Subtitles");
                ui.checkbox(&mut app.opt_trailers, "Trailers");
            });
            ui.add_space(4.0);

            // ── TMDB API key (used by Search & Identify) ──
            ui.horizontal(|ui| {
                ui.add_sized(egui::vec2(80.0, 16.0), egui::Label::new(egui::RichText::new("TMDB key:").color(TEXT_DIM)));
                ui.add(egui::TextEdit::singleline(&mut app.opt_tmdb_key).min_size(egui::vec2(300.0, 20.0)).password(true).hint_text("TMDB API v3 key (optional — works without one; get yours free at themoviedb.org/settings/api)"));
            });
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.add_sized(egui::vec2(80.0, 16.0), egui::Label::new(egui::RichText::new("OMDb key:").color(TEXT_DIM)));
                ui.add(egui::TextEdit::singleline(&mut app.opt_omdb_key).min_size(egui::vec2(300.0, 20.0)).password(true).hint_text("OMDb API key (only the 32-character key, not the full URL — free at omdbapi.com/apikey.aspx)"));
            });
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.add_sized(egui::vec2(80.0, 16.0), egui::Label::new(egui::RichText::new("Moviemeter:").color(TEXT_DIM)));
                ui.add(egui::TextEdit::singleline(&mut app.opt_moviemeter_key).min_size(egui::vec2(300.0, 20.0)).password(true).hint_text("Moviemeter token"));
            });
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.add_sized(egui::vec2(80.0, 16.0), egui::Label::new(egui::RichText::new("Trakt key:").color(TEXT_DIM)));
                ui.add(egui::TextEdit::singleline(&mut app.opt_trakt_key).min_size(egui::vec2(300.0, 20.0)).password(true).hint_text("Trakt client ID"));
            });
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.add_sized(egui::vec2(80.0, 16.0), egui::Label::new(egui::RichText::new("TVDB key:").color(TEXT_DIM)));
                ui.add(egui::TextEdit::singleline(&mut app.opt_tvdb_key).min_size(egui::vec2(300.0, 20.0)).password(true).hint_text("TVDB API key"));
            });
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.add_sized(egui::vec2(80.0, 16.0), egui::Label::new(egui::RichText::new("SportsDB:").color(TEXT_DIM)));
                ui.add(egui::TextEdit::singleline(&mut app.opt_thesportsdb_key).min_size(egui::vec2(300.0, 20.0)).password(true).hint_text("TheSportsDB v2 API key"));
            });
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.add_sized(egui::vec2(80.0, 16.0), egui::Label::new(egui::RichText::new("AniDB key:").color(TEXT_DIM)));
                ui.add(egui::TextEdit::singleline(&mut app.opt_anidb_key).min_size(egui::vec2(300.0, 20.0)).password(true).hint_text("AniDB API key"));
            });
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.add_sized(egui::vec2(80.0, 16.0), egui::Label::new(egui::RichText::new("FanartTV:").color(TEXT_DIM)));
                ui.add(egui::TextEdit::singleline(&mut app.opt_fanarttv_key).min_size(egui::vec2(300.0, 20.0)).password(true).hint_text("Fanart.tv API key"));
            });
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.add_sized(egui::vec2(80.0, 16.0), egui::Label::new(egui::RichText::new("Subdl key:").color(TEXT_DIM)));
                ui.add(egui::TextEdit::singleline(&mut app.opt_subdl_key).min_size(egui::vec2(300.0, 20.0)).password(true).hint_text("Subdl API key"));
            });
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.add_sized(egui::vec2(80.0, 16.0), egui::Label::new(egui::RichText::new("OSubs key:").color(TEXT_DIM)));
                ui.add(egui::TextEdit::singleline(&mut app.opt_opensubtitles_key).min_size(egui::vec2(300.0, 20.0)).password(true).hint_text("OpenSubtitles API key"));
            });
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.add_sized(egui::vec2(80.0, 16.0), egui::Label::new(egui::RichText::new("OSubs.com:").color(TEXT_DIM)));
                ui.add(egui::TextEdit::singleline(&mut app.opt_opensubtitles_com_key).min_size(egui::vec2(300.0, 20.0)).password(true).hint_text("OpenSubtitles.com API key"));
            });
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.add_sized(egui::vec2(80.0, 16.0), egui::Label::new(egui::RichText::new("MDBList:").color(TEXT_DIM)));
                ui.add(egui::TextEdit::singleline(&mut app.opt_mdblist_key).min_size(egui::vec2(300.0, 20.0)).password(true).hint_text("MDBList API key (optional)"));
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new("Cancel")).clicked() {
                        // Discard the edits: restore the persisted settings
                        // over the live fields, so closing the dialog without
                        // saving really has no effect.
                        app.opts_open = false;
                        let saved = crate::settings::load(&app.settings_dir_for_ui());
                        app.apply_settings(&saved);
                        app.status = "Options unchanged.".into();
                    }
                    if ui.add(egui::Button::new("OK")).clicked() {
                        app.opts_open = false;
                        // Job 20: this is the write that used to be missing —
                        // without it every setting was lost on restart.
                        app.save_settings();
                    }
                });
            });
        });
}

fn dlg_add(ui: &mut egui::Ui, app: &mut App) {
    if !app.add_open {
        return;
    }
    egui::Window::new(format!("Add {} entry", app.category.label()))
        .min_size(egui::vec2(320.0, 0.0))
        .collapsible(false)
        .resizable(true)
        .default_pos(egui::pos2(300.0, 160.0))
        .show(ctx_of(ui), |ui| {
            ui.horizontal(|ui| {
                ui.add_sized(egui::vec2(70.0, 16.0), egui::Label::new(egui::RichText::new("Title:").color(TEXT_DIM)));
                ui.add(egui::TextEdit::singleline(&mut app.add_title).hint_text("e.g. Aurora Horizon"));
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add_sized(egui::vec2(70.0, 16.0), egui::Label::new(egui::RichText::new("Year:").color(TEXT_DIM)));
                ui.add(egui::TextEdit::singleline(&mut app.add_year).min_size(egui::vec2(70.0, 20.0)));
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new("Cancel")).clicked() {
                        app.add_open = false;
                    }
                    if ui.add(egui::Button::new("Add entry")).clicked() {
                        let t = app.add_title.trim().to_string();
                        let y = app.add_year.trim().parse().ok();
                        app.status = crate::backend::add_entry(app, &t, y);
                        app.add_open = false;
                        app.add_title.clear();
                        app.add_year.clear();
                    }
                });
            });
        });
}

/// Export-list dialog (Job 28: Java MovieExportAction / templates).
/// Writes the selection to CSV / M3U / JSON via the jmte-subset engine.
fn dlg_export(ui: &mut egui::Ui, app: &mut App) {
    if !app.export_open {
        return;
    }
    let formats = ["CSV", "M3U", "JSON"];
    let mut do_export = false;
    egui::Window::new("Export list")
        .min_size(egui::vec2(420.0, 0.0))
        .collapsible(false)
        .resizable(true)
        .default_pos(egui::pos2(300.0, 180.0))
        .show(ctx_of(ui), |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Target file:").color(TEXT_DIM));
                ui.add(
                    egui::TextEdit::singleline(&mut app.export_path)
                        .min_size(egui::vec2(260.0, 20.0))
                        .hint_text("/path/to/export.csv"),
                );
            });
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Format:").color(TEXT_DIM));
                egui::ComboBox::from_id_salt("export_format")
                    .selected_text(formats[app.export_format.min(formats.len() - 1)])
                    .show_ui(ui, |ui| {
                        for (i, f) in formats.iter().enumerate() {
                            ui.selectable_value(&mut app.export_format, i, *f);
                        }
                    });
                ui.colored_label(
                    TEXT_DIM,
                    egui::RichText::new(format!(
                        "{} entries selected",
                        app.multi.len().max(if app.multi.is_empty() { 1 } else { 0 })
                    ))
                    .size(10.5),
                );
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new("Cancel")).clicked() {
                        app.export_open = false;
                    }
                    if ui.add(egui::Button::new("Export")).clicked() {
                        let path = app.export_path.clone();
                        let fmt = app.export_format;
                        app.status = crate::backend::export_list(app, &path, fmt);
                        app.export_open = false;
                    }
                });
            });
        });
}

fn dlg_del(ui: &mut egui::Ui, app: &mut App) {
    if !app.del_open {
        return;
    }
    egui::Window::new("Remove entry")
        .min_size(egui::vec2(300.0, 0.0))
        .collapsible(false)
        .resizable(true)
        .default_pos(egui::pos2(340.0, 200.0))
        .show(ctx_of(ui), |ui| {
            let sel = app.selected_row().map(|r| r.title.clone()).unwrap_or_else(|| "<no selection>".to_string());
            ui.add(egui::Label::new(
                egui::RichText::new(format!("Remove {sel} from the {} list?", app.category.label())).strong(),
            )
            .wrap_mode(egui::TextWrapMode::Extend));
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(egui::RichText::new("This removes the entry from the library (metadata stores + database). Media files on disk are not touched.").color(TEXT_DIM).size(11.0))
                    .wrap_mode(egui::TextWrapMode::Extend),
            );
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new("Cancel")).clicked() {
                        app.del_open = false;
                    }
                    if ui.add(egui::Button::new("Remove")).clicked() {
                        let id = app.selected;
                        app.status = crate::backend::remove_entry(app, id);
                        app.del_open = false;
                    }
                });
            });
        });
}

/// Edit details dialog (Edit → Edit details): prefilled with the stored
/// values of the selected entry; Save persists them, Cancel discards.
fn dlg_edit(ui: &mut egui::Ui, app: &mut App) {
    if !app.edit_open {
        return;
    }
    let title_label = match app.selected_row() {
        Some(r) => r.title.clone(),
        None => String::new(),
    };
    egui::Window::new(format!("Edit details — {}", if title_label.is_empty() { "entry" } else { title_label.as_str() }))
        .min_size(egui::vec2(460.0, 0.0))
        .collapsible(false)
        .resizable(true)
        .show(ctx_of(ui), |ui| {
            ui.horizontal(|ui| {
                ui.add_sized(egui::vec2(70.0, 16.0), egui::Label::new(egui::RichText::new("Title:").color(TEXT_DIM)));
                ui.add(egui::TextEdit::singleline(&mut app.edit_title).hint_text("Title"));
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add_sized(egui::vec2(70.0, 16.0), egui::Label::new(egui::RichText::new("Year:").color(TEXT_DIM)));
                ui.add(egui::TextEdit::singleline(&mut app.edit_year).hint_text("e.g. 1999").min_size(egui::vec2(80.0, 20.0)));
            });
            ui.add_space(4.0);
            ui.add(egui::Label::new(egui::RichText::new("Plot / abstract:").color(TEXT_DIM)));
            ui.add(
                egui::TextEdit::multiline(&mut app.edit_plot)
                    .hint_text("Abstract")
                    .desired_width(f32::INFINITY)
                    .min_size(egui::vec2(0.0, 120.0)),
            );
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new("Cancel")).clicked() {
                        app.edit_open = false;
                        app.status = "Edit: cancelled.".into();
                    }
                    if ui.add(egui::Button::new("Save")).clicked() {
                        app.save_edit();
                    }
                });
            });
        });
}

// ── Bulk edit dialog (Job 18: Java MovieBulkEditAction / BulkEditDialog) ──

/// Bulk edit dialog (Edit → Bulk edit): apply year / language / genres /
/// watched / rating to *every selected* entry at once. Un-checked fields
/// are left untouched (mirrors the Java `BulkEditDialog` semantics of
/// only applying the fields the user enabled).
fn dlg_bulk(ui: &mut egui::Ui, app: &mut App) {
    if !app.bulk_open {
        return;
    }
    let n = if app.multi.is_empty() { 1 } else { app.multi.len() };
    egui::Window::new(format!("Bulk edit — {n} entr(y/ies) in {}", app.category.label()))
        .min_size(egui::vec2(440.0, 0.0))
        .collapsible(false)
        .resizable(true)
        .show(ctx_of(ui), |ui| {
            if app.category == crate::model::Category::MovieSets {
                ui.add(egui::Label::new(
                    egui::RichText::new("Bulk edit only applies to movies and TV shows.").color(TEXT_DIM),
                ).wrap_mode(egui::TextWrapMode::Extend));
                ui.add_space(10.0);
            } else {
                ui.add(egui::Label::new(
                    egui::RichText::new(format!("Fields marked will be applied to {n} selected {}. Unmarked fields stay untouched.", app.category.label())).color(TEXT_DIM).size(11.0),
                )
                .wrap_mode(egui::TextWrapMode::Extend));
                ui.add_space(8.0);

                ui.horizontal(|ui| {
                    ui.add(egui::Checkbox::new(&mut app.bulk_year, "Year:"));
                    ui.add(egui::TextEdit::singleline(&mut app.bulk_year_value).hint_text("e.g. 1999").min_size(egui::vec2(70.0, 20.0)));
                });
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    ui.add(egui::Checkbox::new(&mut app.bulk_language, "Language:"));
                    ui.add(egui::TextEdit::singleline(&mut app.bulk_language_value).hint_text("e.g. en, de").min_size(egui::vec2(90.0, 20.0)));
                });
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    ui.add(egui::Checkbox::new(&mut app.bulk_genres, "Genres (comma-sep):"));
                    ui.add(egui::TextEdit::singleline(&mut app.bulk_genres_value).hint_text("e.g. Action, Sci-Fi").min_size(egui::vec2(160.0, 20.0)));
                });
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    ui.add(egui::Checkbox::new(&mut app.bulk_watched, "Watched:"));
                    if app.bulk_watched {
                        ui.add(egui::Checkbox::new(&mut app.bulk_watched_value, "mark as watched (untick = reset)"));
                    }
                });
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    ui.add(egui::Checkbox::new(&mut app.bulk_rating, "Rating (0–10):"));
                    ui.add(egui::TextEdit::singleline(&mut app.bulk_rating_value).hint_text("e.g. 8.5").min_size(egui::vec2(70.0, 20.0)));
                });
                ui.add_space(10.0);
            }

            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new("Cancel")).clicked() {
                        app.bulk_open = false;
                    }
                    if ui.add(egui::Button::new("Apply")).clicked() {
                        app.status = crate::backend::bulk_edit(app);
                        app.bulk_open = false;
                    }
                });
            });
        });
}

// ── Rename preview dialog (Java MovieRenamerPreviewDialog) ──────────────

/// Rename preview: a dry-run table (entry + old → new file paths) plus the
/// list of stale files the real rename would delete. Selecting a row shows
/// its per-file mapping; "Rename" applies the real rename for the selected
/// rows only, "Close" discards the preview (nothing on disk was touched).
fn dlg_rename_preview(ui: &mut egui::Ui, app: &mut App) {
    if !app.rename_preview_open {
        return;
    }
    // Clone the preview data up front so the window closure can still take
    // `app` by `&mut` for actions (the egui closure borrows `app` for the
    // whole frame, which would otherwise fight with the `rename_cleanup` call).
    let rows = app.rename_preview_rows.clone();
    let details = app.rename_preview_details.clone();
    let selected = app.rename_preview_selected.min(rows.len().saturating_sub(1));

    let mut do_rename = false;

    egui::Window::new(format!("Rename preview — {}", app.category.label()))
        .min_size(egui::vec2(820.0, 0.0))
        .max_size(egui::vec2(1100.0, f32::INFINITY))
        .resizable(true)
        .show(ctx_of(ui), |ui| {
            ui.add(egui::Label::new(
                egui::RichText::new(
                    "Nothing on disk has changed yet. Check the item(s) to rename and press Rename — or Close to discard the preview.",
                )
                .color(TEXT_DIM)
                .size(11.0),
            )
            .wrap_mode(egui::TextWrapMode::Extend));
            ui.add(egui::Checkbox::new(&mut app.rename_preview_hide_unchanged, "Hide unchanged files"));
            let mut all_checked_box = !rows.is_empty()
                && app.rename_preview_checked.len() == rows.len();
            if ui
                .add(egui::Checkbox::new(&mut all_checked_box, "Select all"))
                .changed()
            {
                if all_checked_box {
                    app.rename_preview_checked = (0..rows.len()).collect();
                } else {
                    app.rename_preview_checked.clear();
                }
            }
            ui.add_space(6.0);

            let detail = details.get(selected);

            // Split layout: [entries table | per-file details]
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width().clamp(280.0, 420.0));
                    ui.add(egui::Label::new(egui::RichText::new("Entry").strong().size(10.5)));
                    egui::ScrollArea::vertical()
                        .id_salt("rename_preview_rows")
                        .auto_shrink([false, false])
                        .max_height(ui.available_height().max(140.0))
                        .show(ui, |ui| {
                            for (i, r) in rows.iter().enumerate() {
                                let is_sel = i == selected;
                                let hidden = app.rename_preview_hide_unchanged && r.changed_files == 0;
                                if hidden {
                                    continue;
                                }
                                let mut checked = app.rename_preview_checked.contains(&i);
                                let row_resp = ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    if ui
                                        .add_sized(
                                            egui::vec2(14.0, 18.0),
                                            egui::Checkbox::new(&mut checked, ""),
                                        )
                                        .clicked()
                                    {
                                        if checked {
                                            app.rename_preview_checked.insert(i);
                                        } else {
                                            app.rename_preview_checked.remove(&i);
                                        }
                                    }
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(if r.problem { "⚠ " } else { "" }).color(if r.problem { ACCENT } else { egui::Color32::TRANSPARENT }),
                                        ),
                                    );
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(r.entry.clone()).strong().size(11.5),
                                        )
                                        .truncate(),
                                    );
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(format!(
                                                "{} moved, {} unchanged",
                                                r.changed_files, r.unchanged_files
                                            ))
                                            .size(9.5)
                                            .color(TEXT_DIM)
                                            .weak(),
                                        ),
                                    );
                                });
                                let rect = row_resp.response.rect;
                                if is_sel {
                                    ui.painter().rect_filled(rect, 0.0, ROW_SEL);
                                    ui.painter().vline(
                                        rect.min.x,
                                        egui::Rangef::new(f32::from(rect.min.y), f32::from(rect.max.y)),
                                        egui::Stroke::new(2.0f32, ACCENT),
                                    );
                                }
                                if row_resp.response.clicked() {
                                    app.rename_preview_selected = i;
                                }
                            }
                        });
                });

                ui.vertical(|ui| {
                    ui.set_width(ui.available_width().max(260.0));
                    if let Some(d) = detail {
                        ui.add(egui::Label::new(egui::RichText::new(d.entry.clone()).strong().size(12.5)));
                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            ui.add(egui::Label::new(egui::RichText::new("Old:").size(10.5).color(TEXT_DIM)));
                            ui.add(egui::Label::new(egui::RichText::new(d.old_folder.clone()).monospace().size(10.5)).truncate());
                        });
                        ui.horizontal(|ui| {
                            ui.add(egui::Label::new(egui::RichText::new("New:").size(10.5).color(TEXT_DIM)));
                            ui.add(egui::Label::new(egui::RichText::new(d.new_folder.clone()).monospace().size(10.5)).truncate());
                        });
                        ui.add_space(4.0);
                        ui.add(egui::Label::new(egui::RichText::new("Files (old → new)").strong().size(10.5)));
                        egui::ScrollArea::vertical()
                            .id_salt("rename_preview_files")
                            .auto_shrink([false, false])
                            .max_height(ui.available_height().max(100.0))
                            .show(ui, |ui| {
                                for f in &d.files {
                                    let changed = f.old_path != f.new_path;
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        ui.add(egui::Label::new(egui::RichText::new(f.kind.clone()).size(9.0).color(TEXT_DIM)).truncate());
                                        ui.add(egui::Label::new(egui::RichText::new(f.old_path.clone()).monospace().size(10.0).color(TEXT_DIM)).truncate());
                                        ui.add(egui::Label::new(egui::RichText::new("→").color(TEXT_DIM)));
                                        ui.add(egui::Label::new(egui::RichText::new(f.new_path.clone()).monospace().size(10.0).color(if changed { ACCENT } else { TEXT_DIM })).truncate());
                                    });
                                }
                                if !d.deleted.is_empty() {
                                    ui.add_space(4.0);
                                    ui.add(egui::Label::new(egui::RichText::new(format!("Cleanup would delete {} stale file(s):", d.deleted.len())).size(10.0).color(TEXT_DIM)));
                                    for x in d.deleted.iter() {
                                        ui.add(egui::Label::new(egui::RichText::new(format!("  ✗ {x}")).monospace().size(10.0).color(TEXT_DIM)).truncate());
                                    }
                                }
                            });
                    } else {
                        ui.add(egui::Label::new(egui::RichText::new("No entry selected.").color(TEXT_DIM).size(11.0)));
                    }
                });
            });

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new("Close")).clicked() {
                        app.rename_preview_open = false;
                        app.status = "Rename preview: discarded (nothing was renamed).".into();
                    }
                    let n_checked = app.rename_preview_checked.len();
                    if ui
                        .add(egui::Button::new(format!("Rename {n_checked} item(s)")).fill(ACCENT).min_size(egui::vec2(120.0, 24.0)))
                        .clicked()
                    {
                        app.rename_preview_open = false;
                        if app.rename_preview_checked.is_empty() {
                            app.status = "Rename preview: no item(s) checked — nothing renamed.".into();
                        } else {
                            let keep: HashSet<u64> = app
                                .rename_preview_checked
                                .iter()
                                .filter_map(|&i| rows.get(i).map(|r| r.row_id))
                                .collect();
                            app.rename_preview_scope = Some(keep);
                            // The actual rename is performed after the window
                            // closure releases its borrow on `app`.
                            do_rename = true;
                        }
                    }
                });
            });
        });

    // Perform the real rename only after the egui window closure has
    // released its borrow of `app` (it mutates `app` through the dialog).
    if do_rename {
        let action = app.rename_preview_action.clone();
        crate::backend::rename_cleanup(app, &action);
        app.rename_preview_scope = None;
    }
}

// ── Edit cast dialog (Java person-edit of the movie/show editor) ────────

/// Edit the cast / crew of the selected entry: a person list (name + role
/// + person type) with "Add" and "Remove". "Save" replaces the entry's
/// person vectors in storage; "Cancel" discards the working copy.
/// The Subtitle search window (Job 27).
///
/// Lists what each configured provider returned. A provider that is
/// unauthorised or unreachable is shown as skipped rather than silently
/// absent, so the user can tell "no subtitles" from "no API key".
fn dlg_subtitles(ui: &mut egui::Ui, app: &mut App) {
    if !app.subs_open {
        return;
    }
    let mut run = false;
    let mut close = false;
    egui::Window::new("Subtitle search")
        .min_size(egui::vec2(460.0, 0.0))
        .collapsible(false)
        .resizable(true)
        .default_pos(egui::pos2(260.0, 140.0))
        .show(ctx_of(ui), |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Title:").color(TEXT_DIM));
                ui.add(
                    egui::TextEdit::singleline(&mut app.subs_query)
                        .min_size(egui::vec2(240.0, 20.0))
                        .hint_text("search for a title"),
                );
                if ui.button("Search").clicked() {
                    run = true;
                }
            });
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("IMDb id:").color(TEXT_DIM));
                ui.add(
                    egui::TextEdit::singleline(&mut app.subs_imdb_id)
                        .min_size(egui::vec2(120.0, 20.0))
                        .hint_text("tt01375666 (optional — better results)"),
                );
                ui.separator();
                let have_key = !app.opt_subdl_key.trim().is_empty()
                    || !app.opt_opensubtitles_key.trim().is_empty()
                    || !app.opt_opensubtitles_com_key.trim().is_empty();
                if !have_key {
                    ui.colored_label(
                        TEXT_DIM,
                        egui::RichText::new("no subtitle API key set — see Options").size(10.5),
                    );
                }
            });
            if run {
                app.subs_download_status.clear();
                app.run_subtitle_search();
            }

            // Download the best hit of each provider next to the selected
            // movie (Job 28: Java MovieSubtitleSearchAndDownloadTask).
            if !app.subs_results.is_empty()
                && ui.button("Download best subtitle").clicked()
            {
                let results = app.subs_results.clone();
                let status = crate::backend::download_subtitles(app, &results);
                app.subs_download_status = status.clone();
                app.status = status;
            }
            if !app.subs_download_status.is_empty() {
                ui.colored_label(
                    Color32::from_rgb(140, 190, 140),
                    egui::RichText::new(app.subs_download_status.as_str()).size(10.5),
                );
            }

            ui.add_space(6.0);
            ui.add(egui::Separator::default().horizontal().spacing(4.0));
            if !app.subs_searched {
                ui.colored_label(TEXT_DIM, egui::RichText::new("Enter a title and press Search.").size(11.0));
            } else if app.subs_results.is_empty() {
                ui.colored_label(TEXT_DIM, egui::RichText::new("No provider was queried.").size(11.0));
            } else {
                for res in &app.subs_results {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(format!("{}:", res.provider)).strong().size(12.0));
                        if let Some(e) = &res.error {
                            ui.colored_label(
                                Color32::from_rgb(200, 120, 120),
                                egui::RichText::new(format!("skipped — {e}")).size(10.5),
                            );
                        } else {
                            ui.label(egui::RichText::new(format!("{} result(s)", res.hits.len())).size(10.5));
                        }
                    });
                    for hit in res.hits.iter().take(25) {
                        ui.horizontal(|ui| {
                            ui.label(
                            egui::RichText::new(hit.language.trim()).monospace().size(10.0),
                        );
                            let name = if hit.release_name.is_empty() {
                                hit.title.as_str()
                            } else {
                                hit.release_name.as_str()
                            };
                            ui.label(egui::RichText::new(name).size(11.0));
                            if hit.votes > 0 {
                                ui.label(
                                    egui::RichText::new(format!("{} votes", hit.votes))
                                        .color(TEXT_DIM)
                                        .size(10.0),
                                );
                            }
                        });
                    }
                }
            }

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new("Close")).clicked() {
                        close = true;
                    }
                });
            });
        });
    if close {
        app.subs_open = false;
    }
}

fn dlg_cast(ui: &mut egui::Ui, app: &mut App) {
    if !app.cast_open {
        return;
    }
    let mut do_save = false;
    let mut do_add = false;

    egui::Window::new(format!("Edit cast — {}", app.cast_title))
        .min_size(egui::vec2(560.0, 0.0))
        .resizable(true)
        .show(ctx_of(ui), |ui| {
            ui.add(
                egui::Label::new(
                    egui::RichText::new("Add, remove or relabel the people credited on this entry.")
                        .size(11.0),
                )
                .wrap_mode(egui::TextWrapMode::Extend),
            );
            ui.add_space(6.0);

            let entries = &app.cast_entries;
            let selected = app.cast_selected.min(entries.len().saturating_sub(1));

            egui::ScrollArea::vertical()
                .id_salt("cast_entries")
                .auto_shrink([false, false])
                .max_height(ui.available_height().max(260.0))
                .show(ui, |ui| {
                    for (i, e) in entries.iter().enumerate() {
                        let is_sel = i == selected;
                        if is_sel {
                            ui.painter().rect_filled(
                                egui::Rect::from_min_max(
                                    ui.cursor().min,
                                    ui.cursor().min + egui::vec2(ui.available_width(), 24.0),
                                ),
                                2.0,
                                ROW_SEL,
                            );
                        }
                        let row = ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(e.name.clone()).strong().size(11.5),
                                )
                                .truncate(),
                            );
                            if !e.role.is_empty() {
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(e.role.clone()).size(10.5).color(TEXT_DIM),
                                    )
                                    .truncate(),
                                );
                            }
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(format!("({})", e.person_type)).size(9.5).color(TEXT_DIM),
                                ),
                            );
                        });
                        if row.response.clicked() {
                            app.cast_selected = i;
                        }
                    }
                    if entries.is_empty() {
                        ui.add(egui::Label::new(
                            egui::RichText::new("No people on this entry yet.").size(11.0).color(TEXT_DIM),
                        ));
                    }
                });
            ui.add_space(8.0);

            ui.add(egui::Label::new(egui::RichText::new("Add person").strong().size(10.5)));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.add(egui::Label::new(egui::RichText::new("Name").size(10.5).color(TEXT_DIM)));
                ui.add(egui::TextEdit::singleline(&mut app.cast_add_name).min_size(egui::vec2(160.0, 20.0)));
                ui.add(egui::Label::new(egui::RichText::new("Role").size(10.5).color(TEXT_DIM)));
                ui.add(egui::TextEdit::singleline(&mut app.cast_add_role).min_size(egui::vec2(120.0, 20.0)));
                let cur = app.cast_add_type.clone();
                let mut next_type: Option<String> = None;
                let _ = egui::ComboBox::from_label("Type")
                    .selected_text(cur.clone())
                    .width(110.0)
                    .show_ui(ui, |ui| {
                        for t in ["Actor", "Director", "Writer", "Producer", "Guest", "Crew"] {
                            if ui.selectable_label(cur == t.to_string(), t.to_string()).clicked() {
                                next_type = Some(t.to_string());
                                break;
                            }
                        }
                        None::<()>
                    });
                if let Some(v) = next_type {
                    app.cast_add_type = v;
                }
            });
            ui.horizontal(|ui| {
                if ui.add(egui::Button::new("＋ Add")).clicked() {
                    do_add = true;
                }
                if ui.add_enabled(
                    app.cast_selected < app.cast_entries.len(),
                    egui::Button::new("− Remove selected"),
                ).clicked()
                {
                    app.cast_entries.remove(app.cast_selected);
                    app.cast_selected = 0;
                }
            });

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new("Cancel")).clicked() {
                        app.cast_open = false;
                        app.status = "Edit cast: cancelled.".into();
                    }
                    if ui.add(egui::Button::new("Save").fill(ACCENT).min_size(egui::vec2(90.0, 24.0))).clicked() {
                        do_save = true;
                    }
                });
            });
        });

    if do_add {
        let name = app.cast_add_name.trim().to_string();
        if name.is_empty() {
            app.status = "Edit cast: name required to add a person.".into();
        } else {
            app.cast_entries.push(crate::model::CastEntry {
                name,
                role: app.cast_add_role.trim().to_string(),
                person_type: app.cast_add_type.clone(),
            });
            app.cast_add_name.clear();
            app.cast_add_role.clear();
            app.cast_selected = app.cast_entries.len().saturating_sub(1);
        }
    }
    if do_save {
        app.save_cast_dialog();
    }
}

// ── Edit files dialog (Java MediaFileEditorPanel) ───────────────────────

/// Edit the media-file metadata (codecs, resolution, subtitles) of the
/// selected entry. Select a row to edit its fields; "Save" persists all
/// changes to the MediaFile store + DB.
fn dlg_files(ui: &mut egui::Ui, app: &mut App) {
    if !app.files_open {
        return;
    }
    // Work on a local copy so the window closure can mutate the rows'
    // editable fields freely; sync back to `app` after the frame.
    let mut entries = app.files_entries.clone();
    let mut do_save = false;

    egui::Window::new(format!("Edit files — {}", app.files_title))
        .min_size(egui::vec2(620.0, 0.0))
        .resizable(true)
        .show(ctx_of(ui), |ui| {
            ui.add(
                egui::Label::new(
                    egui::RichText::new("Edit the codec, resolution and subtitle data recorded for each media file.")
                        .size(11.0),
                )
                .wrap_mode(egui::TextWrapMode::Extend),
            );
            ui.add_space(6.0);

            let selected = app.files_selected.min(entries.len().saturating_sub(1));

            if entries.is_empty() {
                ui.add(egui::Label::new(
                    egui::RichText::new("No media files on record for this entry.").size(11.0).color(TEXT_DIM),
                ));
            } else {
                // Header row
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.add(egui::Label::new(egui::RichText::new("File").size(10.0).strong()));
                    ui.add(egui::Label::new(egui::RichText::new("Type").size(10.0).strong()));
                    ui.add(egui::Label::new(egui::RichText::new("Video codec").size(10.0).strong()));
                    ui.add(egui::Label::new(egui::RichText::new("Audio codec").size(10.0).strong()));
                    ui.add(egui::Label::new(egui::RichText::new("Resolution").size(10.0).strong()));
                    ui.add(egui::Label::new(egui::RichText::new("Subtitles").size(10.0).strong()));
                });
                ui.add(egui::Separator::default().horizontal());

                egui::ScrollArea::vertical()
                    .id_salt("files_entries")
                    .auto_shrink([false, false])
                    .max_height(ui.available_height().max(300.0))
                    .show(ui, |ui| {
                        for (i, e) in entries.iter_mut().enumerate() {
                            let is_sel = i == selected;
                            let (filename, ftype) = (e.filename.clone(), e.file_type.clone());
                            if is_sel {
                                ui.painter().rect_filled(
                                    egui::Rect::from_min_max(
                                        ui.cursor().min,
                                        ui.cursor().min + egui::vec2(ui.available_width(), 24.0),
                                    ),
                                    2.0,
                                    ROW_SEL,
                                );
                            }
                            let row = ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                ui.add(egui::Label::new(egui::RichText::new(filename).size(11.0).strong()).truncate());
                                ui.add(egui::Label::new(egui::RichText::new(ftype).size(10.0).color(TEXT_DIM)));
                                ui.add(egui::TextEdit::singleline(&mut e.video_codec).hint_text("H.264").min_size(egui::vec2(80.0, 18.0)));
                                ui.add(egui::TextEdit::singleline(&mut e.audio_codec).hint_text("AAC").min_size(egui::vec2(80.0, 18.0)));
                                ui.add(egui::TextEdit::singleline(&mut e.resolution).hint_text("1920x1080").min_size(egui::vec2(90.0, 18.0)));
                                ui.add(egui::TextEdit::singleline(&mut e.subtitle_languages).hint_text("en, de").min_size(egui::vec2(90.0, 18.0)));
                            });
                            if row.response.clicked() {
                                app.files_selected = i;
                            }
                        }
                    });
            }

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new("Cancel")).clicked() {
                        app.files_open = false;
                        app.status = "Edit files: cancelled.".into();
                    }
                    if ui.add(egui::Button::new("Save").fill(ACCENT).min_size(egui::vec2(90.0, 24.0))).clicked() {
                        do_save = true;
                    }
                });
            });
        });

    // Sync the (possibly edited) working copy back to the app before
    // saving.
    app.files_entries = entries;
    if do_save {
        app.save_files_dialog();
    }
}

// ── Search & Identify dialog ────────────────────────────────────────────

/// A single result row in the middle list of the Search dialog.
/// Returns true if the whole row was clicked.
fn search_result_row(ui: &mut egui::Ui, selected: bool, h: &crate::model::SearchHit) -> bool {
    let row_top = ui.cursor().min;
    let content = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let t = if h.title.is_empty() { "…".to_string() } else { h.title.clone() };
            ui.add(egui::Label::new(egui::RichText::new(t).strong().size(11.5)).truncate());
            let y = if h.year > 0 { h.year.to_string() } else { "-".to_string() };
            ui.add(egui::Label::new(egui::RichText::new(y).color(TEXT_DIM).size(11.0)));
            let id = if h.provider_id.is_empty() { h.id.to_string() } else { h.provider_id.clone() };
            ui.add(egui::Label::new(egui::RichText::new(id).color(TEXT_DIM).size(11.0).monospace()));
            let vote = if h.vote > 0.0 { format!("{:.1}", h.vote) } else { "-".to_string() };
            ui.add(egui::Label::new(egui::RichText::new(vote).color(TEXT_DIM).size(11.0)));
        })
        .response;
    let row_rect = egui::Rect::from_min_max(
        row_top,
        row_top + egui::vec2(f32::max(ui.available_width(), content.rect.width()), 18.0),
    );
    // Selection background + accent bar (painter only).
    if selected {
        ui.painter().rect_filled(row_rect, 0.0, ROW_SEL);
        ui.painter().vline(
            row_rect.min.x,
            egui::Rangef::new(f32::from(row_rect.min.y), f32::from(row_rect.max.y)),
            egui::Stroke::new(2.0f32, ACCENT),
        );
    }
    // Make the whole row clickable (labels are hover-sense and can't steal it).
    ui.interact(row_rect, ui.scope_id().with("search_row").with(&h.title).with(h.id), egui::Sense::click())
        .clicked()
}

/// Search & Identify dialog (mirrors the reference screenshot).
fn dlg_search(ui: &mut egui::Ui, app: &mut App) {
    if !app.search_open {
        return;
    }
    let is_multi = app.search_queue.len() > 1;
    let pos = (app.search_index + 1).to_string();

    egui::Window::new(format!("Search & Identify  ({}/{}{})", pos, app.search_queue.len(), if is_multi { " — multiple entries" } else { "" }))
        .min_size(egui::vec2(720.0, 0.0))
        .resizable(true)
        .collapsible(false)
        .show(ctx_of(ui), |ui| {
            // Enter anywhere (query box, combobox, or the dialog window)
            // triggers a search with the chosen scraper + language.
            if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                app.run_search_now();
            }
            // ── top row: the path the entry is stored at ──────────────
            let path = app.search_current_row().map(|r| r.file_path.clone()).unwrap_or_default();
            ui.horizontal(|ui| {
                ui.add(egui::Label::new(egui::RichText::new("📁").size(14.0)));
                let p = if path.is_empty() { "(no path)".to_string() } else { path.clone() };
                ui.add(egui::Label::new(egui::RichText::new(p).size(12.0).monospace()).wrap_mode(egui::TextWrapMode::Truncate));
            });
            ui.add_space(6.0);

            // ── scraper + language + query + search ───────────────────
            ui.horizontal(|ui| {
                ui.add_sized(egui::vec2(60.0, 16.0), egui::Label::new(egui::RichText::new("Scraper:").color(TEXT_DIM)));
                let cur = app.search_scraper.clone();
                let mut next_scraper: Option<String> = None;
                let providers = [
                    ("themoviedb.org", "TMDB"),
                    ("universal", "Universal (all)"),
                    ("imdb", "IMDb"),
                    ("ofdb", "ofdb.de"),
                    ("omdb", "OMDb"),
                    ("moviemeter", "Moviemeter"),
                    ("mpdbtv", "MPDb.tv"),
                    ("trakt", "Trakt"),
                    ("tvmaze", "TVMaze"),
                    ("thetvdb", "TVDB"),
                    ("thesportsdb", "TheSportsDB"),
                    ("fernsehserien", "Fernsehserien"),
                    ("anidb", "AniDB"),
                ];
                let _ = egui::ComboBox::from_id_salt("search_scraper")
                    .selected_text(cur.clone())
                    .width(150.0)
                    .show_ui(ui, |ui| {
                        for (key, label) in providers {
                            if ui.selectable_label(cur == key, label.to_string()).clicked() {
                                next_scraper = Some(key.to_string());
                                break;
                            }
                        }
                        None::<()>
                    });
                if let Some(v) = next_scraper {
                    app.search_scraper = v;
                }
                ui.add_space(8.0);
                ui.add_sized(egui::vec2(60.0, 16.0), egui::Label::new(egui::RichText::new("Language:").color(TEXT_DIM)));
                let cur = app.search_language.clone();
                let mut next_lang: Option<String> = None;
                let _ = egui::ComboBox::from_id_salt("search_language")
                    .selected_text(cur.clone())
                    .width(110.0)
                    .show_ui(ui, |ui| {
                        for s in ["en", "de", "fr", "es"] {
                            if ui.selectable_label(cur == s, s.to_string()).clicked() {
                                next_lang = Some(s.to_string());
                                break;
                            }
                        }
                        None::<()>
                    });
                if let Some(v) = next_lang {
                    app.search_language = v;
                }
                // `desired_width` controls a TextEdit's allocated width (a plain
                // `min_size` is ignored for layout and let the field grow past
                // the row, clipping the Search button). Chosen so the whole row
                // fits the ~688px dialog.
                ui.add(egui::TextEdit::singleline(&mut app.search_query).desired_width(185.0).min_size(egui::vec2(0.0, 22.0)));
                if ui.add(egui::Button::new("Search")).clicked() {
                    app.run_search_now();
                }
            });
            ui.add_space(8.0);

            // ── results list (left) + preview (right) ─────────────────
            // The left column gets a fixed width *inside a scope* so the
            // `set_width` does not leak up to the window (calling it directly
            // on the dialog's `ui` collapsed the whole dialog to 330px wide
            // and clipped the Search button + footer). The preview takes the
            // remaining width.
            let left_w = 330.0;
            ui.horizontal(|ui| {
                ui.scope(|ui| {
                    ui.set_width(left_w);
                    ui.set_height(300.0);
                    egui::Frame::NONE.fill(PANEL).corner_radius(CornerRadius::same(3.0 as u8)).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.add_space(8.0);
                            ui.add(egui::Label::new(egui::RichText::new("Search result").strong().size(11.0)));
                            ui.add(egui::Label::new(egui::RichText::new("Year").strong().size(11.0)));
                            ui.add(egui::Label::new(egui::RichText::new("ID").strong().size(11.0)));
                            ui.add(egui::Label::new(egui::RichText::new("★").strong().size(11.0)));
                        });
                        ui.add(egui::Separator::default().horizontal().spacing(4.0));
                        if let Some(err) = app.search_error.as_deref() {
                            ui.add(egui::Label::new(egui::RichText::new(err).color(FLAG_ERROR).size(11.0)).wrap_mode(egui::TextWrapMode::Extend));
                        }
                        for w in app.search_warnings.iter() {
                            ui.add(egui::Label::new(egui::RichText::new(w.clone()).color(TEXT_DIM).italics().size(11.0)).wrap_mode(egui::TextWrapMode::Extend));
                        }
                        // A hard error means the search genuinely couldn't run
                        // (e.g. offline). Warnings alone mean a provider was
                        // skipped (no key) but the search did complete — show
                        // the real "no results" message instead.
                        if app.search_hits.is_empty() && app.search_error.is_none() {
                            let note = if app.search_warnings.is_empty() {
                                "No results — run a search."
                            } else {
                                "No results for this query."
                            };
                            ui.add(egui::Label::new(egui::RichText::new(note).color(TEXT_DIM).size(11.0)).wrap_mode(egui::TextWrapMode::Extend));
                        }
                        egui::ScrollArea::vertical().id_salt("search_results").auto_shrink([false, false]).show(ui, |ui| {
                            for (i, h) in app.search_hits.iter().enumerate() {
                                let sel = app.search_selected == Some(i);
                                if search_result_row(ui, sel, h) {
                                    app.search_selected = Some(i);
                                }
                            }
                        });
                    });
                });
                ui.add_space(16.0);

                // right column — preview (poster + title + overview)
                egui::Frame::NONE.fill(PANEL).corner_radius(CornerRadius::same(3.0 as u8)).show(ui, |ui| {
                    ui.set_height(300.0);
                    let hit = app.search_selected.and_then(|i| app.search_hits.get(i)).cloned();
                    match hit {
                        Some(h) => {
                            ui.horizontal(|ui| {
                                let poster_w = 120.0;
                                let poster_h = 180.0;
                                if h.poster_url.is_empty() {
                                    let (rect, _) = ui.allocate_exact_size(egui::vec2(poster_w, poster_h), egui::Sense::hover());
                                    ui.painter().rect_filled(rect, 4.0, THUMB);
                                    ui.painter().rect_stroke(rect, 4.0, egui::Stroke::new(1.0f32, EDGE), egui::StrokeKind::Middle);
                                } else {
                                    ui.add(
                                        egui::Image::from_uri(h.poster_url.clone())
                                            .max_size(egui::vec2(poster_w, poster_h))
                                            .maintain_aspect_ratio(true)
                                            .corner_radius(CornerRadius::same(4.0 as u8)),
                                    );
                                }
                                ui.add_space(10.0);
                                ui.add(egui::Label::new(egui::RichText::new(h.title.clone()).strong().size(15.0)));
                                if h.year > 0 {
                                    ui.add(egui::Label::new(egui::RichText::new(h.year.to_string()).color(TEXT_DIM)));
                                }
                                if h.vote > 0.0 {
                                    ui.add(egui::Label::new(egui::RichText::new(format!("★ {:.1}", h.vote)).color(ACCENT)));
                                }
                                if !h.overview.is_empty() {
                                    ui.add_space(6.0);
                                    ui.add(egui::Label::new(egui::RichText::new(h.overview.clone()).size(11.5)).wrap_mode(egui::TextWrapMode::Extend));
                                }
                            });
                        }
                        None => {
                            ui.add(egui::Label::new(egui::RichText::new("Select a result to preview it.").color(TEXT_DIM)));
                            let (rect, _) = ui.allocate_exact_size(egui::vec2(120.0, 180.0), egui::Sense::hover());
                            ui.painter().rect_filled(rect, 4.0, THUMB);
                        }
                    }
                });
            });
            ui.add_space(8.0);

            // ── footer ────────────────────────────────────────────────
            // Single entry:  [Cancel] [OK]
            //   OK confirms the selected match and closes the dialog.
            // Several entries: [◀ Back] … [Cancel] [Next ▶] (or [OK] on the
            //   last entry). Next confirms the current match and advances;
            //   Back reverts to the previous entry, restoring the match that
            //   was already confirmed for it.
            let is_last = app.search_index + 1 >= app.search_queue.len();
            let can_confirm = app.search_selected.is_some() && !app.search_hits.is_empty();
            ui.horizontal(|ui| {
                if is_multi && app.search_index > 0 {
                    if ui.add_enabled(app.search_index > 0, egui::Button::new("◀ Back")).clicked() {
                        app.search_back();
                        app.status = "Back to previous entry.".into();
                    }
                    ui.add_space(4.0);
                    ui.add(egui::Label::new(
                        egui::RichText::new(format!("Entry {} of {}", app.search_index + 1, app.search_queue.len()))
                            .color(TEXT_DIM)
                            .size(11.0),
                    ));
                    ui.add_space(12.0);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new("Cancel")).clicked() {
                        app.search_open = false;
                        app.status = "Search & Identify: cancelled.".into();
                        return;
                    }
                    // The right-hand action button: "OK" for a single entry (or
                    // the last of several), "Next ▶" to confirm + advance.
                    let next_label = if is_multi && !is_last { "Next ▶" } else { "OK" };
                    if ui.add_enabled(can_confirm, egui::Button::new(next_label)).clicked() {
                        let msg = app.confirm_search_current();
                        if is_multi && !is_last {
                            app.search_next();
                            app.status = format!("{msg} — on to the next entry.");
                        } else {
                            app.search_open = false;
                            app.status = if is_multi {
                                format!("{msg} — finished all {} entries.", app.search_queue.len())
                            } else {
                                msg
                            };
                        }
                    }
                });
            });
        });
}

// ── top toolbar: logo + icon buttons with drop-downs (Job 19) ──────────
// Job 19: the toolbar is TALLER, the symbols are LARGER (36px), and the
// action's short label sits BELOW the symbol in a small font. The less
// important entries of a menu are moved to the second row (the filter
// row) as small buttons, so one click reaches them.

/// One primary toolbar slot: a 36px icon with the short action label
/// underneath (small font). Clicking opens the action's menu as a popup
/// window (unique per slot, so menus can't id-clash) and closes any other
/// toolbar menu.
fn toolbar_slot(
    ui: &mut egui::Ui,
    app: &mut App,
    icon: &str,
    label: &str,
    submenu: &[&str],
    handler: fn(&mut App, &str),
) {
    let slot_w = 64.0_f32;
    let slot_h = 50.0_f32; // 36px icon + label + a little breathing room
    let icon_size = 34.0_f32;

    // One single clickable rect for the whole slot (Job 19: icon on top,
    // small label below). Everything inside is painted by hand, so the
    // whole slot is one click target and no child widget can steal the click.
    let open_resp = ui
        .allocate_exact_size(egui::vec2(slot_w, slot_h), egui::Sense::click())
        .1
        .on_hover_cursor(egui::CursorIcon::PointingHand);

    let open = app.toolbar_open_menu.as_deref() == Some(label);
    let rect = open_resp.rect;

    // Hover highlight.
    if open_resp.hovered() && !open {
        ui.painter()
            .rect_filled(rect.shrink(2.0), 5.0, ACCENT.gamma_multiply_u8(30));
    }
    // Open-menu highlight (visual cue that this slot owns the open menu).
    if open {
        ui.painter()
            .rect_stroke(rect.shrink(1.0), 5.0, egui::Stroke::new(1.5, ACCENT), egui::StrokeKind::Middle);
    }

    // Icon: centred horizontally, in the top part of the slot.
    if let Some(tex) = app.icons.tex_id(icon) {
        let icon_c = egui::pos2(rect.center().x, rect.min.y + (slot_h - 14.0) / 2.0);
        let r = egui::Rect::from_center_size(icon_c, egui::vec2(icon_size, icon_size));
        ui.painter().image(
            tex,
            r,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            TEXT,
        );
    }

    // Label below the icon (small font, centred, truncated to the slot width).
    ui.painter().text(
        egui::pos2(rect.center().x, rect.max.y - 4.0),
        egui::Align2::CENTER_BOTTOM,
        label,
        egui::FontId::proportional(10.5),
        TEXT,
    );

    if open_resp.clicked() {
        app.toolbar_open_menu = if open { None } else { Some(label.to_owned()) };
    }
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.toolbar_open_menu = None;
    }

    if app.toolbar_open_menu.as_deref() != Some(label) {
        return;
    }

    let anchor = open_resp.rect.max;
    let menu_w = submenu.iter().map(|s| s.chars().count() as f32 * 6.6).fold(90.0_f32, f32::max) + 34.0;
    let menu_w = menu_w.max(120.0_f32);
    let menu_h = submenu.len() as f32 * 24.0 + 8.0;

    // Position the menu directly under the slot, clamped to the window.
    let screen = egui::Rect::from_min_max(
        egui::pos2(0.0, 0.0),
        egui::pos2(
            ui.ctx().input(|i| i.viewport().monitor_size).map_or(1920.0, |v| v.x),
            ui.ctx().input(|i| i.viewport().monitor_size).map_or(1080.0, |v| v.y),
        ),
    );
    let x = (anchor.x - 6.0).max(screen.min.x).min(screen.max.x - menu_w);
    let y = if anchor.y + 6.0 + menu_h > screen.max.y {
        (anchor.y - menu_h - 6.0).max(screen.min.y)
    } else {
        anchor.y + 6.0
    };
    let menu_min = egui::pos2(x, y);

    let menu_id = format!("toolbar_menu::{label}");
    egui::Area::new(egui::Id::unique(&menu_id))
        .order(egui::Order::Foreground)
        .fixed_pos(menu_min)
        .show(ui.ctx(), |ui| {
            egui::Frame::central_panel(ui.style())
                .inner_margin(egui::Margin::same(4))
                .show(ui, |ui| {
                    ui.set_min_width(menu_w);
                    for s in submenu {
                        if ui.add(egui::Button::new(s.to_string()).fill(Color32::TRANSPARENT)).clicked() {
                            app.toolbar_open_menu = None;
                            handler(app, s);
                        }
                    }
                });
        });
}

/// A small button for the less-important toolbar entries that Job 19 moves
/// to the second (filter) row.
fn toolbar_mini(ui: &mut egui::Ui, app: &mut App, label: &str, action: fn(&mut App)) {
    let b = egui::Button::new(egui::RichText::new(label).size(11.5).color(TEXT_DIM)).fill(Color32::TRANSPARENT);
    if ui.add(b).clicked() {
        action(app);
    }
}

fn toolbar(ui: &mut egui::Ui, app: &mut App) {
    ui.horizontal(|ui| {
        // App logo placeholder (blue disc + tiny inner dot).
        let (_, logo) = ui.allocate_space(egui::Vec2::new(22.0, 22.0));
        ui.painter().circle_filled(logo.center(), 10.0, ACCENT);
        ui.painter().circle_filled(logo.center(), 4.0, Color32::WHITE);

        ui.add(egui::Label::new(egui::RichText::new(" tinyMediaManager ").strong().size(14.0).color(TEXT)));
        ui.add_space(8.0);

        // Icon buttons with dropdown submenus (per the last screenshot).
        toolbar_slot(ui, app, "refresh", "Update",
            &["Refresh movies", "Refresh TV shows", "Refresh selected", "Refresh sets"],
            |app, what| crate::backend::refresh(app, what));
        ui.add(egui::Separator::default().vertical());
        toolbar_slot(ui, app, "search", "Search",
            &["Search & identify selected", "Search & identify current",
              "New movies", "New seasons", "New episodes"],
            |app, what| match what {
                "Search & identify selected" | "Search & identify current" => app.open_search(),
                w => crate::backend::scrape_search(app, w),
            });
        ui.add(egui::Separator::default().vertical());
        toolbar_slot(ui, app, "edit", "Edit",
            &["Edit details", "Bulk edit selected", "Edit cast", "Edit files",
              "Selected: edit details", "Selected: remove"],
            |app, what| {
                let n = app.multi.len();
                app.status = match what {
                    "Edit details" | "Selected: edit details" => {
                        app.open_edit();
                        return;
                    }
                    "Edit cast" => {
                        app.open_cast();
                        return;
                    }
                    "Edit files" => {
                        app.open_files();
                        return;
                    }
                    "Bulk edit selected" => {
                        app.bulk_open = true;
                        return;
                    }
                    w if w.starts_with("Selected:") => {
                        let action = w.strip_prefix("Selected: ").unwrap_or("");
                        format!("Edit → {action} for {n} selected item(s)")
                    }
                    w => format!("Edit – {w} (visual only)"),
                };
            });
        ui.add(egui::Separator::default().vertical());
        toolbar_slot(ui, app, "rename", "Rename",
            &["Preview rename", "Rename video", "Rename subs", "Merge duplicates"],
            |app, what| match what {
                w if w.ends_with("preview rename") => app.open_rename_preview(),
                other => crate::backend::rename_cleanup(app, other),
            });
        ui.add(egui::Separator::default().vertical());
        toolbar_slot(ui, app, "new_set", "Sets",
            &["New blank set", "Link available movies (TMDB)"],
            |app, what| {
                app.category = Category::MovieSets;
                match what {
                    "New blank set" => {
                        // Job 17: actually create + persist an empty set (name it
                        // "New set"; rename it via Edit → Edit details).
                        app.status = crate::backend::create_blank_set(app, "New set");
                    }
                    "Link available movies (TMDB)" => {
                        let lang = app.opt_language.trim().to_lowercase();
                        let lang = if lang.is_empty() { None } else { Some(lang) };
                        let key = app.opt_tmdb_key.clone();
                        app.status = crate::backend::assign_movies_to_sets(app, &key, lang);
                    }
                    w => app.status = format!("Movie set – {w} (visual only)"),
                }
            });
        ui.add(egui::Separator::default().vertical());
        toolbar_slot(ui, app, "help", "Options",
            &["Help", "Options"],
            |app, what| {
                if what == "Options" {
                    app.opts_open = true;
                } else {
                    app.status = format!("Help – {what} (visual only)");
                }
            });

        // Right-aligned quick actions
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if let Some(img) = app.icons.image("add", 16.0) {
                if ui.add(egui::Button::image_and_text(img, "Add").fill(Color32::TRANSPARENT)).clicked() {
                    app.add_open = true;
                }
            } else if ui.add(egui::Button::new("＋ Add").fill(Color32::TRANSPARENT)).clicked() {
                app.add_open = true;
            }
            ui.add_space(2.0);
            if let Some(img) = app.icons.image("remove", 16.0) {
                if ui.add(egui::Button::image_and_text(img, "Remove").fill(Color32::TRANSPARENT)).clicked() {
                    app.del_open = true;
                }
            } else if ui.add(egui::Button::new("− Remove").fill(Color32::TRANSPARENT)).clicked() {
                app.del_open = true;
            }
        });
    });
}

// ── root ui ────────────────────────────────────────────────────────────

pub fn ui(ui: &mut egui::Ui, app: &mut App) {
    // ── top bar: logo + toolbar (icon buttons) ───────────────────────
    // Job 19: the toolbar is a tall panel (58px) with 36px icons and the
    // label under each icon in a small font.
    egui::Panel::top("topbar")
        .resizable(false)
        .exact_size(58.0)
        .frame(egui::Frame::NONE.fill(PANEL).inner_margin(egui::Margin::symmetric(8, 4)))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.set_height(ui.available_height());
                toolbar(ui, app);
            });
        });

    // ── search + filter row (right-aligned in the top bar) ──────────
    egui::Panel::top("search_bar")
        .resizable(false)
        .frame(egui::Frame::NONE.fill(PANEL).inner_margin(egui::Margin::symmetric(8, 2)))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                // Job 19: less important toolbar entries live on this second row.
                ui.add(egui::Label::new(egui::RichText::new("Actions:").color(TEXT_DIM).size(11.5)));
                toolbar_mini(ui, app, "NFO", |app| {
                    app.status = crate::backend::write_nfos(app);
                });
                ui.add(egui::Separator::default().vertical());
                toolbar_mini(ui, app, "Play", |app| {
                    app.status = crate::backend::play_selected(app);
                });
                toolbar_mini(ui, app, "Folder", |app| {
                    app.status = crate::backend::open_folder(app);
                });
                ui.add(egui::Separator::default().vertical());
                toolbar_mini(ui, app, "Scrape details", |app| {
                    crate::backend::scrape_search(app, "Selected: scrape details");
                });
                toolbar_mini(ui, app, "Download missing", |app| {
                    crate::backend::scrape_search(app, "Selected: download missing");
                });
                toolbar_mini(ui, app, "Trailer", |app| {
                    app.status = crate::backend::download_trailer(app);
                });
                ui.add(egui::Separator::default().vertical());
                toolbar_mini(ui, app, "TV: scrape missing eps", |app| {
                    app.status = crate::backend::scrape_missing_episodes(app);
                });
                toolbar_mini(ui, app, "TV: remove missing eps", |app| {
                    app.status = crate::backend::remove_missing_episodes(app);
                });
                ui.add(egui::Separator::default().vertical());
                toolbar_mini(ui, app, "MediaInfo", |app| {
                    app.status = crate::backend::update_media_info(app);
                });
                toolbar_mini(ui, app, "Lock", |app| {
                    app.status = crate::backend::lock_reset(app, "Lock selected");
                });
                toolbar_mini(ui, app, "Unlock", |app| {
                    app.status = crate::backend::lock_reset(app, "Unlock selected");
                });
                toolbar_mini(ui, app, "Reset new", |app| {
                    app.status = crate::backend::lock_reset(app, "Reset new flag");
                });
                toolbar_mini(ui, app, "Watched (sel)", |app| {
                    app.status = crate::backend::toggle_watched(app);
                });
                toolbar_mini(ui, app, "Subtitles", |app| {
                    app.open_subtitle_search();
                });
                ui.add(egui::Separator::default().vertical());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(egui::RichText::new("Filter:").color(TEXT_DIM).size(11.5)));
                    let filters = ["All", "Cert. PG", "Cert. PG-13", "Cert. TV-14", "No trailer", "Missing artwork"];
                    let cur_idx = filters.iter().position(|f| *f == app.filter).unwrap_or(0);
                    let mut idx = cur_idx;
                    egui::ComboBox::from_id_salt("filter_combo")
                        .selected_text(filters[cur_idx].to_string())
                        .width(130.0)
                        .show_index(ui, &mut idx, filters.len(), |i| filters[i].to_string());
                    if idx != cur_idx {
                        app.filter = filters[idx].to_string();
                    }
                    ui.add_space(6.0);
                    ui.add(egui::Label::new(egui::RichText::new("Search:").color(TEXT_DIM).size(11.5)));
                    ui.add(egui::TextEdit::singleline(&mut app.search).hint_text("Search…").min_size(egui::vec2(180.0, 22.0)));
                });
            });
        });

    // ── bottom status bar (kept from before) ─────────────────────────
    egui::Panel::bottom("status")
        .resizable(false)
        .exact_size(26.0)
        .frame(egui::Frame::NONE.fill(EDGE))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let visible = app.visible_rows();
                ui.add(egui::Label::new(
                    egui::RichText::new(format!(
                        "{}: {} of {}",
                        app.category.label(),
                        visible.len(),
                        app.rows.iter().filter(|r| r.category == app.category).count()
                    ))
                    .color(TEXT_DIM)
                    .size(11.0),
                ));
                if app.selected != 0 {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(format!("1 selected ({})", crate::model::size_label(app.sel_size())))
                                .color(ACCENT)
                                .size(11.0),
                        ),
                    );
                    ui.add_space(8.0);
                }
                ui.add(egui::Label::new(egui::RichText::new(app.status.clone()).size(11.0).color(TEXT_DIM)).wrap_mode(egui::TextWrapMode::Truncate));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(egui::RichText::new("191/512 M").color(TEXT_DIM).size(11.0).monospace()));
                });
            });
        });

    // ── CENTER: three columns — [ category | list | detail ] ───────────
    // Job 25: the left (category) and right (detail) columns are resizable
    // SidePanels — drag the separator between them and the middle to resize,
    // and egui remembers the sizes and reflows them when the window resizes.
    // The media list in the middle fills whatever width is left, so all three
    // columns react to the window size. This is the same "reactive shell"
    // pattern craft-libs uses for its multi-pane layout.
    egui::Panel::left("category_strip")
        .resizable(true)
        .default_size(80.0)
        .min_size(56.0)
        .max_size(200.0)
        .frame(egui::Frame::NONE)
        .show(ui, |ui| category_strip(ui, app));

    egui::Panel::right("detail_pane")
        .resizable(true)
        .default_size(420.0)
        .min_size(280.0)
        .max_size(900.0)
        .frame(egui::Frame::NONE)
        .show(ui, |ui| right_pane(ui, app));

    // Middle: the media list. Fills the remaining width between the two.
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE.fill(BG))
        .show(ui, |ui| {
            list_pane(ui, app);
        });

    // ── floating dialogs (Job 24: independent draggable/resizable windows) ──
    // These are `egui::Window` layers at the top of the view, so they float
    // independently of the main window's panes, can be dragged anywhere in
    // the viewport, resized, and their position/size is remembered by egui.
    dlg_options(ui, app);
    dlg_search(ui, app);
    dlg_add(ui, app);
    dlg_export(ui, app);
    dlg_del(ui, app);
    dlg_edit(ui, app);
    dlg_bulk(ui, app);
    dlg_rename_preview(ui, app);
    dlg_cast(ui, app);
    dlg_files(ui, app);
    dlg_subtitles(ui, app);
    context_menu(ui, app);
}

/// The vertical category selector (Movies / TV shows / Movie sets), icons
/// stacked top-to-bottom. Clicking one switches the active category.
fn category_strip(ui: &mut egui::Ui, app: &mut App) {
    ui.vertical_centered_justified(|ui| {
        ui.add_space(12.0);
        for c in [Category::Movies, Category::TvShows, Category::MovieSets] {
            let active = app.category == c;
            let resp = ui.allocate_response(
                egui::vec2(ui.available_width().max(40.0), 54.0),
                egui::Sense::click(),
            );
            if active {
                ui.painter().rect(
                    resp.rect.shrink(4.0),
                    CornerRadius::same(5),
                    ROW_SEL,
                    egui::Stroke::new(1.5f32, ACCENT),
                    egui::StrokeKind::Middle,
                );
            }
            let c_center = resp.rect.center();
            if let Some(tex) = app.icons.tex_id(icon_for_category(c)) {
                let icon_rect = egui::Rect::from_center_size(egui::pos2(c_center.x, c_center.y - 8.0), egui::vec2(26.0, 26.0));
                ui.painter().image(
                    tex,
                    icon_rect,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    if active { Color32::WHITE } else { TEXT_DIM },
                );
            }
            ui.painter().text(
                egui::pos2(c_center.x, c_center.y + 18.0),
                egui::Align2::CENTER_CENTER,
                c.label(),
                egui::FontId::proportional(10.5),
                if active { ACCENT } else { TEXT_DIM },
            );
            if resp.clicked() {
                app.category = c;
                app.selected = 0;
                app.sel_episode = None;
                app.sel_member = None;
                app.multi.clear();
                app.panel = c.panels()[0];
            }
            ui.add_space(10.0);
        }
    });
}

/// The middle column: header (category name + counts), the select-all
/// controls, and the media list/tree for the active category.
fn list_pane(ui: &mut egui::Ui, app: &mut App) {
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        ui.add(egui::Label::new(
            egui::RichText::new(match app.category {
                Category::Movies => "MOVIES",
                Category::TvShows => "TV SHOWS",
                Category::MovieSets => "MOVIE SETS",
            })
            .strong()
            .size(12.0)
            .color(ACCENT)
            .monospace(),
        ));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let sel = app.visible_rows().iter().filter(|r| app.multi.contains(&r.id)).count();
            ui.add(egui::Label::new(
                egui::RichText::new(format!("{} / {}", sel, app.visible_rows().len()))
                    .color(if sel > 0 { TEXT } else { TEXT_DIM })
                    .size(10.5)
                    .monospace(),
            ));
        });
    });
    let n = app.visible_rows().len();
    // Job 10: sortable column headers (Name / Year / Metadata). Clicking a
    // column sorts the list by it; clicking the active column toggles the
    // direction. An arrow marks the current sort column + direction.
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        for col in SortField::all() {
            let col = *col;
            let active = app.list_sort == col;
            let arrow = if active { (app.list_sort_asc, " ↑") } else { (true, "") };
            let label = if active {
                format!("{}{}", col.label(), if arrow.0 { arrow.1 } else { " ↓" })
            } else {
                col.label().to_string()
            };
            let mut txt = egui::RichText::new(label)
                .size(11.0)
                .color(if active { ACCENT } else { TEXT_DIM });
            if active {
                txt = txt.strong();
            }
            if ui
                .add(egui::Button::new(txt).fill(if active { PANEL_HI } else { Color32::TRANSPARENT }))
                .clicked()
            {
                if app.list_sort == col {
                    app.list_sort_asc = !app.list_sort_asc;
                } else {
                    app.list_sort = col;
                    app.list_sort_asc = true;
                }
            }
            ui.add_space(4.0);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(format!(
                        "sorted by {} ({})",
                        app.list_sort.label(),
                        if app.list_sort_asc { "asc" } else { "desc" }
                    ))
                    .color(TEXT_DIM)
                    .size(10.0)
                    .monospace(),
                )
                .wrap_mode(egui::TextWrapMode::Truncate),
            );
        });
    });
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        let all = app.visible_rows().iter().all(|r| app.multi.contains(&r.id));
        if ui
            .add(egui::Button::new(if all { "Deselect all" } else { "Select all" }).fill(Color32::TRANSPARENT).small())
            .clicked()
        {
            if all {
                app.multi.clear();
            } else {
                for r in app.visible_rows() {
                    app.multi.insert(r.id);
                }
            }
        }
        if ui.add(egui::Button::new(format!("({})", n)).fill(Color32::TRANSPARENT).small()).clicked() {
            app.multi.clear();
        }
        if !app.multi.is_empty() {
            ui.add(egui::Label::new(
                egui::RichText::new(format!("{} selected — use the toolbar menus", app.multi.len()))
                    .color(TEXT_DIM)
                    .size(10.0)
                    .monospace(),
            ));
        }
    });

    ui.add(egui::Separator::default().horizontal().spacing(4.0));
    match app.category {
        Category::Movies => tree_movies(ui, app),
        Category::TvShows => tree_tv(ui, app),
        Category::MovieSets => tree_sets(ui, app),
    }

    // Job 26: right-click anywhere in the list opens the context menu for
    // the current selection (a plain click on a row already (re)selects it,
    // so right-clicking a row works on that row; right-clicking the header
    // or empty space works on whatever is currently selected).
    if ui.input(|i| i.pointer.secondary_clicked()) {
        app.ctx_menu_at = ui.input(|i| i.pointer.interact_pos());
        app.toolbar_open_menu = None;
    }
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.ctx_menu_at = None;
    }
}

/// Job 26: the right-click context menu on the media list. Shows the most
/// common operations for the currently selected entries and opens them the
/// same way the toolbar does. Rendered as a floating `Area` at the pointer.
fn context_menu(ui: &mut egui::Ui, app: &mut App) {
    if app.ctx_menu_at.is_none() {
        return;
    }
    // Dismiss if the pointer was released somewhere (click outside closes).
    if ui.ctx().input(|i| i.pointer.primary_clicked()) {
        app.ctx_menu_at = None;
        return;
    }

    let at = app.ctx_menu_at.unwrap();
    let n = app.multi.len();

    // The items (label + action). Kept data-driven so it's easy to extend.
    struct Item(&'static str, fn(&mut App));
    let items: Vec<Item> = vec![
        Item("Search & identify", |app| app.open_search()),
        Item("Edit details", |app| app.open_edit()),
        Item("Edit cast", |app| app.open_cast()),
        Item("Edit files", |app| app.open_files()),
        Item("Bulk edit…", |app| app.bulk_open = true),
        Item("Preview rename", |app| app.open_rename_preview()),
        Item("Write NFO", |app| app.status = crate::backend::write_nfos(app)),
        Item("Play", |app| app.status = crate::backend::play_selected(app)),
        Item("Open folder", |app| app.status = crate::backend::open_folder(app)),
        Item("Refresh selected", |app| crate::backend::refresh(app, "Refresh selected")),
        Item("Scrape details", |app| crate::backend::scrape_search(app, "Selected: scrape details")),
        Item("Download missing", |app| crate::backend::scrape_search(app, "Selected: download missing")),
        Item("Download trailer", |app| app.status = crate::backend::download_trailer(app)),
        Item("Download theme", |app| app.status = crate::backend::download_themes(app)),
        Item("Detect 3D (SBS)", |app| app.status = crate::backend::detect_3d(app)),
        Item("Lock", |app| app.status = crate::backend::lock_reset(app, "Lock selected")),
        Item("Unlock", |app| app.status = crate::backend::lock_reset(app, "Unlock selected")),
        Item("Toggle watched", |app| app.status = crate::backend::toggle_watched(app)),
        Item("Export list…", |app| app.export_open = true),
        Item("Remove…", |app| app.del_open = true),
    ];

    // Measure for sizing + clamping to the window.
    let item_w = items.iter().map(|it| it.0.chars().count() as f32 * 6.6).fold(110.0_f32, f32::max);
    let item_h = 22.0;
    let menu_w = (item_w + 16.0).max(150.0);
    let menu_h = items.len() as f32 * item_h + 8.0;

    let win = egui::Rect::from_min_max(
        egui::pos2(0.0, 0.0),
        egui::pos2(
            ui.ctx().input(|i| i.viewport().monitor_size).map_or(1920.0, |v| v.x),
            ui.ctx().input(|i| i.viewport().monitor_size).map_or(1080.0, |v| v.y),
        ),
    );
    let x = at.x.min(win.max.x - menu_w).max(win.min.x);
    let y = if at.y + menu_h > win.max.y {
        (at.y - menu_h).max(win.min.y)
    } else {
        at.y
    };

    egui::Area::new(egui::Id::unique("list_context_menu"))
        .order(egui::Order::Foreground)
        .fixed_pos(egui::pos2(x, y))
        .show(ui.ctx(), |ui| {
            egui::Frame::central_panel(ui.style())
                .inner_margin(egui::Margin::same(4))
                .show(ui, |ui| {
                    ui.set_min_width(menu_w);
                    if n == 0 {
                        ui.add(egui::Label::new(egui::RichText::new("nothing selected").weak().size(11.0)));
                        ui.add(egui::Separator::default().horizontal());
                    } else {
                        ui.add(egui::Label::new(egui::RichText::new(format!("{n} item(s)")).weak().size(11.0)));
                        ui.add(egui::Separator::default().horizontal());
                    }
                    for item in items {
                        let (label, action) = (item.0, item.1);
                        if ui.add(egui::Button::new(label.to_string()).fill(Color32::TRANSPARENT)).clicked() {
                            app.ctx_menu_at = None;
                            action(app);
                        }
                    }
                });
        });
}

#[cfg(test)]
mod sort_tests {
    use super::*;

    fn row(title: &str, year: Option<i32>, bits: u8) -> Row {
        let mut r = Row::default_for(Category::Movies, title, title.len() as u64);
        r.sort_title = title.to_lowercase();
        r.year = year;
        // populate `bits` of the 7 metadata dimensions so metadata_bits == bits
        let names = ["A", "B", "C", "D", "E", "F", "G"];
        for i in 0..bits {
            match i {
                0 => r.plot = format!("plot{i}"),
                1 => r.year = Some(2000 + i as i32),
                2 => r.external_id = format!("id{i}"),
                3 => r.artwork.push(crate::model::Artwork {
                    label: "POSTER".into(),
                    dimensions: "-".into(),
                    language: String::new(),
                    path: format!("/x{i}.jpg"),
                }),
                4 => r.crew.push(crate::model::CrewMember {
                    name: format!("crew{i}"),
                    role: "Actor".into(),
                }),
                5 => r.ratings.push(crate::model::Rating {
                    source: "tmdb".into(),
                    value: 8.0,
                    votes: None,
                    user: false,
                }),
                6 => r.genres.push(format!("genre{i}")),
                _ => unreachable!(),
            }
        }
        let _ = names;
        r
    }

    #[test]
    fn sort_by_name_ascending_default() {
        let mut rows = vec![
            row("Charlie", None, 0),
            row("alpha", None, 0),
            row("Bravo", None, 0),
        ];
        sort_rows(&mut rows, SortField::Name, true);
        let titles: Vec<_> = rows.iter().map(|r| r.title.clone()).collect();
        assert_eq!(titles, vec!["alpha", "Bravo", "Charlie"]);
    }

    #[test]
    fn sort_by_name_descending() {
        let mut rows = vec![
            row("alpha", None, 0),
            row("Bravo", None, 0),
            row("Charlie", None, 0),
        ];
        sort_rows(&mut rows, SortField::Name, false);
        let titles: Vec<_> = rows.iter().map(|r| r.title.clone()).collect();
        assert_eq!(titles, vec!["Charlie", "Bravo", "alpha"]);
    }

    #[test]
    fn sort_by_year() {
        let mut rows = vec![
            row("Old", Some(1990), 0),
            row("New", Some(2020), 0),
            row("Mid", Some(2005), 0),
        ];
        sort_rows(&mut rows, SortField::Year, true);
        let years: Vec<_> = rows.iter().map(|r| r.year).collect();
        assert_eq!(years, vec![Some(1990), Some(2005), Some(2020)]);
        sort_rows(&mut rows, SortField::Year, false);
        let years: Vec<_> = rows.iter().map(|r| r.year).collect();
        assert_eq!(years, vec![Some(2020), Some(2005), Some(1990)]);
    }

    #[test]
    fn sort_by_metadata_bits() {
        let mut rows = vec![row("Poor", Some(2000), 1), row("Rich", Some(2000), 6), row("Mid", Some(2000), 3)];
        sort_rows(&mut rows, SortField::Metadata, true);
        // ascending: fewest bits first
        assert!(metadata_bits(&rows[0]) < metadata_bits(&rows[1]));
        assert!(metadata_bits(&rows[1]) < metadata_bits(&rows[2]));
        sort_rows(&mut rows, SortField::Metadata, false);
        assert!(metadata_bits(&rows[0]) > metadata_bits(&rows[1]));
    }

    #[test]
    fn metadata_bits_counts_dimensions() {
        let mut r = Row::default_for(Category::Movies, "x", 1);
        assert_eq!(metadata_bits(&r), 0);
        r.plot = "p".into();
        assert_eq!(metadata_bits(&r), 1);
        r.year = Some(1999);
        assert_eq!(metadata_bits(&r), 2);
    }
    // ── Job 27: picking the IMDb id out of the display string ──

    #[test]
    fn imdb_id_is_extracted_from_the_external_id_string() {
        // Movie rows: "TMDB 27205 · IMDB tt1375666"
        assert_eq!(imdb_id_from_external("TMDB 27205 · IMDB tt1375666"), "tt1375666");
        // TV rows: "TVDB 81189 · TMDB 1396 · IMDB tt0903747"
        assert_eq!(imdb_id_from_external("TVDB 81189 · TMDB 1396 · IMDB tt0903747"), "tt0903747");
        // No IMDb id at all — providers fall back to a title search.
        assert_eq!(imdb_id_from_external("TMDB 27205 · IMDB -"), "");
        assert_eq!(imdb_id_from_external(""), "");
    }
}
