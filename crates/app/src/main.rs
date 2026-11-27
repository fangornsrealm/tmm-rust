mod app;
mod backend;
mod model;

use std::path::PathBuf;

fn main() {
    // Args:
    //   --screenshot <out.png>          write a PNG of the UI and exit
    //   --load-example <library.json>   load the real example library and render it
    //   [storage_dir]                   where tmm-storage persists (default: ./tmm_storage)
    let args: Vec<String> = std::env::args().collect();
    let mut screenshot: Option<PathBuf> = None;
    let mut load_example: Option<PathBuf> = None;
    let mut storage_dir = PathBuf::from(std::env::var("TMM_STORAGE_DIR").unwrap_or_else(|_| "tmm_storage".to_string()));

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

    // If --load-example was given, load the real library through the
    // tmm-rust backend (parser + storage + scraper) before we show the UI.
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
            // Default: in-memory sample library (no disk I/O).
            let lib = backend::sample_library();
            let (m, s, st) = backend::library_to_laf(&lib);
            (m, s, st, "Ready.".into())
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
        app::install_visuals(&cc.egui_ctx);
        // Load SVG-icons → PNG → GPU textures once; keep the handles on the
        // App so every widget can reference them by name.
        let icons = app::Icons::preload(&cc.egui_ctx);
        let mut start = app::App::new(movies, shows, sets, icons);
        start.status = startup_status;
        Ok(Box::new(TmmRunner {
            state: start,
            screenshot,
            armed: false,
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
}

impl eframe::App for TmmRunner {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Build the LAF.
        app::ui(ctx, &mut self.state);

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
                for (dst, px) in buf.chunks_exact_mut(4).zip(img.pixels) {
                    dst[0] = px.r();
                    dst[1] = px.g();
                    dst[2] = px.b();
                    dst[3] = px.a();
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
            egui::Area::new(egui::Id::new("screenshot_cb"))
                .order(egui::Order::Middle)
                .fixed_pos(egui::pos2(0.5, 0.5))
                .show(ctx, |ui| {
                    let tiny = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                    ui.painter().add(egui::Shape::Callback(egui::PaintCallback {
                        rect: tiny,
                        callback: cb_arc.clone(),
                    }));
                });
        }

        ctx.request_repaint();
    }
}
