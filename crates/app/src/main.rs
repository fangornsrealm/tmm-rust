// Building the lib target compiles this same file a second time, without
// `main`, so the binary-only items look unreachable. Silence that for the
// lib build only; the binary build is unaffected.
#![cfg_attr(not(test), allow(dead_code, unused_imports, unused_variables))]

mod app;
mod backend;
mod model;

// The persistent user configuration is also exposed as a library target
// (`tmm_rust_lib`) so integration tests can reach it through its public
// path. Only `settings` is re-exported; the rest of the binary stays
// private, and the dead-code lints below keep the lib target quiet about
// the binary-only items.
pub mod settings;

use std::path::PathBuf;

/// The default home directory for all tmm-rust persistent state (the database
/// and any user configuration), e.g. `~/.local/share/tmm-rust/`.
///
/// Resolved under all circumstances and created if it does not exist yet:
///
///   1. `XDG_DATA_HOME` (if set and non-empty) → `$XDG_DATA_HOME/tmm-rust`
///   2. `HOME` (or the OS home dir) → `$HOME/.local/share/tmm-rust`
///   3. a best-effort fallback in the current working directory
///      (`./tmm-rust-data`) if no home can be found at all.
///
/// The directory is created on demand so callers can rely on it existing.
pub fn default_data_dir() -> PathBuf {
    let dir = if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
        if !xdg.trim().is_empty() {
            PathBuf::from(xdg).join("tmm-rust")
        } else {
            dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("tmm-rust")
        }
    } else {
        dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("tmm-rust")
    };
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// Read the media folders from the user configuration file
/// (`movie_dirs` / `tv_dirs`, with the legacy `movie_dir` / `tv_dir` fallback).
/// The config lives in the data dir (`default_data_dir()/config.json`); when
/// no user config is present yet we fall back to the bundled sample in
/// `data/config.json` next to the repository so a fresh checkout still scans
/// the example folders.
///
/// Since Job 20 the authoritative source of the folder lists is
/// `settings.json` (see the `settings` module); the legacy `config.json` is
/// only read as a migration source. This function keeps the legacy spelling
/// working so a fresh checkout with no settings at all still has something
/// to scan.
fn config_dirs() -> Option<(Vec<PathBuf>, Vec<PathBuf>)> {
    let user_cfg = default_data_dir().join("config.json");
    let candidates = [user_cfg, PathBuf::from("data/config.json")];
    let p = candidates.iter().find(|p| p.is_file())?;
    let s = std::fs::read_to_string(p).ok()?;
    let v: serde_json::Value = serde_json::from_str(&s).ok()?;
    let one = |key: &str| -> Vec<PathBuf> {
        v.get(key)
            .and_then(|x| x.as_str())
            .map(|s| PathBuf::from(s))
            .into_iter()
            .collect()
    };
    let many = |key: &str| -> Vec<PathBuf> {
        v.get(key)
            .and_then(|x| x.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(PathBuf::from))
                    .collect()
            })
            .unwrap_or_default()
    };
    let movie_dirs = many("movie_dirs");
    let tv_dirs = many("tv_dirs");
    let movie_dirs = if movie_dirs.is_empty() { one("movie_dir") } else { movie_dirs };
    let tv_dirs = if tv_dirs.is_empty() { one("tv_dir") } else { tv_dirs };
    Some((movie_dirs, tv_dirs))
}

/// Resolve the folders to scan at startup.
///
/// `settings.json` wins (Job 20 made it the real backing store for the
/// Options window); the legacy `config.json` — including the bundled
/// `data/config.json` sample — is only used when no settings file exists yet.
fn startup_dirs() -> (Vec<PathBuf>, Vec<PathBuf>) {
    let dir = default_data_dir();
    let s = settings::load(&dir);
    let to_paths = |v: &[String]| -> Vec<PathBuf> {
        v.iter().filter(|p| !p.trim().is_empty()).map(PathBuf::from).collect()
    };
    let (mut movie_dirs, mut tv_dirs) = (to_paths(&s.movie_folders), to_paths(&s.tv_folders));
    if movie_dirs.is_empty() && tv_dirs.is_empty() {
        if let Some((m, t)) = config_dirs() {
            movie_dirs = m;
            tv_dirs = t;
        }
    }
    (movie_dirs, tv_dirs)
}

fn main() {
    // Args:
    //   --screenshot <out.png>          write a PNG of the UI and exit
    //   --load-example <library.json>   load the real example library and render it
    //   [storage_dir]                   where tmm-storage persists (default: ./tmm_storage)
    let args: Vec<String> = std::env::args().collect();
    let mut screenshot: Option<PathBuf> = None;
    let mut load_example: Option<PathBuf> = None;
    let mut preset: Option<String> = None;
    // Default storage (database + config) under the user's home data dir,
    // e.g. ~/.local/share/tmm-rust/ (see `default_data_dir`). Overridable by
    // the TMM_STORAGE_DIR env var or --storage-dir for CI/testing.
    let mut storage_dir = std::env::var("TMM_STORAGE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| default_data_dir());

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--screenshot" => {
                if i + 1 < args.len() {
                    screenshot = Some(PathBuf::from(&args[i + 1]));
                    i += 2;
                    continue;
                }
                eprintln!("--screenshot requires a file path");
                std::process::exit(2);
            }
            "--load-example" => {
                if i + 1 < args.len() {
                    load_example = Some(PathBuf::from(&args[i + 1]));
                    i += 2;
                    continue;
                }
                eprintln!("--load-example requires a library.json path");
                std::process::exit(2);
            }
            "--preset" => {
                if i + 1 < args.len() {
                    preset = Some(args[i + 1].clone());
                    i += 2;
                    continue;
                }
                eprintln!("--preset requires a name (search | search_multi | tvtree)");
                std::process::exit(2);
            }
            "--storage-dir" => {
                if i + 1 < args.len() {
                    storage_dir = PathBuf::from(&args[i + 1]);
                    i += 2;
                    continue;
                }
            }
            _ => {
                i += 1;
                continue;
            }
        }
    }

    // Startup: prefer the persisted library (tmm-storage JSON db). When the
    // db is empty, scan the folders from data/config.json with the NFO
    // parsers, persist them, and display the real contents.
    let (movies, shows, sets, startup_status) = match &load_example {
        Some(json) => {
            let loaded = backend::load_example(json, &storage_dir);
            (
                loaded.movies,
                loaded.shows,
                loaded.sets,
                loaded.report,
            )
        }
        None => {
            // Fast path: the SQLite database (sorted lists, no re-parsing).
            // Falls back to the JSON store for anything missing there.
            let (movies, shows, sets, files) = backend::load_from_db(&storage_dir);
            if movies.is_empty() && shows.is_empty() {
                let (movie_dirs, tv_dirs) = startup_dirs();
                let scan_dirs = [movie_dirs.clone(), tv_dirs.clone()].concat();
                if scan_dirs.is_empty() {
                    let lib = backend::sample_library();
                    let (m, s, st) = backend::library_to_laf(&lib);
                    (m, s, st, "Ready. (no db, no folders configured — showing sample library)".into())
                } else {
                    // Job 22: episode files found under a movie folder are
                    // skipped, not filed as one-off "movies".
                    let (m, mf, tv_skipped) = backend::scan_movies_with_tv_report(&movie_dirs);
                    let (s, tf) = backend::scan_tv(&tv_dirs);
                    let mut files = files;
                    files.extend(mf);
                    files.extend(tf);
                    backend::save_to_storage(&storage_dir, &m, &s, &files);
                    let (mr, sr, st) = backend::core_library_to_laf(&m, &s, &[], &files);
                    let skip_note = if tv_skipped > 0 {
                        format!(", {tv_skipped} TV episode file(s) skipped as not movies")
                    } else {
                        String::new()
                    };
                    (
                        mr,
                        sr,
                        st,
                        format!(
                            "Scanned {} → {} movies, {} TV shows (saved to {}){skip_note}",
                            scan_dirs.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", "),
                            m.len(),
                            s.len(),
                            storage_dir.display()
                        ),
                    )
                }
            } else {
                let (mr, sr, st) = backend::core_library_to_laf(&movies, &shows, &sets, &files);
                (
                    mr,
                    sr,
                    st,
                    format!(
                        "Loaded {} movies + {} TV shows from {}",
                        movies.len(),
                        shows.len(),
                        storage_dir.display()
                    ),
                )
            }
        }
    };

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1180.0, 700.0])
            .with_min_inner_size([980.0, 560.0])
            .with_title("tinyMediaManager"),
        ..Default::default()
    };

    let creator = Box::new(move |cc: &eframe::CreationContext<'_>| {
        // Enable remote (http/https) and local (file://) image loading so
        // the Search & Identify dialog can show TMDB posters.
        egui_extras::install_image_loaders(&cc.egui_ctx);
        app::install_visuals(&cc.egui_ctx);
        // Load SVG-icons → PNG → GPU textures once; keep the handles on the
        // App so every widget can reference them by name.
        let icons = app::Icons::preload(&cc.egui_ctx);
        let mut start = app::App::new(movies, shows, sets, icons);
        start.storage_dir = storage_dir.clone();
        // Job 20: the Options window edits the persisted settings, so seed
        // every field from the settings file instead of hard-coded defaults.
        let loaded = settings::load(&storage_dir);
        start.apply_settings(&loaded);
        start.status = startup_status;
        Ok(Box::new(TmmRunner {
            state: start,
            screenshot: screenshot.clone(),
            armed: false,
            preset: preset.clone(),
            repaint_left: if screenshot.is_some() { 8 } else { 0 },
        }) as Box<dyn eframe::App>)
    });

    if let Err(e) = eframe::run_native("tinyMediaManager", native_options, creator) {
        eprintln!("eframe error: {e}");
        std::process::exit(1);
    }
}

struct TmmRunner {
    state: app::App,
    screenshot: Option<PathBuf>,
    armed: bool,
    /// One-shot UI preset applied on the first frame (e.g. "search" opens
    /// the Search & Identify dialog on the selected entry; "tvtree" expands
    /// the first TV show). Useful for QA screenshots; ignored otherwise.
    preset: Option<String>,
    /// How many more frames to request a repaint for (screenshot mode only),
    /// so the second, real frame is guaranteed to render before we capture.
    repaint_left: u32,
}

impl eframe::App for TmmRunner {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // In --screenshot mode the window otherwise never repaints a second
        // time once it goes idle (no input / occlusion events on Wayland), so
        // the screenshot callback in `ui` below would never fire. Request a
        // handful of repaints so the second (real) frame is guaranteed to
        // render and the PNG can be captured.
        if self.screenshot.is_some() && self.repaint_left > 0 {
            self.repaint_left -= 1;
            ui.ctx().request_repaint();
        }
        // One-shot preset (driven by `--preset`).
        if let Some(p) = self.preset.take() {
            match p.as_str() {
                "search" => {
                    // Select the first entry of the current category and open
                    // the Search & Identify dialog on it.
                    if let Some(first) = self
                        .state
                        .rows
                        .iter()
                        .find(|r| r.category == self.state.category)
                    {
                        let id = first.id;
                        self.state.selected = id;
                        self.state.multi.clear();
                        self.state.multi.insert(id);
                    }
                    self.state.open_search();
                }
                "search_multi" => {
                    // Select the first two entries of the current category so
                    // the dialog's multi-entry (Back / Next / OK) flow shows.
                    let ids: Vec<u64> = self
                        .state
                        .rows
                        .iter()
                        .filter(|r| r.category == self.state.category)
                        .take(2)
                        .map(|r| r.id)
                        .collect();
                    if let Some(first) = ids.first().copied() {
                        self.state.selected = first;
                        self.state.multi.clear();
                        for id in &ids {
                            self.state.multi.insert(*id);
                        }
                    }
                    self.state.open_search();
                }
                "tvtree" => {
                    // Switch to TV shows and expand the first show's first
                    // season so the per-episode indicator columns are visible.
                    use app::{Node};
                    use model::Category;
                    self.state.category = Category::TvShows;
                    if let Some(show) = self
                        .state
                        .rows
                        .iter()
                        .find(|r| r.category == Category::TvShows)
                    {
                        let show_id = show.id;
                        self.state.selected = show_id;
                        self.state.expanded.insert(Node::Show(show_id));
                        if let Some(season) = show.seasons.first() {
                            self.state
                                .expanded
                                .insert(Node::Season(show_id, season.number));
                        }
                    }
                }
                "episode" => {
                    // Switch to TV shows, expand the first show + season, and
                    // select the first episode so the Details pane renders the
                    // episode's metadata (Job 5: abstract, aired date, guest
                    // stars, director, fanart, …).
                    use app::Node;
                    use model::Category;
                    self.state.category = Category::TvShows;
                    if let Some(show) = self
                        .state
                        .rows
                        .iter()
                        .find(|r| r.category == Category::TvShows)
                    {
                        let show_id = show.id;
                        self.state.selected = show_id;
                        self.state.expanded.insert(Node::Show(show_id));
                        if let Some(season) = show.seasons.first() {
                            let snum = season.number;
                            self.state
                                .expanded
                                .insert(Node::Season(show_id, snum));
                            self.state.sel_episode = Some((snum, 0));
                        }
                    }
                }
                "setmember" => {
                    // Switch to Movie sets and select the first member of the
                    // first set so the Details pane renders the movie's
                    // metadata (Job 5: abstract, release date, director,
                    // actors, fanart, …).
                    use model::Category;
                    self.state.category = Category::MovieSets;
                    if let Some(set) = self
                        .state
                        .rows
                        .iter()
                        .find(|r| r.category == Category::MovieSets)
                    {
                        self.state.selected = set.id;
                        if !set.members.is_empty() {
                            self.state.sel_member = Some(0);
                        }
                    }
                }
                other => {
                    eprintln!("unknown --preset '{other}' (use 'search' or 'tvtree')");
                }
            }
        }

        // Build the LAF.
        app::ui(ui, &mut self.state);

        // Second pass: register the screenshot callback (it fires inside
        // egui_glow's paint pass, after all UI meshes, when the GL buffer
        // holds the rendered content).
        if !self.armed {
            self.armed = true;
        } else if let Some(target) = self.screenshot.clone() {
            let target_r = target.clone();
            let cb = egui_glow::CallbackFn::new(move |info, painter: &egui_glow::Painter| {
                let [w, h] = info.screen_size_px;
                if w == 0 || h == 0 {
                    eprintln!("screenshot: zero-size framebuffer");
                    std::process::exit(2);
                }
                let img = painter.read_screen_rgba([w, h]);
                let n = w as usize * h as usize;
                let mut buf = vec![0u8; n * 4];
                let pxs = img.pixels.as_slice();
                for (dst, px) in buf.chunks_exact_mut(4).zip(pxs) {
                    let [r, g, b, a] = px.to_srgba_unmultiplied();
                    dst[0] = r;
                    dst[1] = g;
                    dst[2] = b;
                    dst[3] = a;
                }
                match image::RgbaImage::from_raw(w, h, buf) {
                    Some(o) => {
                        if let Err(e) = o.save(target_r.as_path()) {
                            eprintln!("screenshot save failed: {e}");
                        } else {
                            eprintln!("screenshot saved to {:?}", target_r);
                        }
                    }
                    None => eprintln!("screenshot: bad pixel size {}x{}", w, h),
                }
                std::process::exit(0);
            });

            let cb_arc = std::sync::Arc::new(cb);
            // Use an Area (not a second CentralPanel) so it doesn't cull
            // or clip the app's own central panel.
            egui::Area::new(egui::Id::unique("screenshot_cb"))
                .order(egui::Order::Middle)
                .fixed_pos(egui::pos2(0.5, 0.5))
                .show(ui.ctx(), |ui| {
                    let tiny = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                    ui.painter().add(egui::Shape::Callback(egui::PaintCallback {
                        rect: tiny,
                        callback: cb_arc.clone(),
                    }));
                });
        }

        ui.ctx().request_repaint();
    }
}
