//! ViceTune on iPhone: one full-screen window around the same app as on the
//! desktop, drawn with Metal (wgpu), without the desktop's shell, tray,
//! title bar, updater or MilkDrop.

use vicetune::{app, backend, paths, settings};

/// The app, driven by eframe's frame callbacks.
struct Phone {
    app: app::App,
    waker: backend::Waker,
    /// Frames drawn, for the startup log's first few.
    frames: u32,
}

impl eframe::App for Phone {
    fn persist_egui_memory(&self) -> bool {
        false
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.frames < 3 {
            vicetune::ios::trace(&format!("frame {} logic", self.frames));
        }
        self.waker.attach(ctx);
        self.app.background_frame(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // The notch, the Dynamic Island and the home indicator: keep the app
        // inside the part of the screen that is free.
        let safe = vicetune::ios::safe_area();
        let rect = ui.max_rect();
        let inner = egui::Rect::from_min_max(
            rect.min + egui::vec2(safe.left, safe.top),
            rect.max - egui::vec2(safe.right, safe.bottom),
        );
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
        if self.frames < 3 {
            vicetune::ios::trace(&format!("frame {} drawing, safe area {safe:?}", self.frames));
        }
        self.app.frame_ui(&mut child);
        if self.frames < 3 {
            vicetune::ios::trace(&format!("frame {} drawn", self.frames));
        }
        self.frames += 1;
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        egui::Color32::from_rgb(12, 12, 12).to_normalized_gamma_f32()
    }

    fn on_exit(&mut self) {
        self.app.save_state();
        self.app.flush_files();
    }
}

pub fn run() -> eframe::Result<()> {
    use vicetune::ios::trace;
    let _ = std::fs::remove_file(vicetune::ios::documents().join("ViceTune-startup.log"));
    vicetune::ios::keep_crashes();
    trace(concat!("ViceTune ", env!("CARGO_PKG_VERSION"), " starting"));
    let waker = backend::Waker::default();
    trace("finding folders");
    let folders = paths::AppDirs::discover();
    trace(&format!("folders: {:?}", folders.dirs));
    let dirs = folders.dirs.clone();
    let _ = dirs.ensure();
    let _ = fastframe_log::Logging::new("vicetune", env!("CARGO_PKG_VERSION"))
        .filter("warn,vicetune=info")
        .file(dirs.log_file())
        .max_file_size(4 * 1024 * 1024)
        .panic_log(dirs.panic_log())
        .init();
    // Logging set its own panic hook; ours goes on top.
    vicetune::ios::keep_crashes();
    trace("starting the audio session");
    // Music keeps playing with the screen locked or in another app.
    vicetune::ios::start_audio_session();
    trace("audio session started");
    trace("loading settings");
    let settings = settings::Settings::load(&dirs.settings_file());
    trace("loading emoji");
    vicetune::emoji::install(false);
    let options = app::AppOptions {
        restore_sign_in: true,
        media_controls: false,
        tray: false,
        autostart: false,
    };
    trace("creating the app");
    let app = app::App::new(&waker, dirs, settings, options);
    trace("opening the window");
    let native = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        viewport: egui::ViewportBuilder::default().with_title("ViceTune"),
        ..Default::default()
    };
    eframe::run_native(
        "ViceTune",
        native,
        Box::new(move |cc| {
            trace("window open");
            waker.attach(&cc.egui_ctx);
            Ok(Box::new(Phone { app, waker, frames: 0 }))
        }),
    )
}
