//! Look-and-feel clone of tinyMediaManager (visual only, no real backend).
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

use egui::{Color32, Rounding};

use crate::model::{Category, PanelTab, Row};

/// All user-configurable settings (Options panel).  Persisted as
/// `settings.json` inside the data directory, so state such as the
/// "Allow adult metadata (TMDB)" checkbox, source, language and — most
/// importantly — the list of movie / TV-show folders survives restarts.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Options {
    pub source: String,
    pub language: String,
    pub movie_folders: Vec<String>,
    pub tv_folders: Vec<String>,
    pub use_tmdb: bool,
    pub use_tvdb: bool,
    pub use_imdb: bool,
    /// "Allow adult metadata (TMDB)"
    pub allow_adult: bool,
    pub dl_artwork: bool,
    pub dl_subtitles: bool,
    pub dl_trailers: bool,
    pub tmdb_api_key: String,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            source: "tmdb".into(),
            language: "EN".into(),
            movie_folders: Vec::new(),
            tv_folders: Vec::new(),
            use_tmdb: true,
            use_tvdb: false,
            use_imdb: false,
            allow_adult: false,
            dl_artwork: true,
            dl_subtitles: true,
            dl_trailers: false,
            tmdb_api_key: String::new(),
        }
    }
}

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
    ctx.style_mut(|s| {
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
            rounding:     Rounding::same(3.0),
            expansion:    0.0f32,
        };
        let hov = egui::style::WidgetVisuals {
            weak_bg_fill: PANEL_HI,
            bg_fill:      PANEL_HI,
            fg_stroke:    egui::Stroke::new(1.0f32, TEXT),
            bg_stroke:    egui::Stroke::new(1.0f32, ACCENT),
            rounding:     Rounding::same(3.0),
            expansion:    0.0f32,
        };
        let act = egui::style::WidgetVisuals {
            weak_bg_fill: ROW_SEL,
            bg_fill:      ROW_SEL,
            fg_stroke:    egui::Stroke::new(1.0f32, TEXT),
            bg_stroke:    egui::Stroke::new(1.0f32, ACCENT),
            rounding:     Rounding::same(3.0),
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
        egui::Id::new(format!("node:{tag}:{payload:#x}"))
    }
}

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
    pub multi: HashSet<u64>,
    pub search: String,
    pub filter: String,
    pub status: String,
    pub expanded: HashSet<Node>,

    // dialogs
    pub opts_open: bool,
    pub opt_source: String,
    pub opt_folder: String,
    pub opt_tv_folders: Vec<String>,
    pub opt_tvdb: bool,
    pub opt_imdb: bool,
    pub opt_tmdb: bool,
    pub opt_language: String,
    pub opt_artwork: bool,
    pub opt_subtitles: bool,
    pub opt_trailers: bool,
    pub opt_adult: bool,
    pub add_open: bool,
    pub add_title: String,
    pub add_year: String,
    pub del_open: bool,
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
            multi: HashSet::new(),
            search: String::new(),
            filter: "All".into(),
            status: "Ready.".into(),
            expanded: HashSet::new(),
            opts_open: false,
            opt_source: "tmdb".into(),
            opt_folder: "D:\\Movies\\Library\\The".into(),
            opt_tv_folders: vec![
                "D:\\Series\\BBC".into(),
                "D:\\Series\\HBO".into(),
            ],
            opt_tvdb: false,
            opt_imdb: false,
            opt_tmdb: true,
            opt_language: "EN".into(),
            opt_artwork: true,
            opt_subtitles: true,
            opt_trailers: false,
            opt_adult: false,
            add_open: false,
            add_title: String::new(),
            add_year: String::new(),
            del_open: false,
        }
    }

    pub fn visible_rows(&self) -> Vec<Row> {
        let q = self.search.trim().to_lowercase();
        self.rows
            .iter()
            .filter(|r| r.category == self.category)
            .filter(|r| q.is_empty() || r.title.to_lowercase().contains(&q))
            .cloned()
            .collect()
    }

    pub fn selected_row(&self) -> Option<&Row> {
        self.rows.iter().find(|r| r.id == self.selected)
    }

    pub fn sel_size(&self) -> f64 {
        self.selected_row()
            .map(|r| r.media_files.iter().map(|f| f.size_kib).sum::<f64>())
            .unwrap_or(0.0)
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

/// Load an image from `path` into the app's texture cache (decoding once),
/// and return an `egui::Image` sized to `size`. Returns `None` if the file
/// is missing or undecodable.
fn art_image(app: &mut App, ctx: &egui::Context, path: &str, size: f32) -> Option<egui::Image<'static>> {
    if path.is_empty() {
        return None;
    }
    if let Some(tex) = app.image_cache.get(path) {
        return Some(egui::Image::from_texture(tex).max_size(egui::vec2(size, size)));
    }
    let Ok(bytes) = std::fs::read(path) else { return None };
    let Ok(img) = image::load_from_memory(&bytes) else { return None };
    let rgba = img.to_rgba8();
    let sw = rgba.width() as usize;
    let sh = rgba.height() as usize;
    let color = epaint::ColorImage::from_rgba_unmultiplied([sw, sh], rgba.as_raw());
    let tex = ctx.load_texture(path, color, Default::default());
    app.image_cache.insert(path.to_string(), tex.clone());
    Some(egui::Image::from_texture(&tex).max_size(egui::vec2(size, size)))
}

fn art_box(ui: &mut egui::Ui, w: f32, h: f32, label: &str, sub: &str) {
    let (_, rect) = ui.allocate_space(egui::Vec2::new(w, h));
    ui.painter().rect_filled(rect, 4.0, THUMB);
    ui.painter().rect_stroke(rect, 4.0, egui::Stroke::new(1.0f32, EDGE));
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(11.0),
        TEXT_DIM,
    );
    if !sub.is_empty() {
        ui.painter().text(
            rect.max - egui::vec2(8.0, 8.0),
            egui::Align2::RIGHT_BOTTOM,
            sub,
            egui::FontId::monospace(9.0),
            TEXT_DIM,
        );
    }
}

/// An artwork box that shows the real image when `path` is available,
/// otherwise falls back to the greyed-out placeholder.
fn art_box_img(
    ui: &mut egui::Ui,
    app: &mut App,
    w: f32,
    h: f32,
    label: &str,
    sub: &str,
    path: &str,
) {
    let img = art_image(app, ui.ctx(), path, h);
    if let Some(img) = img {
        ui.add(img.shrink_to_fit());
        if !sub.is_empty() {
            ui.add(egui::Label::new(egui::RichText::new(sub).color(TEXT_DIM).size(9.5)));
        }
    } else {
        art_box(ui, w, h, label, sub);
    }
}

fn tab_btn(ui: &mut egui::Ui, label: &str, active: bool) -> bool {
    let btn = egui::Button::new(egui::RichText::new(label).color(if active { TEXT } else { TEXT_DIM }))
        .fill(if active { PANEL_HI } else { Color32::TRANSPARENT })
        .stroke(egui::Stroke::new(if active { 1.0f32 } else { 0.0f32 }, if active { ACCENT } else { EDGE }))
        .min_size(egui::vec2(0.0, 24.0))
        .rounding(Rounding::same(3.0));
    ui.add(btn).clicked()
}

/// Tree row: caret + label + tail. Clicking returns `clicked=true`.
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
) -> bool {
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

    ui.interact(row_rect, id, egui::Sense::click()).clicked()
}

// ── inspector views ────────────────────────────────────────────────────

fn view_details(ui: &mut egui::Ui, app: &mut App, r: &Row) {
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
                art_box(ui, 92.0, 132.0, "Poster", "");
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
    if r.crew.is_empty() {
        ui.add(egui::Label::new(egui::RichText::new("No cast / crew data for this entry.").color(TEXT_DIM)));
        return;
    }
    // Actor head-shots are stored as CHARACTERART named after the person.
    let actor_art: std::collections::HashMap<String, String> = r
        .artwork
        .iter()
        .filter(|a| a.label == "CHARACTERART" && !a.path.is_empty())
        .map(|a| {
            let n = a
                .path
                .rsplit('/')
                .next()
                .unwrap_or("")
                .rsplit('.')
                .next()
                .unwrap_or("")
                .replace('_', " ");
            (n.to_lowercase(), a.path.clone())
        })
        .collect();
    egui::ScrollArea::vertical().id_source("cast_list").auto_shrink([true, false]).show(ui, |ui| {
        for (i, c) in r.crew.iter().enumerate() {
            if i > 0 {
                ui.add(egui::Separator::default().horizontal().spacing(6.0));
                ui.add_space(2.0);
            }
            ui.horizontal(|ui| {
                if let Some(path) = actor_art.get(&c.name.to_lowercase()) {
                    if let Some(img) = art_image(app, ui.ctx(), path, 42.0) {
                        ui.add(img);
                    }
                } else {
                    let (_, rect) = ui.allocate_space(egui::Vec2::new(42.0, 42.0));
                    ui.painter().rect_filled(rect, 6.0, THUMB);
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        c.name.chars().next().unwrap_or('?').to_string(),
                        egui::FontId::proportional(18.0),
                        TEXT_DIM,
                    );
                }
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    ui.add(egui::Label::new(egui::RichText::new(c.name.clone()).strong()).wrap_mode(egui::TextWrapMode::Extend));
                    ui.add(egui::Label::new(egui::RichText::new(c.role.clone()).color(TEXT_DIM)).wrap_mode(egui::TextWrapMode::Extend));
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
    egui::ScrollArea::vertical().id_source("tree_movies").auto_shrink([false, false]).show(ui, |ui| {
        for (i, r) in rows.iter().enumerate() {
            let sel = app.multi.contains(&r.id) || app.selected == r.id;
            let tail = format!("{} · {}", r.year.map(|y| y.to_string()).unwrap_or_default(), r.certification);
            if tree_row_id(ui, ui.id().with("movie_row").with(i), 0, false, false, sel, r.title.as_str(), &tail) {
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
    egui::ScrollArea::vertical().id_source("tree_tv").auto_shrink([false, false]).show(ui, |ui| {
        for r in &rows {
            let sk = Node::Show(r.id);
            let open = app.expanded.contains(&sk);
            let sel = app.multi.contains(&r.id);
            let tail = format!("S{} E{} · {}", r.seasons_total, r.episodes_total, r.show_status);
            if tree_row_id(ui, sk.as_id(), 0, true, open, sel, r.title.as_str(), &tail) {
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
            }
            if open {
                for s in &r.seasons {
                    let sek = Node::Season(r.id, s.number);
                    let sopen = app.expanded.contains(&sek);
                    let tail = format!("{} eps", s.episodes.len());
                    if tree_row_id(ui, sek.as_id(), 1, true, sopen, false, &format!("Season {}", s.number), &tail) {
                        if sopen {
                            app.expanded.remove(&sek);
                        } else {
                            app.expanded.insert(sek);
                        }
                        app.selected = r.id;
                    }
                    if sopen {
                        for (ei, e) in s.episodes.iter().enumerate() {
                            let mark = if e.watched { "✓" } else { " " };
                            let tail = format!("{} {mark}", e.runtime);
                            if tree_row_id(ui, ui.id().with("ep").with(r.id).with(s.number).with(ei), 2, false, false, false, &format!("E{:02} {}", e.number, e.title), &tail) {
                                app.selected = r.id;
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
    egui::ScrollArea::vertical().id_source("tree_sets").auto_shrink([false, false]).show(ui, |ui| {
        for r in &rows {
            let sk = Node::Set(r.id);
            let open = app.expanded.contains(&sk);
            let sel = app.multi.contains(&r.id);
            let tail = format!("{} movies · {}", r.members.len(), r.runtime);
            if tree_row_id(ui, sk.as_id(), 0, true, open, sel, r.title.as_str(), &tail) {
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
            }
            if open {
                for (i, m) in r.members.iter().enumerate() {
                    let mk = Node::Member(r.id, i);
                    let tail = r.year.map(|y| format!("({})", y)).unwrap_or_default();
                    if tree_row_id(ui, mk.as_id(), 1, true, app.expanded.contains(&mk), false, m, &tail) {
                        if app.expanded.contains(&mk) {
                            app.expanded.remove(&mk);
                        } else {
                            app.expanded.insert(mk);
                        }
                        app.selected = r.id;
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

    egui::ScrollArea::vertical().id_source("details_pane").show(ui, |ui| {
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
                art_box(ui, 150.0, 215.0, "Poster", "placeholder");
            }
        }
        ui.add_space(12.0);
    });
}

// ── dialogs ────────────────────────────────────────────────────────────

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
        .resizable(false)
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
                let _ = egui::ComboBox::from_id_source(egui::Id::new("dialog_opts_source"))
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
                let _ = egui::ComboBox::from_id_source(egui::Id::new("dialog_opts_language"))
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

            // ── Movies directory ──
            ui.add(egui::Label::new(egui::RichText::new("Movies").strong().size(13.0)));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add_sized(egui::vec2(80.0, 16.0), egui::Label::new(egui::RichText::new("Folder:").color(TEXT_DIM)));
                ui.add(egui::TextEdit::singleline(&mut app.opt_folder).min_size(egui::vec2(300.0, 20.0)));
            });
            ui.add_space(8.0);

            // ── TV shows directories (multi, addable/removable) ──
            ui.add(egui::Label::new(egui::RichText::new("TV shows").strong().size(13.0)));
            ui.add_space(4.0);
            let mut to_remove: Option<usize> = None;
            if !app.opt_tv_folders.is_empty() {
                ui.horizontal(|ui| {
                    ui.add_sized(egui::vec2(80.0, 16.0), egui::Label::new(egui::RichText::new("Folders:").color(TEXT_DIM)));
                    for (i, f) in app.opt_tv_folders.iter_mut().enumerate() {
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.add(egui::TextEdit::singleline(f).min_size(egui::vec2(260.0, 18.0)));
                                if ui.add(egui::Button::new("×").fill(Color32::TRANSPARENT)).clicked() {
                                    to_remove = Some(i);
                                }
                            });
                            ui.add_space(2.0);
                        });
                    }
                });
                if let Some(i) = to_remove {
                    app.opt_tv_folders.remove(i);
                }
                ui.add_space(4.0);
            } else {
                ui.add(egui::Label::new(egui::RichText::new("(no TV show folders configured)").color(TEXT_DIM).size(11.0)));
            }
            if ui.add(egui::Button::new("＋ Add TV show folder")).clicked() {
                app.opt_tv_folders.push("D:\\Series\\New".into());
            }
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                ui.add(egui::Label::new(egui::RichText::new("Download:").color(TEXT_DIM)));
                ui.checkbox(&mut app.opt_artwork, "Artwork");
                ui.checkbox(&mut app.opt_subtitles, "Subtitles");
                ui.checkbox(&mut app.opt_trailers, "Trailers");
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new("Cancel")).clicked() {
                        app.opts_open = false;
                    }
                    if ui.add(egui::Button::new("OK")).clicked() {
                        app.opts_open = false;
                        app.status = "Options saved.".into();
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
        .resizable(false)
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
                        if !t.is_empty() {
                            let id = app.rows.iter().fold(1u64, |m, r| m.max(r.id)) + 1;
                            let mut row = Row::default_for(app.category, &t, id);
                            row.year = app.add_year.trim().parse().ok();
                            app.rows.push(row);
                            app.selected = id;
                            app.status = format!("'{t}' added (visual only).");
                        } else {
                            app.status = "Add: no title given.".into();
                        }
                        app.add_open = false;
                        app.add_title.clear();
                        app.add_year.clear();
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
        .resizable(false)
        .show(ctx_of(ui), |ui| {
            let sel = app.selected_row().map(|r| r.title.clone()).unwrap_or_else(|| "<no selection>".to_string());
            ui.add(egui::Label::new(
                egui::RichText::new(format!("Remove {sel} from the {} list?", app.category.label())).strong(),
            )
            .wrap_mode(egui::TextWrapMode::Extend));
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(egui::RichText::new("Visual only — no files on disk are touched by this rebuild.").color(TEXT_DIM).size(11.0))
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
                        app.rows.retain(|r| r.id != id);
                        app.selected = 0;
                        app.del_open = false;
                        app.status = "Entry removed (visual only).".into();
                    }
                });
            });
        });
}

// ── top toolbar: logo + icon buttons with drop-downs ───────────────────

fn dialog_dropdown(
    ui: &mut egui::Ui,
    app: &mut App,
    icon: &str,
    label: &str,
    submenu: &[&str],
    handler: fn(&mut App, &str),
) {
    // Use egui::ComboBox for click-away-close / Escape / re-open handling.
    // Each dropdown gets a unique id (`toolbar_dropdown::<label>`) to
    // dodge egui's id-clash detection. The SVG icon is drawn to the left
    // of the label via the `.icon` hook.
    let id_src = egui::Id::new(format!("toolbar_dropdown::{label}"));
    let width = (label.chars().count() as f32 * 7.0 + 42.0).max(96.0);
    let icons = app.icons.clone();
    let icon_name = icon.to_owned();

    let mut chosen: Option<String> = None;
    egui::ComboBox::from_id_source(id_src)
        .width(width)
        .height(26.0)
        .selected_text(label.to_owned())
        .icon(move |ui, rect, vis, _, _| {
            // Draw the icon inside `rect`'s left half (the label sits
            // immediately to the right).
            let icons = icons.clone();
            let icon_name = icon_name.clone();
            if let Some(tex) = icons.tex_id(&icon_name) {
                let icon_size = 16.0f32;
                let icon_center = egui::pos2(rect.min.x + icon_size / 2.0 + 3.0, rect.center().y);
                let icon_rect = egui::Rect::from_center_size(icon_center, egui::vec2(icon_size, icon_size));
                ui.painter().image(
                    tex,
                    icon_rect,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    vis.fg_stroke.color,
                );
            }
        })
        .show_ui(ui, |ui| {
            for s in submenu {
                if ui.add(egui::Button::new(s.to_string()).fill(Color32::TRANSPARENT)).clicked() {
                    chosen = Some(s.to_string());
                    break;
                }
            }
        });
    if let Some(c) = chosen {
        handler(app, &c);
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
        dialog_dropdown(ui, app, "refresh", "Update source(s)",
            &["Refresh movies", "Refresh TV shows", "Refresh selected", "Refresh sets"],
            |app, what| crate::backend::refresh(app, what));
        ui.add(egui::Separator::default().vertical());
        dialog_dropdown(ui, app, "search", "Search & scrape",
            &["New movies", "New seasons", "New episodes",
              "Selected: scrape details", "Selected: download missing"],
            |app, what| crate::backend::scrape_search(app, what));
        ui.add(egui::Separator::default().vertical());
        dialog_dropdown(ui, app, "edit", "Edit",
            &["Edit details", "Edit cast", "Edit files",
              "Selected: edit details", "Selected: remove"],
            |app, what| {
                let n = app.multi.len();
                app.status = match what {
                    w if w.starts_with("Selected:") => {
                        let action = w.strip_prefix("Selected: ").unwrap_or("");
                        format!("Edit → {action} for {n} selected item(s)")
                    }
                    w => format!("Edit – {w} (visual only)"),
                };
            });
        ui.add(egui::Separator::default().vertical());
        dialog_dropdown(ui, app, "rename", "Rename & cleanup",
            &["Rename video", "Rename subs", "Merge duplicates",
              "Selected: rename video", "Selected: rename subs", "Selected: merge dups"],
            |app, what| crate::backend::rename_cleanup(app, what));
        ui.add(egui::Separator::default().vertical());
        dialog_dropdown(ui, app, "new_set", "New movie set",
            &["From selection", "Blank set"],
            |app, what| {
                app.category = Category::MovieSets;
                app.status = format!("New movie set – {what} (visual only)");
            });
        ui.add(egui::Separator::default().vertical());
        dialog_dropdown(ui, app, "help", "Help & options",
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

pub fn ui(ctx: &egui::Context, app: &mut App) {
    // ── top bar: logo + toolbar (icon buttons) ───────────────────────
    egui::TopBottomPanel::top("topbar")
        .frame(egui::Frame::none().fill(PANEL).inner_margin(egui::Margin::symmetric(8.0, 3.0)))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.set_height(ui.available_height());
                toolbar(ui, app);
            });
        });

    // ── search + filter row (right-aligned in the top bar) ──────────
    egui::TopBottomPanel::top("search_bar")
        .frame(egui::Frame::none().fill(PANEL).inner_margin(egui::Margin::symmetric(8.0, 2.0)))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(egui::RichText::new("Filter:").color(TEXT_DIM).size(11.5)));
                    let filters = ["All", "Cert. PG", "Cert. PG-13", "Cert. TV-14", "No trailer", "Missing artwork"];
                    let cur_idx = filters.iter().position(|f| *f == app.filter).unwrap_or(0);
                    let mut idx = cur_idx;
                    egui::ComboBox::from_id_source(egui::Id::new("filter_combo"))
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
    egui::TopBottomPanel::bottom("status")
        .exact_height(26.0)
        .frame(egui::Frame::none().fill(EDGE))
        .show(ctx, |ui| {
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

    // ── CENTER: three columns — [ vertical selector | list | detail ] ─
    egui::CentralPanel::default()
        .frame(egui::Frame::none().fill(BG))
        .show(ctx, |ui| {
            let panel = ui.max_rect();
            let strip_w = 80.0_f32;
            let detail_w = (panel.width() * 0.42).clamp(300.0, 560.0);
            let list_w = (panel.width() - strip_w - detail_w).max(120.0);

            let r_strip  = egui::Rect::from_min_max(panel.min, egui::pos2(panel.min.x + strip_w, panel.max.y));
            let r_list   = egui::Rect::from_min_max(egui::pos2(panel.min.x + strip_w, panel.min.y), egui::pos2(panel.min.x + strip_w + list_w, panel.max.y));
            let r_detail = egui::Rect::from_min_max(egui::pos2(panel.min.x + strip_w + list_w, panel.min.y), panel.max);

            ui.allocate_ui_at_rect(r_strip,  |ui| category_strip(ui, app));
            ui.allocate_ui_at_rect(r_list,   |ui| list_pane(ui, app));
            ui.allocate_ui_at_rect(r_detail, |ui| right_pane(ui, app));

            dlg_options(ui, app);
            dlg_add(ui, app);
            dlg_del(ui, app);
        });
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
                    Rounding::same(5.0),
                    ROW_SEL,
                    egui::Stroke::new(1.5f32, ACCENT),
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
}
