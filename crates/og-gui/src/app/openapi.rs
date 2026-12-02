//! A call picked from the description of a web API (OpenAPI), to fill in HTTP request.

use super::*;
use og_engine::openapi::{Description, Operation};
use std::sync::mpsc::{channel, Receiver};

/// The window that reads a description and lists its calls.
pub struct ApiPick {
    pub node: NodeId,
    pub source: String,
    pub reading: Option<Receiver<std::result::Result<Description, String>>>,
    pub got: Option<Description>,
    pub error: Option<String>,
    pub filter: String,
}

impl App {
    /// Opens the window for the HTTP request `node`, with the address it was read from last.
    pub(super) fn pick_api_call(&mut self, node: NodeId) {
        let source = crate::settings::last_api_description(&self.settings);
        self.api_pick = Some(ApiPick { node, source, reading: None, got: None, error: None, filter: String::new() });
    }

    fn read_description(&mut self) {
        let base = self.base_dir();
        let backend = self.backend.clone();
        let Some(pick) = &mut self.api_pick else { return };
        let source = pick.source.trim().to_string();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let text = if source.starts_with("http://") || source.starts_with("https://") {
                match og_engine::io::Backend::http_get(
                    &*backend,
                    &source,
                    &[("Accept".into(), "application/json, application/yaml, text/yaml, */*".into())],
                    30,
                ) {
                    Ok(a) if a.status < 400 => Ok(a.body),
                    Ok(a) => Err(format!("The address answered {}.", a.status)),
                    Err(e) => Err(e.0),
                }
            } else {
                let p = std::path::Path::new(&source);
                let p = if p.is_absolute() { p.to_path_buf() } else { base.join(p) };
                std::fs::read_to_string(&p).map_err(|e| format!("Cannot read {}: {}", p.display(), e))
            };
            let _ = tx.send(text.and_then(|t| og_engine::openapi::parse(&t, &source).map_err(|e| e.0)));
        });
        pick.reading = Some(rx);
        pick.error = None;
        pick.got = None;
    }

    /// Fills in the HTTP request with the call.
    fn use_call(&mut self, node: NodeId, d: &Description, op: &Operation) {
        let Some(n) = self.snarl.get_node_mut(node) else { return };
        for (k, v) in og_engine::openapi::settings_for(d, op) {
            n.params.insert(k, serde_json::Value::String(v));
        }
        if n.name == "HTTP request" || n.name.is_empty() {
            let short = if op.summary.is_empty() { format!("{} {}", op.method, op.path) } else { op.summary.clone() };
            n.name = short.chars().take(40).collect();
        }
        let wanted: Vec<String> = op.params.iter().filter(|p| p.required && p.place != "header").map(|p| p.name.clone()).collect();
        self.changed(true);
        if wanted.is_empty() {
            self.say(format!("{} {} is filled in.", op.method, op.path));
        } else {
            self.say(format!("{} {} is filled in. The address takes {} from attributes of the same names.", op.method, op.path, wanted.join(", ")));
        }
    }

    pub(super) fn api_pick_window(&mut self, ctx: &egui::Context, pal: &Palette) {
        let Some(pick) = &mut self.api_pick else { return };
        if let Some(rx) = &pick.reading {
            match rx.try_recv() {
                Ok(Ok(d)) => {
                    pick.got = Some(d);
                    pick.reading = None;
                }
                Ok(Err(e)) => {
                    pick.error = Some(e);
                    pick.reading = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
                Err(_) => pick.reading = None,
            }
        }
        let (mut read, mut close, mut browse) = (false, false, false);
        let mut chosen: Option<Operation> = None;
        let modal = egui::Modal::new(egui::Id::new("api-pick")).show(ctx, |ui| {
            ui.set_width(820.0);
            ui.label(RichText::new("A call from an API description").font(theme::strong(18.0)).color(pal.ink));
            ui.label(
                RichText::new(
                    "The description of the API, as OpenAPI or Swagger writes it in JSON or YAML: its address, such as https://…/openapi.json, or a file.",
                )
                .small()
                .color(pal.muted),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let field = ui.add(egui::TextEdit::singleline(&mut pick.source).desired_width(560.0).hint_text("https://api.example.se/openapi.json"));
                if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    read = true;
                }
                browse = ui.button("File…").clicked();
                read |= ui.add_enabled(pick.reading.is_none() && !pick.source.trim().is_empty(), egui::Button::new("Read")).clicked();
            });
            if pick.reading.is_some() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Reading the description…");
                });
            }
            if let Some(e) = &pick.error {
                ui.colored_label(pal.err, e);
            }
            if let Some(d) = &pick.got {
                ui.add_space(6.0);
                let title = if d.title.is_empty() { "The API".to_string() } else { d.title.clone() };
                ui.label(RichText::new(format!("{} · {} calls · from {}", title, d.operations.len(), d.server)).strong());
                ui.add(egui::TextEdit::singleline(&mut pick.filter).hint_text("Find a call").desired_width(300.0));
                let f = pick.filter.to_lowercase();
                egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                    egui::Grid::new("api-calls").num_columns(4).striped(true).spacing([12.0, 4.0]).show(ui, |ui| {
                        for op in d.operations.iter().filter(|o| f.is_empty() || format!("{} {} {}", o.method, o.path, o.summary).to_lowercase().contains(&f)) {
                            ui.label(RichText::new(&op.method).font(theme::mono(11.5)).color(pal.accent));
                            ui.label(RichText::new(&op.path).font(theme::mono(11.5)));
                            let needs: Vec<&str> = op.params.iter().filter(|p| p.required).map(|p| p.name.as_str()).collect();
                            let text = if needs.is_empty() { op.summary.clone() } else { format!("{} · needs {}", op.summary, needs.join(", ")) };
                            ui.label(RichText::new(text).color(pal.muted));
                            if ui.button("Use").clicked() {
                                chosen = Some(op.clone());
                            }
                            ui.end_row();
                        }
                    });
                });
            }
            ui.add_space(8.0);
            if ui.button("Close").clicked() {
                close = true;
            }
        });
        if browse {
            if let Some(p) = rfd::FileDialog::new().set_directory(self.base_dir()).add_filter("API description", &["json", "yaml", "yml"]).pick_file() {
                if let Some(pick) = &mut self.api_pick {
                    pick.source = p.to_string_lossy().into_owned();
                }
                read = true;
            }
        }
        if read {
            if let Some(pick) = &self.api_pick {
                self.settings.other.insert("last_api_description".into(), serde_json::json!(pick.source.trim()));
                let _ = self.settings.save();
            }
            self.read_description();
        }
        if let Some(op) = chosen {
            if let Some(pick) = self.api_pick.take() {
                if let Some(d) = &pick.got {
                    self.use_call(pick.node, d, &op);
                }
            }
            return;
        }
        if close || modal.should_close() {
            self.api_pick = None;
        }
    }
}
