//! Ographis as a desktop program.
//!
//!     ographis [model.ographis]

// No console window behind the program on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use og_gui::{theme, App};

struct Window {
    app: App,
    title: String,
    /// Frames drawn so far, up to the last in which the window is made to fill the screen.
    frames: u8,
}

impl eframe::App for Window {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // The window fills the screen when it is first shown. eframe makes it hidden and
        // shows it after the first frame. On Windows a window made hidden and filling the
        // screen can come up at its plain size while it still counts as filling it, and
        // asking for what it already counts as does nothing there. So when it is shown, it
        // is let go of filling the screen and asked to again, which works whichever way it
        // counts; and once more a moment later, should it still be much smaller than the
        // screen. Then the user decides.
        if self.frames < 12 {
            self.frames += 1;
            let ctx = ui.ctx().clone();
            let fill = |ctx: &egui::Context| {
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
            };
            if self.frames == 2 {
                fill(&ctx);
            } else if self.frames == 12 {
                let (inner, screen) = ctx.input(|i| (i.viewport().inner_rect, i.viewport().monitor_size));
                if let (Some(inner), Some(screen)) = (inner, screen) {
                    if inner.width() < screen.x * 0.9 && inner.height() < screen.y * 0.85 {
                        fill(&ctx);
                    }
                }
            }
            if self.frames < 12 {
                ctx.request_repaint_after(std::time::Duration::from_millis(40));
            }
        }
        self.app.ui(ui);
        let title = og_gui::app::window_title(&self.app);
        if title != self.title {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }
}

fn main() -> eframe::Result {
    og_engine::crash::install(concat!("Ographis ", env!("CARGO_PKG_VERSION")));
    let mut app = App::new();
    app.look_for_recovery();
    match std::env::args().nth(1) {
        Some(path) => {
            if let Err(e) = app.load(std::path::Path::new(&path)) {
                eprintln!("{}", e);
            }
        }
        // Without a model, the start screen shows the latest models and the examples.
        None => app.start_screen = true,
    }
    let options = eframe::NativeOptions {
        // Maximized at start, filling the screen, with the size to go back to when it is
        // made smaller.
        viewport: egui::ViewportBuilder::default()
            .with_title("Ographis")
            .with_icon(og_gui::brand::window_icon())
            .with_inner_size([1600.0, 960.0])
            .with_min_inner_size([960.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Ographis",
        options,
        Box::new(|cc| {
            theme::install(&cc.egui_ctx);
            Ok(Box::new(Window { app, title: String::new(), frames: 0 }))
        }),
    )
}
