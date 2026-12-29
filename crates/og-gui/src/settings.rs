//! The settings window: tabs on the left, and what each tab sets up on the right: the
//! connections to databases and to web APIs that models use by name, background maps of
//! one's own, and how the program behaves.

use crate::sources::{self, Layers};
use crate::theme::{self, Palette};
use eframe::egui::{self, Align, Layout, RichText, TextEdit};
use og_engine::io::Backend;
use og_engine::settings::{Connection, Settings};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Connections,
    Apis,
    Maps,
    General,
}

const TABS: &[(Tab, &str)] =
    &[(Tab::General, "General"), (Tab::Connections, "Database connections"), (Tab::Apis, "API connections"), (Tab::Maps, "Background maps")];

/// The background map the map under the canvas starts with: "none", "osm", "openfreemap", or
/// the name of one of one's own.
pub fn default_background(s: &Settings) -> String {
    let v = s.other.get("default_background").and_then(|v| v.as_str()).unwrap_or("osm").to_string();
    // A map of one's own that has been taken away is OpenStreetMap again.
    if v == "none" || v == "osm" || v == "openfreemap" || s.maps.iter().any(|m| m.name == v) {
        v
    } else {
        "osm".into()
    }
}

/// The folder Open and Save as begin in, and where an unsaved model reads and writes, when
/// one is set and is there.
pub fn start_folder(s: &Settings) -> Option<std::path::PathBuf> {
    s.other.get("start_folder").and_then(|v| v.as_str()).map(std::path::PathBuf::from).filter(|p| p.is_dir())
}

/// How many features each input reads in a trial run, from the settings.
pub fn trial_features(s: &Settings) -> usize {
    s.other.get("trial_features").and_then(|v| v.as_u64()).filter(|n| *n > 0).map_or(1000, |n| n as usize)
}

/// Whether runs are offline: no request leaves the computer, and the map in the window
/// shows only the tiles it has kept.
pub fn offline(s: &Settings) -> bool {
    s.other.get("offline").and_then(|v| v.as_bool()).unwrap_or(false)
}

/// Where the description of an API was read from last, to read it again.
pub fn last_api_description(s: &Settings) -> String {
    s.other.get("last_api_description").and_then(|v| v.as_str()).unwrap_or("").to_string()
}

/// Whether expressions get suggestions while they are written.
pub fn suggestions(s: &Settings) -> bool {
    s.other.get("suggestions").and_then(|v| v.as_bool()).unwrap_or(true)
}

/// Whether the help of every setting in a form is shown under it, rather than when the
/// pointer rests on the setting.
pub fn hints_always(s: &Settings) -> bool {
    s.other.get("hints_always").and_then(|v| v.as_bool()).unwrap_or(false)
}

/// Whether a notice is shown when a long run finishes, and after how many seconds a run counts
/// as long.
pub fn notify(s: &Settings) -> Option<f64> {
    let on = s.other.get("notify").and_then(|v| v.as_bool()).unwrap_or(false);
    on.then(|| s.other.get("notify_after").and_then(|v| v.as_f64()).unwrap_or(30.0).max(0.0))
}

/// Whether motion is kept to a minimum: no running dots on the wires, no glide when the view
/// moves.
pub fn reduce_motion(s: &Settings) -> bool {
    s.other.get("reduce_motion").and_then(|v| v.as_bool()).unwrap_or(false)
}

/// The look of the program: light (from the start), dark, or as the system is set.
pub const THEMES: &[(&str, &str)] = &[("light", "Light"), ("dark", "Dark"), ("system", "As the system")];

/// The look chosen in the settings: light, dark or system.
pub fn theme_choice(s: &Settings) -> &str {
    match s.other.get("theme").and_then(|v| v.as_str()) {
        Some("dark") => "dark",
        Some("system") => "system",
        _ => "light",
    }
}

/// How large the whole program is drawn, 1 as it is made.
pub fn ui_scale(s: &Settings) -> f32 {
    s.other.get("ui_scale").and_then(|v| v.as_f64()).map_or(1.0, |v| v as f32).clamp(0.5, 3.0)
}

const MAP_KINDS: &[(&str, &str)] = &[
    ("xyz", "Tiles: an address with {z}/{x}/{y}"),
    ("wms", "WMS"),
    ("wmts", "WMTS"),
    ("vector", "Vector tiles in the OpenMapTiles schema, drawn by Ographis"),
];
const MAP_LOGINS: &[(&str, &str)] =
    &[("", "None"), ("basic", "A user and a password"), ("key_query", "A key in the address"), ("key_header", "A key in a header")];

/// Writes the settings to a file to hand on, without passwords, keys or secrets.
pub fn export_settings(settings: &Settings, file: &std::path::Path) -> Result<String, String> {
    let text = serde_json::to_string_pretty(&settings.without_secrets()).map_err(|e| e.to_string())?;
    std::fs::write(file, text).map_err(|e| format!("{} could not be written: {}", file.display(), e))?;
    let n = settings.connections.len() + settings.apis.len() + settings.maps.len();
    Ok(format!("{} {} written to {}, without passwords and keys.", n, if n == 1 { "connection or map" } else { "connections and maps" }, file.display()))
}

/// Takes in settings that were exported, and says what came in.
pub fn import_settings(settings: &mut Settings, file: &std::path::Path) -> Result<String, String> {
    let text = std::fs::read_to_string(file).map_err(|e| format!("{} could not be read: {}", file.display(), e))?;
    let from: Settings = serde_json::from_str(&text).map_err(|_| format!("{} is not a file of settings of Ographis.", file.display()))?;
    let done = settings.import(from);
    let mut said = format!("{} added, {} put in place of those with the same name.", done.added, done.replaced);
    if done.need_secret > 0 {
        said.push_str(&format!(" Write the password or key of {} under their tabs.", done.need_secret));
    }
    Ok(said)
}

/// What a login in the browser gave: what to fetch new tokens with, if anything.
type LoginAnswer = Result<Option<String>, String>;

pub struct SettingsWindow {
    pub tab: Tab,
    /// The connection that is shown, by its place in the list.
    pub selected: Option<usize>,
    /// The answer to Test, and the connection it was for.
    pub tested: Option<(usize, Result<String, String>)>,
    testing: Option<(usize, Receiver<Layers>)>,
    /// The answer to Test for an API connection, and the connection it was for.
    pub api_tested: Option<(usize, Result<String, String>)>,
    api_testing: Option<(usize, Receiver<Result<String, String>>)>,
    /// A login in the browser that is waited for, for the API connection by its place.
    api_login: Option<(usize, Receiver<LoginAnswer>)>,
    /// What exporting or importing the settings did.
    pub moved: Option<Result<String, String>>,
    /// What went wrong when the settings were written, if anything.
    pub save_error: Option<String>,
    /// The API connection that is shown.
    pub api: Option<usize>,
    /// The background map that is shown.
    pub map: Option<usize>,
}

impl SettingsWindow {
    pub fn new(settings: &Settings) -> SettingsWindow {
        SettingsWindow {
            tab: Tab::General,
            selected: if settings.connections.is_empty() { None } else { Some(0) },
            tested: None,
            testing: None,
            api_tested: None,
            api_testing: None,
            api_login: None,
            moved: None,
            save_error: None,
            api: if settings.apis.is_empty() { None } else { Some(0) },
            map: if settings.maps.is_empty() { None } else { Some(0) },
        }
    }

    pub fn busy(&self) -> bool {
        self.testing.is_some() || self.api_testing.is_some() || self.api_login.is_some()
    }

    /// Tries an API connection in a thread: a token, and a request to its test address.
    fn test_api(&mut self, i: usize, c: &og_engine::web::ApiConnection, backend: Arc<og_gdal::GdalBackend>) {
        let (tx, rx) = channel();
        let c = c.clone();
        std::thread::spawn(move || {
            let _ = tx.send(og_engine::web::try_connection(&*backend as &dyn Backend, &c));
        });
        self.api_testing = Some((i, rx));
        self.api_tested = None;
    }

    /// Lists the tables of a connection in a thread, to see that it works.
    fn test(&mut self, i: usize, c: &Connection, backend: Arc<og_gdal::GdalBackend>) {
        let conn = match og_engine::nodes::named_connection(c) {
            Ok(c) => c,
            Err(e) => {
                self.tested = Some((i, Err(e.0)));
                return;
            }
        };
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(sources::db_layers(&*backend as &dyn Backend, &conn));
        });
        self.testing = Some((i, rx));
        self.tested = None;
    }

    /// Draws the window. Returns whether it is to close; changes are made in `settings`, and
    /// `changed` says whether there are any.
    pub fn show(&mut self, ctx: &egui::Context, pal: &Palette, settings: &mut Settings, backend: &Arc<og_gdal::GdalBackend>) -> (bool, bool) {
        let mut close = false;
        let mut changed = false;
        if let Some((i, rx)) = &self.testing {
            if let Ok(found) = rx.try_recv() {
                let answer = found.map(|l| format!("Connected. The database has {} {} with geometry.", l.len(), if l.len() == 1 { "table" } else { "tables" }));
                self.tested = Some((*i, answer));
                self.testing = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
        }
        if let Some((i, rx)) = &self.api_testing {
            if let Ok(answer) = rx.try_recv() {
                self.api_tested = Some((*i, answer));
                self.api_testing = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
        }
        if let Some((i, rx)) = &self.api_login {
            if let Ok(answer) = rx.try_recv() {
                let i = *i;
                self.api_tested = Some((
                    i,
                    match answer {
                        Ok(Some(refresh)) => {
                            if let Some(c) = settings.apis.get_mut(i) {
                                c.refresh = refresh;
                                changed = true;
                            }
                            Ok("Logged in. Runs fetch their tokens with this login until it runs out or is taken back.".to_string())
                        }
                        Ok(None) => Ok("Logged in for now, but the service gave nothing to fetch new tokens with, so runs will ask to log in again after Ographis is closed. Ask for the scope offline_access, or what the service calls it.".to_string()),
                        Err(e) => Err(e),
                    },
                ));
                self.api_login = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
        }
        let modal = egui::Modal::new(egui::Id::new("gb-settings-window")).show(ctx, |ui| {
            // Wide enough for the widest tab, the form of a database connection, so that the
            // window keeps its size when another tab is chosen.
            ui.set_width(840.0);
            ui.label(RichText::new("Settings").font(theme::strong(17.0)).color(pal.ink));
            ui.label(
                RichText::new(
                    "Kept for you on this computer, for all models, in settings.json in your folder for settings, with the passwords and keys in the Credential Manager of Windows. The command line og reads them too.",
                )
                .color(pal.muted),
            );
            ui.add_space(8.0);
            // A fixed height: the lines between the parts reach as far down as there is room,
            // which would otherwise make the window grow with every frame.
            let size = egui::vec2(ui.available_width(), 380.0);
            ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Min), |ui| {
                ui.set_min_size(size);
                // The tabs, down the left side.
                ui.vertical(|ui| {
                    ui.set_width(180.0);
                    for (tab, label) in TABS {
                        if ui.selectable_label(self.tab == *tab, *label).clicked() {
                            self.tab = *tab;
                        }
                    }
                });
                ui.separator();
                // Every tab in the same room, scrolled when it holds more, so that the window
                // keeps its size and place when another tab is chosen.
                let room = egui::vec2(ui.available_width(), size.y);
                ui.allocate_ui_with_layout(room, Layout::top_down(Align::Min), |ui| {
                    ui.set_min_size(room);
                    ui.set_max_size(room);
                    // Scrolled both ways: should a tab ever be wider than the room, as with
                    // larger text, it scrolls instead of making the window wider.
                    egui::ScrollArea::both().id_salt(("settings-tab", self.tab as u8)).auto_shrink([false, false]).max_height(room.y).max_width(room.x).show(ui, |ui| {
                        ui.set_width(room.x - 14.0);
                        match self.tab {
                            Tab::Connections => changed |= self.connections(ui, pal, settings, backend),
                            Tab::Apis => changed |= self.apis(ui, pal, settings, backend),
                            Tab::Maps => changed |= self.maps(ui, pal, settings),
                            Tab::General => changed |= self.general(ui, pal, settings),
                        }
                    });
                });
            });
            ui.add_space(8.0);
            ui.separator();
            if let Some(e) = &self.save_error {
                ui.label(RichText::new(e).color(pal.err));
            }
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Close").clicked() {
                        close = true;
                    }
                });
            });
        });
        if modal.should_close() {
            close = true;
        }
        (close, changed)
    }

    fn general(&mut self, ui: &mut egui::Ui, pal: &Palette, settings: &mut Settings) -> bool {
        let mut changed = false;
        ui.label(RichText::new("General").font(theme::strong(14.0)).color(pal.ink));
        ui.add_space(6.0);
        let mut on = suggestions(settings);
        if ui
            .checkbox(&mut on, "Suggest attributes and functions while an expression is written")
            .on_hover_text("Tab or Enter takes the suggestion, Escape closes the list")
            .changed()
        {
            settings.other.insert("suggestions".into(), serde_json::json!(on));
            changed = true;
        }
        let mut always = hints_always(settings);
        if ui
            .checkbox(&mut always, "Show the help under every setting in a form")
            .on_hover_text("Otherwise it is shown when the pointer rests on a setting, and the forms are shorter")
            .changed()
        {
            settings.other.insert("hints_always".into(), serde_json::json!(always));
            changed = true;
        }
        ui.add_space(8.0);
        // Where Open and Save as begin, and where a model not yet saved reads and writes.
        ui.horizontal(|ui| {
            ui.label(RichText::new("Start folder").color(pal.muted))
                .on_hover_text("Where Open and Save as begin, and where a model that is not saved yet reads and writes its files. Without one: the folder of the model last used");
            let shown = settings.other.get("start_folder").and_then(|v| v.as_str()).map(str::to_string);
            match &shown {
                Some(f) => {
                    let there = std::path::Path::new(f).is_dir();
                    ui.label(RichText::new(f).font(theme::mono(12.0)).color(if there { pal.ink } else { pal.warn }))
                        .on_hover_text(if there { "The start folder" } else { "This folder is not there, so the folder of the model last used is taken" });
                }
                None => {
                    ui.label(RichText::new("the folder of the model last used").small().color(pal.muted));
                }
            }
            if ui.button("Choose…").clicked() {
                let mut dialog = rfd::FileDialog::new();
                if let Some(f) = start_folder(settings) {
                    dialog = dialog.set_directory(f);
                }
                if let Some(d) = dialog.pick_folder() {
                    settings.other.insert("start_folder".into(), serde_json::json!(d.to_string_lossy()));
                    changed = true;
                }
            }
            if shown.is_some() && ui.button("Clear").on_hover_text("Begin in the folder of the model last used").clicked() {
                settings.other.remove("start_folder");
                changed = true;
            }
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("A trial run reads at most").color(pal.muted));
            let mut n = trial_features(settings);
            if ui.add(egui::DragValue::new(&mut n).range(1..=10_000_000).speed(10.0)).changed() {
                settings.other.insert("trial_features".into(), serde_json::json!(n));
                changed = true;
            }
            ui.label(RichText::new("features of every input").color(pal.muted));
        });
        ui.label(RichText::new("Model → Trial run, or Ctrl+Shift+F5, to try a model out quickly on large data.").small().color(pal.muted));
        ui.add_space(10.0);
        let mut on = notify(settings).is_some();
        ui.horizontal(|ui| {
            if ui
                .checkbox(&mut on, "Tell me when a run that took longer than")
                .on_hover_text("A notice from Windows, and the button of the program in the taskbar flashes, so that you can do something else meanwhile")
                .changed()
            {
                settings.other.insert("notify".into(), serde_json::json!(on));
                changed = true;
            }
            let mut secs = settings.other.get("notify_after").and_then(|v| v.as_f64()).unwrap_or(30.0);
            if ui.add_enabled(on, egui::DragValue::new(&mut secs).range(0.0..=86_400.0).speed(1.0)).changed() {
                settings.other.insert("notify_after".into(), serde_json::json!(secs));
                changed = true;
            }
            ui.label(RichText::new("seconds has finished").color(pal.muted));
        });
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("The map under the canvas starts with").color(pal.muted));
            let now = default_background(settings);
            let label = |v: &str| match v {
                "none" => "No background".to_string(),
                "osm" => "OpenStreetMap".to_string(),
                "openfreemap" => "OpenFreeMap".to_string(),
                other => other.to_string(),
            };
            let mut choices: Vec<String> = vec!["osm".into(), "openfreemap".into(), "none".into()];
            choices.extend(settings.maps.iter().map(|m| m.name.clone()));
            let mut chosen = now.clone();
            egui::ComboBox::from_id_salt("default-background").selected_text(label(&now)).show_ui(ui, |ui| {
                for c in &choices {
                    ui.selectable_value(&mut chosen, c.clone(), label(c));
                }
            });
            if chosen != now {
                settings.other.insert("default_background".into(), serde_json::json!(chosen));
                changed = true;
            }
        });
        ui.label(
            RichText::new("Maps of your own are added under Background maps. The map can be changed for the moment under the canvas.").small().color(pal.muted),
        );
        ui.add_space(10.0);
        ui.label(RichText::new("Look").font(theme::strong(13.0)).color(pal.ink));
        ui.horizontal(|ui| {
            ui.label(RichText::new("Theme").color(pal.muted));
            let now = theme_choice(settings).to_string();
            let mut chosen = now.clone();
            let name = |k: &str| THEMES.iter().find(|t| t.0 == k).map_or("Light", |t| t.1);
            egui::ComboBox::from_id_salt("theme").selected_text(name(&now)).show_ui(ui, |ui| {
                for (k, label) in THEMES {
                    ui.selectable_value(&mut chosen, k.to_string(), *label);
                }
            });
            if chosen != now {
                settings.other.insert("theme".into(), serde_json::json!(chosen));
                changed = true;
            }
        });
        ui.label(RichText::new("Light from the start. As the system follows the light or dark mode of Windows.").small().color(pal.muted));
        ui.add_space(10.0);
        ui.label(RichText::new("Accessibility").font(theme::strong(13.0)).color(pal.ink));
        let mut calm = reduce_motion(settings);
        if ui
            .checkbox(&mut calm, "Reduce motion")
            .on_hover_text("No moving dots on the wires while a model runs, and the view jumps instead of gliding")
            .changed()
        {
            settings.other.insert("reduce_motion".into(), serde_json::json!(calm));
            changed = true;
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new("Size of everything").color(pal.muted));
            let mut pct = (ui_scale(settings) * 100.0).round() as i32;
            if ui.add(egui::DragValue::new(&mut pct).range(50..=300).speed(1.0).suffix(" %")).changed() {
                settings.other.insert("ui_scale".into(), serde_json::json!(pct as f64 / 100.0));
                changed = true;
            }
            ui.label(RichText::new("Ctrl and + or −, Ctrl+0 back to 100 %").small().color(pal.muted));
        });
        ui.add_space(10.0);
        ui.label(RichText::new("To another computer").font(theme::strong(13.0)).color(pal.ink));
        ui.label(
            RichText::new("The connections, the background maps and these settings in a file, for a colleague or another computer. Passwords, keys and secrets stay here.")
                .small()
                .color(pal.muted),
        );
        ui.horizontal(|ui| {
            if ui.button("Export settings…").on_hover_text("Writes them to a file, without any password, key or secret").clicked() {
                if let Some(file) = rfd::FileDialog::new().add_filter("Settings of Ographis", &["json"]).set_file_name("ographis-settings.json").save_file() {
                    self.moved = Some(export_settings(settings, &file));
                }
            }
            if ui.button("Import settings…").on_hover_text("Adds the connections and maps of a file; those with the same name are put in their place").clicked()
            {
                if let Some(file) = rfd::FileDialog::new().add_filter("Settings of Ographis", &["json"]).pick_file() {
                    let got = import_settings(settings, &file);
                    changed |= got.is_ok();
                    // What came in is shown under its tab.
                    self.selected = self.selected.or((!settings.connections.is_empty()).then_some(0));
                    self.api = self.api.or((!settings.apis.is_empty()).then_some(0));
                    self.map = self.map.or((!settings.maps.is_empty()).then_some(0));
                    self.moved = Some(got);
                }
            }
        });
        match &self.moved {
            Some(Ok(t)) => {
                ui.label(RichText::new(t).color(pal.ok));
            }
            Some(Err(e)) => {
                ui.label(RichText::new(e).color(pal.err));
            }
            None => {}
        }
        changed
    }

    fn maps(&mut self, ui: &mut egui::Ui, pal: &Palette, settings: &mut Settings) -> bool {
        use og_engine::settings::BackgroundMap;
        let mut changed = false;
        ui.label(RichText::new("Background maps").font(theme::strong(14.0)).color(pal.ink));
        ui.label(
            RichText::new("Maps of your own to choose under the map, besides OpenStreetMap and OpenFreeMap: tiles, WMS or WMTS in Web Mercator (EPSG:3857). A password or a key is kept in the Credential Manager.")
                .color(pal.muted),
        );
        ui.add_space(6.0);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(200.0);
                egui::ScrollArea::vertical().id_salt("maps").max_height(260.0).auto_shrink([false, true]).show(ui, |ui| {
                    for (i, m) in settings.maps.iter().enumerate() {
                        let name = if m.name.trim().is_empty() { "(no name)".to_string() } else { m.name.clone() };
                        if ui.selectable_label(self.map == Some(i), name).clicked() {
                            self.map = Some(i);
                        }
                    }
                    if settings.maps.is_empty() {
                        ui.label(RichText::new("No background maps yet.").color(pal.muted));
                    }
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.button("New background map").clicked() {
                        let mut n = settings.maps.len() + 1;
                        while settings.maps.iter().any(|m| m.name == format!("Map {}", n)) {
                            n += 1;
                        }
                        settings.maps.push(BackgroundMap { name: format!("Map {}", n), kind: "wms".into(), format: "image/png".into(), ..Default::default() });
                        self.map = Some(settings.maps.len() - 1);
                        changed = true;
                    }
                    let sel = self.map.filter(|i| *i < settings.maps.len());
                    if ui.add_enabled(sel.is_some(), egui::Button::new("Remove")).clicked() {
                        if let Some(i) = sel {
                            settings.maps.remove(i);
                            self.map = if settings.maps.is_empty() { None } else { Some(i.min(settings.maps.len() - 1)) };
                            changed = true;
                        }
                    }
                });
            });
            ui.separator();
            let Some(i) = self.map.filter(|i| *i < settings.maps.len()) else {
                ui.label(RichText::new("Click New background map to add one.").color(pal.muted));
                return;
            };
            ui.vertical(|ui| {
                let m = &mut settings.maps[i];
                let mut picked = false;
                egui::Grid::new("map-form").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                    let mut row = |ui: &mut egui::Ui, label: &str, v: &mut String, secret: bool, hint: &str, id: &str| {
                        ui.label(RichText::new(label).color(pal.muted));
                        changed |= ui.add(TextEdit::singleline(v).id_salt((id, i)).password(secret).desired_width(300.0).hint_text(hint)).changed();
                        ui.end_row();
                    };
                    row(ui, "Name", &mut m.name, false, "such as Ortofoto", "map-name");
                    ui.label(RichText::new("Kind").color(pal.muted));
                    let shown = MAP_KINDS.iter().find(|k| k.0 == m.kind).map_or("Choose", |k| k.1);
                    let before = m.kind.clone();
                    egui::ComboBox::from_id_salt(("map-kind", i)).selected_text(shown).width(300.0).show_ui(ui, |ui| {
                        for (k, label) in MAP_KINDS {
                            ui.selectable_value(&mut m.kind, k.to_string(), *label);
                        }
                    });
                    picked |= before != m.kind;
                    ui.end_row();
                    match m.kind.as_str() {
                        "wms" => {
                            row(ui, "Address", &mut m.url, false, "https://…/wms", "map-url");
                            row(ui, "Layers", &mut m.layers, false, "separated by commas", "map-layers");
                            row(ui, "Style", &mut m.style, false, "empty: the default", "map-style");
                            row(ui, "Format", &mut m.format, false, "image/png", "map-format");
                        }
                        "wmts" => {
                            row(ui, "Address", &mut m.url, false, "https://…/wmts, or a REST address with {TileMatrix}/{TileRow}/{TileCol}", "map-url");
                            row(ui, "Layer", &mut m.layers, false, "", "map-layers");
                            row(ui, "Style", &mut m.style, false, "default", "map-style");
                            row(ui, "Tile matrix set", &mut m.matrix_set, false, "in Web Mercator, such as GoogleMapsCompatible or 3857", "map-set");
                            row(ui, "Tile matrix", &mut m.matrix, false, "{z}, or such as EPSG:3857:{z}", "map-matrix");
                            row(ui, "Format", &mut m.format, false, "image/png", "map-format");
                        }
                        "vector" => row(ui, "Address", &mut m.url, false, "of its TileJSON, or https://…/{z}/{x}/{y}.pbf", "map-url"),
                        _ => row(ui, "Address", &mut m.url, false, "https://…/{z}/{x}/{y}.png", "map-url"),
                    }
                    ui.label(RichText::new("Login").color(pal.muted));
                    let shown = MAP_LOGINS.iter().find(|k| k.0 == m.auth).map_or("None", |k| k.1);
                    let before = m.auth.clone();
                    egui::ComboBox::from_id_salt(("map-auth", i)).selected_text(shown).width(300.0).show_ui(ui, |ui| {
                        for (k, label) in MAP_LOGINS {
                            ui.selectable_value(&mut m.auth, k.to_string(), *label);
                        }
                    });
                    picked |= before != m.auth;
                    ui.end_row();
                    match m.auth.as_str() {
                        "basic" => {
                            row(ui, "User", &mut m.user, false, "", "map-user");
                            row(ui, "Password", &mut m.secret, true, "", "map-secret");
                        }
                        "key_query" => {
                            row(ui, "Parameter", &mut m.param, false, "key", "map-param");
                            row(ui, "Key", &mut m.secret, true, "", "map-secret");
                        }
                        "key_header" => {
                            row(ui, "Header", &mut m.param, false, "X-Api-Key", "map-param");
                            row(ui, "Key", &mut m.secret, true, "", "map-secret");
                        }
                        _ => {}
                    }
                    row(ui, "Attribution", &mut m.attribution, false, "such as © Lantmäteriet", "map-attribution");
                });
                changed |= picked;
                ui.label(RichText::new("Choose it under the map, where OpenStreetMap is chosen.").small().color(pal.muted));
                if m.name.trim().is_empty() || m.url.trim().is_empty() {
                    ui.label(RichText::new("Give the map a name and an address.").small().color(pal.warn));
                }
            });
        });
        changed
    }

    fn apis(&mut self, ui: &mut egui::Ui, pal: &Palette, settings: &mut Settings, backend: &Arc<og_gdal::GdalBackend>) -> bool {
        use og_engine::web::{ApiConnection, AUTH_KINDS};
        let mut changed = false;
        ui.label(RichText::new("API connections").font(theme::strong(14.0)).color(pal.ink));
        ui.label(
            RichText::new(
                "Keys, users and OAuth2 clients for web services. HTTP request and Input name one of these, so the key stays here and out of the model. Where the key goes in an address or a body, write {{key}}.",
            )
            .color(pal.muted),
        );
        ui.add_space(6.0);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(200.0);
                egui::ScrollArea::vertical().id_salt("apis").max_height(260.0).auto_shrink([false, true]).show(ui, |ui| {
                    for (i, c) in settings.apis.iter().enumerate() {
                        let name = if c.name.trim().is_empty() { "(no name)".to_string() } else { c.name.clone() };
                        if ui.selectable_label(self.api == Some(i), name).clicked() {
                            self.api = Some(i);
                        }
                    }
                    if settings.apis.is_empty() {
                        ui.label(RichText::new("No API connections yet.").color(pal.muted));
                    }
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.button("New API connection").clicked() {
                        let mut n = settings.apis.len() + 1;
                        while settings.apis.iter().any(|c| c.name == format!("API {}", n)) {
                            n += 1;
                        }
                        settings.apis.push(ApiConnection { name: format!("API {}", n), auth: "key_header".into(), ..Default::default() });
                        self.api = Some(settings.apis.len() - 1);
                        changed = true;
                    }
                    let sel = self.api.filter(|i| *i < settings.apis.len());
                    if ui.add_enabled(sel.is_some(), egui::Button::new("Remove")).clicked() {
                        if let Some(i) = sel {
                            settings.apis.remove(i);
                            self.api = if settings.apis.is_empty() { None } else { Some(i.min(settings.apis.len() - 1)) };
                            changed = true;
                        }
                    }
                });
            });
            ui.separator();
            let Some(i) = self.api.filter(|i| *i < settings.apis.len()) else {
                ui.label(RichText::new("Click New API connection to add one.").color(pal.muted));
                return;
            };
            ui.vertical(|ui| {
                let c = &mut settings.apis[i];
                // Changes in the rows of their own, beside those of row().
                let more = std::cell::Cell::new(false);
                let kind_changed = egui::Grid::new("api-form").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                    let mut row = |ui: &mut egui::Ui, label: &str, v: &mut String, secret: bool, hint: &str, id: &str| {
                        ui.label(RichText::new(label).color(pal.muted));
                        changed |= ui.add(TextEdit::singleline(v).id_salt((id, i)).password(secret).desired_width(260.0).hint_text(hint)).changed();
                        ui.end_row();
                    };
                    row(ui, "Name", &mut c.name, false, "such as Trafikverket", "api-name");
                    ui.label(RichText::new("Kind").color(pal.muted));
                    let shown = AUTH_KINDS.iter().find(|k| k.0 == c.auth).map_or("Choose", |k| k.1);
                    let before = c.auth.clone();
                    egui::ComboBox::from_id_salt(("api-kind", i)).selected_text(shown).width(300.0).show_ui(ui, |ui| {
                        for (k, label) in AUTH_KINDS {
                            ui.selectable_value(&mut c.auth, k.to_string(), *label);
                        }
                    });
                    let kind_changed = before != c.auth;
                    let mut key_read = false;
                    ui.end_row();
                    match c.auth.as_str() {
                        "key_header" => {
                            row(ui, "Header", &mut c.param, false, "X-Api-Key", "api-param");
                            row(ui, "Key", &mut c.secret, true, "", "api-secret");
                        }
                        "key_query" => {
                            row(ui, "Parameter", &mut c.param, false, "key", "api-param");
                            row(ui, "Key", &mut c.secret, true, "", "api-secret");
                        }
                        "basic" => {
                            row(ui, "User", &mut c.user, false, "", "api-user");
                            row(ui, "Password", &mut c.secret, true, "", "api-secret");
                        }
                        "oauth2" => {
                            row(ui, "Token address", &mut c.token_url, false, "https://…/token", "api-token");
                            row(ui, "Client id", &mut c.user, false, "", "api-user");
                            row(ui, "Client secret", &mut c.secret, true, "", "api-secret");
                            row(ui, "Scope", &mut c.scope, false, "if the service asks for one", "api-scope");
                        }
                        "oauth2_browser" => {
                            ui.label(RichText::new("Service").color(pal.muted));
                            let known = og_engine::web::LOGIN_SERVICES.iter().find(|s| s.1 == c.authorize_url.trim()).map_or("My own", |s| s.0);
                            egui::ComboBox::from_id_salt(("api-service", i)).selected_text(known).width(300.0).show_ui(ui, |ui| {
                                for (name, authorize, token, scope) in og_engine::web::LOGIN_SERVICES {
                                    if ui.selectable_label(known == *name, *name).clicked() {
                                        c.authorize_url = authorize.to_string();
                                        c.token_url = token.to_string();
                                        if c.scope.trim().is_empty() {
                                            c.scope = scope.to_string();
                                        }
                                        more.set(true);
                                    }
                                }
                            });
                            ui.end_row();
                            row(ui, "Login address", &mut c.authorize_url, false, "https://…/authorize", "api-authorize");
                            row(ui, "Token address", &mut c.token_url, false, "https://…/token", "api-token");
                            row(ui, "Client id", &mut c.user, false, "from registering Ographis with the service", "api-user");
                            row(ui, "Client secret", &mut c.secret, true, "only if the service gave one", "api-secret");
                            row(ui, "Scope", &mut c.scope, false, "if the service asks for one", "api-scope");
                            ui.label(RichText::new("Logged in").color(pal.muted));
                            ui.label(if c.refresh.trim().is_empty() { RichText::new("Not yet").color(pal.warn) } else { RichText::new("Yes").color(pal.ok) });
                            ui.end_row();
                        }
                        "google" => {
                            // The key file Google gives for a service account, read whole.
                            ui.label(RichText::new("Key").color(pal.muted));
                            ui.horizontal(|ui| {
                                if ui.button("Read key file…").on_hover_text("The JSON file Google gives when a key is made for the service account").clicked()
                                {
                                    if let Some(f) = rfd::FileDialog::new().add_filter("Key of a service account", &["json"]).pick_file() {
                                        if let Ok(text) = std::fs::read_to_string(&f) {
                                            c.secret = text;
                                            key_read = true;
                                        }
                                    }
                                }
                                let email = serde_json::from_str::<serde_json::Value>(c.secret.trim())
                                    .ok()
                                    .and_then(|v| v["client_email"].as_str().map(str::to_string));
                                match email {
                                    Some(e) => ui.label(RichText::new(e).small()).on_hover_text("Share the sheets with this address"),
                                    None if c.secret.trim().is_empty() => ui.label(RichText::new("No key yet").small().color(pal.muted)),
                                    None => ui.label(RichText::new("This is not the key file of a service account").small().color(pal.warn)),
                                };
                            });
                            ui.end_row();
                            row(ui, "Scope", &mut c.scope, false, "empty: Google Sheets", "api-scope");
                        }
                        _ => row(ui, "Key", &mut c.secret, true, "", "api-secret"),
                    }
                    // A client certificate, for services that ask for one, with any kind.
                    ui.label(RichText::new("Client certificate").color(pal.muted));
                    ui.horizontal(|ui| {
                        let typed = ui
                            .add(
                                TextEdit::singleline(&mut c.certificate)
                                    .id_salt(("api-cert", i))
                                    .desired_width(200.0)
                                    .hint_text("only if the service asks for one"),
                            )
                            .on_hover_text(
                                "For services that want a certificate of the client (mTLS): a .pem with the certificate and its key, or a .pfx or .p12",
                            )
                            .changed();
                        if typed {
                            more.set(true);
                        }
                        if ui.button("File…").clicked() {
                            if let Some(f) = rfd::FileDialog::new().add_filter("Certificate", &["pfx", "p12", "pem"]).pick_file() {
                                c.certificate = f.to_string_lossy().into_owned();
                                more.set(true);
                            }
                        }
                    });
                    ui.end_row();
                    let pfx = c.certificate.trim().to_lowercase();
                    if pfx.ends_with(".pfx") || pfx.ends_with(".p12") {
                        row(ui, "Its password", &mut c.certificate_password, true, "", "api-cert-password");
                    }
                    row(ui, "Only for addresses", &mut c.base_url, false, "such as https://api.trafikinfo.trafikverket.se/", "api-base");
                    row(ui, "Test address", &mut c.test_url, false, "an address that answers when the key is right", "api-test");
                    kind_changed || key_read
                });
                changed |= kind_changed.inner || more.get();
                ui.label(RichText::new("With an address, the key is only ever sent to addresses that begin with it.").small().color(pal.muted));
                if c.name.trim().is_empty() {
                    ui.label(RichText::new("Give the connection a name, which models use.").small().color(pal.warn));
                }
                ui.add_space(6.0);
                let c = c.clone();
                ui.horizontal(|ui| {
                    let tip = match c.auth.as_str() {
                        "oauth2" | "oauth2_browser" | "google" => "Fetches a new token, and asks the test address, or else the address the connection is for",
                        _ => "Asks the test address, or else the address the connection is for, with the key",
                    };
                    if c.auth == "oauth2_browser"
                        && ui
                            .add_enabled(!self.busy(), egui::Button::new("Log in in the browser"))
                            .on_hover_text(
                                "Opens the login of the service in the browser; afterwards the browser comes back to Ographis, which keeps the login",
                            )
                            .clicked()
                    {
                        let (tx, rx) = channel();
                        let (conn, backend, ctx) = (c.clone(), backend.clone(), ui.ctx().clone());
                        std::thread::spawn(move || {
                            let open = |url: &str| -> Result<(), String> {
                                ctx.open_url(egui::OpenUrl::new_tab(url));
                                ctx.request_repaint();
                                Ok(())
                            };
                            let got = og_engine::web::login_in_browser(&*backend as &dyn Backend, &conn, &open, std::time::Duration::from_secs(300));
                            let _ = tx.send(got.map_err(|e| e.0));
                            ctx.request_repaint();
                        });
                        self.api_login = Some((i, rx));
                        self.api_tested = None;
                    }
                    if ui.add_enabled(!self.busy(), egui::Button::new("Test the connection")).on_hover_text(tip).clicked() {
                        self.test_api(i, &c, backend.clone());
                    }
                    if self.api_testing.as_ref().is_some_and(|t| t.0 == i) {
                        ui.spinner();
                    }
                    if self.api_login.as_ref().is_some_and(|t| t.0 == i) {
                        ui.spinner();
                        ui.label(RichText::new("Waiting for the login in the browser…").small().color(pal.muted));
                    }
                });
                if let Some((k, answer)) = &self.api_tested {
                    if *k == i {
                        match answer {
                            Ok(t) => ui.label(RichText::new(t).color(pal.ok)),
                            Err(e) => ui.label(RichText::new(e).color(pal.err)),
                        };
                    }
                }
            });
        });
        if changed {
            self.api_tested = None;
        }
        changed
    }

    fn connections(&mut self, ui: &mut egui::Ui, pal: &Palette, settings: &mut Settings, backend: &Arc<og_gdal::GdalBackend>) -> bool {
        let mut changed = false;
        ui.label(RichText::new("Database connections").font(theme::strong(14.0)).color(pal.ink));
        ui.label(RichText::new("Inputs and outputs that read or write PostGIS name one of these. The model keeps the name only, so the server, the user and the password stay here.").color(pal.muted));
        ui.add_space(6.0);
        ui.horizontal_top(|ui| {
            // The list of connections, with buttons under it.
            ui.vertical(|ui| {
                ui.set_width(200.0);
                egui::ScrollArea::vertical().id_salt("connections").max_height(260.0).auto_shrink([false, true]).show(ui, |ui| {
                    for (i, c) in settings.connections.iter().enumerate() {
                        let name = if c.name.trim().is_empty() { "(no name)".to_string() } else { c.name.clone() };
                        if ui.selectable_label(self.selected == Some(i), name).clicked() {
                            self.selected = Some(i);
                        }
                    }
                    if settings.connections.is_empty() {
                        ui.label(RichText::new("No connections yet.").color(pal.muted));
                    }
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.button("New connection").clicked() {
                        let mut n = settings.connections.len() + 1;
                        while settings.connection(&format!("Connection {}", n)).is_some() {
                            n += 1;
                        }
                        settings.connections.push(Connection {
                            name: format!("Connection {}", n),
                            kind: "postgis".into(),
                            host: "localhost".into(),
                            port: "5432".into(),
                            ..Default::default()
                        });
                        self.selected = Some(settings.connections.len() - 1);
                        changed = true;
                    }
                    let sel = self.selected.filter(|i| *i < settings.connections.len());
                    if ui.add_enabled(sel.is_some(), egui::Button::new("Copy")).clicked() {
                        if let Some(i) = sel {
                            let mut c = settings.connections[i].clone();
                            let taken: Vec<String> = settings.connections.iter().map(|c| c.name.clone()).collect();
                            c.name = crate::graph::copy_name(&c.name, &taken);
                            settings.connections.insert(i + 1, c);
                            self.selected = Some(i + 1);
                            changed = true;
                        }
                    }
                    if ui.add_enabled(sel.is_some(), egui::Button::new("Remove")).clicked() {
                        if let Some(i) = sel {
                            settings.connections.remove(i);
                            self.selected = if settings.connections.is_empty() { None } else { Some(i.min(settings.connections.len() - 1)) };
                            self.tested = None;
                            changed = true;
                        }
                    }
                });
            });
            ui.separator();
            // The chosen connection.
            let Some(i) = self.selected.filter(|i| *i < settings.connections.len()) else {
                ui.label(RichText::new("Click New connection to add one.").color(pal.muted));
                return;
            };
            ui.vertical(|ui| {
                let names: Vec<String> = settings.connections.iter().enumerate().filter(|(k, _)| *k != i).map(|(_, c)| c.name.trim().to_lowercase()).collect();
                let c = &mut settings.connections[i];
                let mut switched = false;
                egui::Grid::new("connection-form").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                    let mut row = |ui: &mut egui::Ui, label: &str, v: &mut String, secret: bool, hint: &str, id: &str| {
                        ui.label(RichText::new(label).color(pal.muted));
                        changed |= ui.add(TextEdit::singleline(v).id_salt((id, i)).password(secret).desired_width(280.0).hint_text(hint)).changed();
                        ui.end_row();
                    };
                    row(ui, "Name", &mut c.name, false, "such as VGR prod", "name");
                    ui.label(RichText::new("Kind").color(pal.muted));
                    let shown = if c.kind == "mssql" { "SQL Server" } else { "PostGIS (PostgreSQL)" };
                    egui::ComboBox::from_id_salt(("db-kind", i)).selected_text(shown).width(280.0).show_ui(ui, |ui| {
                        for (k, label) in [("postgis", "PostGIS (PostgreSQL)"), ("mssql", "SQL Server")] {
                            if ui.selectable_label(c.kind == k, label).clicked() && c.kind != k {
                                // The usual port of the one goes with it.
                                if c.port.trim().is_empty() || c.port.trim() == "5432" || c.port.trim() == "1433" {
                                    c.port = if k == "mssql" { "1433".into() } else { "5432".into() };
                                }
                                c.kind = k.to_string();
                                switched = true;
                            }
                        }
                    });
                    ui.end_row();
                    let mssql = c.kind == "mssql";
                    row(ui, "Server", &mut c.host, false, if mssql { "such as sql01 or sql01\\GIS" } else { "localhost" }, "host");
                    row(ui, "Port", &mut c.port, false, if mssql { "1433" } else { "5432" }, "port");
                    row(ui, "Database", &mut c.database, false, "", "database");
                    row(ui, "User", &mut c.user, false, if mssql { "empty: your Windows login" } else { "" }, "user");
                    row(ui, "Password", &mut c.password, true, "", "password");
                });
                changed |= switched;
                if c.name.trim().is_empty() {
                    ui.label(RichText::new("Give the connection a name, which models use.").small().color(pal.warn));
                } else if names.contains(&c.name.trim().to_lowercase()) {
                    ui.label(RichText::new("Another connection has this name. Models will get the first one.").small().color(pal.warn));
                }
                ui.label(
                    RichText::new("Renaming a connection does not change the models that use it; they name the connection by its old name.")
                        .small()
                        .color(pal.muted),
                );
                ui.add_space(6.0);
                let c = c.clone();
                ui.horizontal(|ui| {
                    if ui.add_enabled(!self.busy() && !c.database.trim().is_empty(), egui::Button::new("Test connection")).clicked() {
                        self.test(i, &c, backend.clone());
                    }
                    if self.testing.as_ref().is_some_and(|t| t.0 == i) {
                        ui.spinner();
                    }
                });
                if let Some((k, answer)) = &self.tested {
                    if *k == i {
                        match answer {
                            Ok(t) => ui.label(RichText::new(t).color(pal.ok)),
                            Err(e) => ui.label(RichText::new(e).color(pal.err)),
                        };
                    }
                }
            });
        });
        if changed {
            self.tested = None;
        }
        changed
    }
}
