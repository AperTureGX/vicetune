//! ViceTune on iPhone: one full-screen window around the same app as on the
//! desktop, drawn with Metal (wgpu), without the desktop's shell, tray,
//! title bar, updater or MilkDrop.

use vicetune::{app, backend, paths, settings};

/// The app, driven by eframe's frame callbacks.
struct Phone {
    app: app::App,
    waker: backend::Waker,
}

impl eframe::App for Phone {
    fn persist_egui_memory(&self) -> bool {
        false
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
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
        self.app.frame_ui(&mut child);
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
    let waker = backend::Waker::default();
    let folders = paths::AppDirs::discover();
    let dirs = folders.dirs.clone();
    let _ = dirs.ensure();
    let _ = fastframe_log::Logging::new("vicetune", env!("CARGO_PKG_VERSION"))
        .filter("warn,vicetune=info")
        .file(dirs.log_file())
        .max_file_size(4 * 1024 * 1024)
        .panic_log(dirs.panic_log())
        .init();
    // Music keeps playing with the screen locked or in another app.
    vicetune::ios::start_audio_session();
    let settings = settings::Settings::load(&dirs.settings_file());
    vicetune::emoji::install(false);
    let options = app::AppOptions {
        restore_sign_in: true,
        media_controls: false,
        tray: false,
        autostart: false,
    };
    let app = app::App::new(&waker, dirs, settings, options);
    let native = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        viewport: egui::ViewportBuilder::default().with_title("ViceTune"),
        ..Default::default()
    };
    eframe::run_native(
        "ViceTune",
        native,
        Box::new(move |cc| {
            waker.attach(&cc.egui_ctx);
            Ok(Box::new(Phone { app, waker }))
        }),
    )
}
