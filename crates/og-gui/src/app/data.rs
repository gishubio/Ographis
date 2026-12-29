//! Under the canvas: the log, and the table, map and statistics of the data in a port.

use super::*;

/// The side to side scrolling of the table: where it is, how much shows, how wide it is, and
/// where it is to go.
#[derive(Debug, Clone, Copy, Default)]
pub struct TableScroll {
    pub offset: f32,
    pub view: f32,
    pub content: f32,
    pub go: Option<f32>,
}

impl TableScroll {
    /// The farthest it scrolls.
    pub fn most(&self) -> f32 {
        (self.content - self.view).max(0.0)
    }

    /// Scrolls most of what shows to the side: left for a negative way, right for a positive.
    pub fn page(&mut self, way: f32) {
        let from = self.go.unwrap_or(self.offset);
        self.go = Some((from + way * (self.view * 0.8).max(60.0)).clamp(0.0, self.most()));
    }
}

impl App {
    pub(super) fn inspector(&mut self, ui: &mut Ui, pal: &Palette) {
        let (errors, warnings) = self.result.as_ref().map_or((0, 0), |r| (r.errors, r.warnings));
        egui::Frame::new().fill(pal.panel).inner_margin(egui::Margin::symmetric(10, 5)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.tab, Tab::Data, RichText::new("Data").font(theme::strong(13.5)));
                let log = if errors > 0 {
                    format!("Log · {} {}", errors, if errors == 1 { "error" } else { "errors" })
                } else if warnings > 0 {
                    format!("Log · {}", warnings)
                } else {
                    "Log".to_string()
                };
                let color = if errors > 0 {
                    pal.err
                } else if warnings > 0 {
                    pal.warn
                } else {
                    pal.ink
                };
                ui.selectable_value(&mut self.tab, Tab::Log, RichText::new(log).font(theme::strong(13.5)).color(color));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if errors > 0 && ui.button("Next error").on_hover_text("Goes to the next node with an error: F8. Shift+F8 goes back").clicked() {
                        self.go_to_error(true);
                    }
                    if self.tab == Tab::Log {
                        if let Some(r) = &self.result {
                            if ui.button("Copy log").clicked() {
                                let text: Vec<String> = r.log.iter().map(|l| format!("{} {}", level_tag(l.level), l.msg)).collect();
                                ui.ctx().copy_text(text.join("\n"));
                            }
                        }
                    }
                });
            });
        });
        match self.tab {
            Tab::Log => self.log_tab(ui, pal),
            Tab::Data => self.data_tab(ui, pal),
        }
    }

    pub(super) fn log_tab(&mut self, ui: &mut Ui, pal: &Palette) {
        let mut go = None;
        let mut area = ScrollArea::vertical().auto_shrink([false, false]);
        if let Some(y) = self.log_scroll.take() {
            area = area.vertical_scroll_offset(y);
        }
        let out = area.show(ui, |ui| {
            egui::Frame::new().inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
                let Some(r) = &self.result else {
                    ui.label(RichText::new("No run yet. Press Run or F5.").color(pal.muted));
                    return;
                };
                if self.live {
                    ui.label(RichText::new("Running. The log is filled in when the run has finished.").color(pal.muted));
                }
                // The whole log is one text, so that it can be marked all at once, with Ctrl+A
                // or with the mouse from end to end, and copied with Ctrl+C.
                let font = theme::mono(12.0);
                let mut job = egui::text::LayoutJob::default();
                job.wrap.max_width = ui.available_width();
                // Where each line begins in the text, in characters, to find the line clicked.
                let mut starts: Vec<usize> = Vec::with_capacity(r.log.len());
                let mut chars = 0usize;
                for (k, l) in r.log.iter().enumerate() {
                    let color = match l.level {
                        Level::Info => pal.muted,
                        Level::Warn => pal.warn,
                        Level::Error => pal.err,
                    };
                    starts.push(chars);
                    let tag = format!("{} ", level_tag(l.level));
                    let msg = if k + 1 < r.log.len() { format!("{}\n", l.msg) } else { l.msg.clone() };
                    chars += tag.chars().count() + msg.chars().count();
                    job.append(&tag, 0.0, egui::TextFormat::simple(font.clone(), color));
                    job.append(&msg, 0.0, egui::TextFormat::simple(font.clone(), if l.level == Level::Info { pal.ink } else { color }));
                }
                let galley = ui.fonts_mut(|f| f.layout_job(job));
                // A plain click on a line about a node still goes to it.
                let resp = ui.add(egui::Label::new(galley.clone()).selectable(true).sense(Sense::click()));
                if resp.clicked() {
                    if let Some(pos) = resp.interact_pointer_pos() {
                        let at: usize = galley.cursor_from_pos(pos - resp.rect.min).index.into();
                        let line = starts.partition_point(|s| *s <= at).saturating_sub(1);
                        go = r.log.get(line).and_then(|l| l.node.clone());
                    }
                }
            });
        });
        // Marking text past the top or the bottom scrolls the log along, faster the further.
        let rect = out.inner_rect;
        let (down, from, at) = ui.input(|i| (i.pointer.primary_down(), i.pointer.press_origin(), i.pointer.latest_pos()));
        if let (true, Some(from), Some(at)) = (down, from, at) {
            if rect.contains(from) {
                let past = if at.y < rect.top() {
                    at.y - rect.top()
                } else if at.y > rect.bottom() {
                    at.y - rect.bottom()
                } else {
                    0.0
                };
                if past != 0.0 {
                    let most = (out.content_size.y - rect.height()).max(0.0);
                    self.log_scroll = Some((out.state.offset.y + past.clamp(-60.0, 60.0) * 0.5).clamp(0.0, most));
                    ui.ctx().request_repaint();
                }
            }
        }
        if let Some(id) = go {
            self.show_node(&id);
        }
    }

    /// The order of the rows when the table is sorted by a column. Numbers sort as
    /// numbers, text without regard to case, and empty values come last either way.
    pub(super) fn row_order(&mut self, t: &Arc<Table>) -> Option<Arc<Vec<usize>>> {
        let by = self.sort.filter(|s| s.0 < t.fields.len())?;
        let table = Arc::as_ptr(t) as usize;
        if let Some(s) = self.sorted.as_ref().filter(|s| s.table == table && s.by == by) {
            return Some(s.order.clone());
        }
        let (column, descending) = by;
        let mut order: Vec<usize> = (0..t.len()).collect();
        order.sort_by(|a, b| {
            let (x, y) = (&t.features[*a].attrs[column], &t.features[*b].attrs[column]);
            match (x.is_null(), y.is_null()) {
                (true, true) => std::cmp::Ordering::Equal,
                (true, false) => std::cmp::Ordering::Greater,
                (false, true) => std::cmp::Ordering::Less,
                (false, false) if descending => og_engine::nodes::sort_cmp(y, x),
                (false, false) => og_engine::nodes::sort_cmp(x, y),
            }
        });
        let order = Arc::new(order);
        self.sorted = Some(Sorted { table, by, order: order.clone() });
        Some(order)
    }

    /// The rows a filter lets through, kept until the table or the filter changes. None when
    /// there is no filter, or when it cannot be read: then the error is kept to show.
    fn filter_rows(&mut self, t: &Arc<Table>, text: &str) -> Option<FilteredView> {
        if text.trim().is_empty() {
            self.filter_error = None;
            return None;
        }
        let key = (Arc::as_ptr(t) as usize, text.to_string());
        if let Some(f) = self.filtered.as_ref().filter(|f| f.key == key) {
            return Some(FilteredView { rows: f.rows.clone(), table: f.table.clone(), error: f.error.clone() });
        }
        match filter_table(t, text) {
            Ok(rows) => {
                let sub = Table { features: rows.iter().map(|i| t.features[*i].clone()).collect(), ..t.like() };
                let mut sub = sub;
                sub.fields = t.fields.clone();
                let f = Filtered { key, rows: Arc::new(rows), table: Arc::new(sub), error: None };
                let view = FilteredView { rows: f.rows.clone(), table: f.table.clone(), error: None };
                self.filtered = Some(f);
                self.filter_error = None;
                Some(view)
            }
            Err(e) => {
                self.filter_error = Some(e);
                None
            }
        }
    }

    pub(super) fn data_tab(&mut self, ui: &mut Ui, pal: &Palette) {
        let viewed = self.viewed();
        // Another node or port is another table, which starts in the order of its stream.
        let shown = (self.view.node.clone(), viewed.as_ref().map(|(ports, chosen)| ports[*chosen].0.clone()));
        if shown != self.sort_of {
            self.sort_of = shown;
            self.sort = None;
        }
        let node_name = self.view.node.as_deref().and_then(|id| self.snarl.nodes().find(|n| n.id == id)).map(|n| n.name.clone());
        let dynamic = self.view.node.as_deref().and_then(|id| self.snarl.nodes().find(|n| n.id == id)).and_then(|n| n.ty()).is_some_and(|t| t.ports.is_some());
        let status = self.view.node.as_deref().and_then(|id| self.result.as_ref().and_then(|r| r.nodes.get(id))).map(|r| (r.status, r.error.clone()));
        let was_let_go = self.view.node.as_deref().and_then(|id| self.result.as_ref().and_then(|r| r.nodes.get(id))).is_some_and(|r| !r.let_go.is_empty());
        // A large file that went through in chunks: how many came on each port in all.
        let chunked: HashMap<String, usize> =
            self.view.node.as_deref().and_then(|id| self.result.as_ref().and_then(|r| r.nodes.get(id))).map(|r| r.chunked.clone()).unwrap_or_default();
        let table = viewed.as_ref().map(|(ports, chosen)| ports[*chosen].1.clone());
        // A View shows all its streams together in the map and in 3D; the table is the chosen one.
        let is_view = self.view.node.as_deref().and_then(|id| self.snarl.nodes().find(|n| n.id == id)).is_some_and(|n| n.kind == "Viewer");
        // The streams of a View that are hidden from the map, as the View keeps them.
        let hidden: Vec<String> = match self.view.node.as_deref().and_then(|id| self.snarl.nodes().find(|n| n.id == id)) {
            Some(n) if is_view => og_gui_list(n.params.get("hidden")),
            _ => Vec::new(),
        };
        let mut hide_toggled: Option<String> = None;
        let together = match &viewed {
            Some((ports, chosen)) if is_view && ports.len() > 1 => {
                let shown: Vec<(String, Arc<Table>)> = ports.iter().filter(|p| !hidden.contains(&p.0)).cloned().collect();
                let chosen_shown = shown.iter().position(|p| p.0 == ports[*chosen].0);
                let keys: Vec<usize> = std::iter::once(chosen_shown.unwrap_or(usize::MAX))
                    .chain(shown.iter().map(|p| Arc::as_ptr(&p.1) as usize))
                    .chain(std::iter::once(shown.len()))
                    .collect();
                if shown.is_empty() {
                    None
                } else {
                    if self.together.as_ref().is_none_or(|t| t.keys != keys) {
                        let splat_of = |t: &Arc<Table>| self.splat_of(t);
                        let mut t = together(&shown, chosen_shown.unwrap_or(0), keys, Some(&*self.backend as &dyn Backend), &splat_of);
                        // A hidden chosen stream has nothing on the map to pick.
                        if chosen_shown.is_none() {
                            t.len = 0;
                        }
                        self.together = Some(t);
                    }
                    self.together.clone()
                }
            }
            _ => None,
        };
        let all_hidden = is_view && viewed.as_ref().is_some_and(|(p, _)| p.len() > 1 && p.iter().all(|x| hidden.contains(&x.0)));
        // The rows the filter above the table lets through, for this node and port.
        let filter_key = (self.view.node.clone().unwrap_or_default(), viewed.as_ref().map(|(p, c)| p[*c].0.clone()).unwrap_or_default());
        let filter_text = self.row_filter.get(&filter_key).cloned().unwrap_or_default();
        let filtered = table.as_ref().and_then(|t| self.filter_rows(t, &filter_text));

        egui::Frame::new().inner_margin(egui::Margin::symmetric(12, 6)).show(ui, |ui| {
            ui.horizontal(|ui| {
                match (&node_name, &viewed) {
                    (Some(name), Some((ports, chosen))) => {
                        ui.label(RichText::new(name).font(theme::strong(14.5)));
                        for (i, (port, t)) in ports.iter().enumerate() {
                            // In a View with several streams, each can be shown on the map or not.
                            if is_view && ports.len() > 1 {
                                let mut on = !hidden.contains(port);
                                if ui.checkbox(&mut on, "").on_hover_text("Show on the map and in 3D").changed() {
                                    hide_toggled = Some(port.clone());
                                }
                            }
                            // Ports named after values are quoted, so that "1" 6 is not read as 16.
                            let count = match (&filtered, i == *chosen) {
                                (Some(f), true) => format!("{} of {}", fmt_count(f.rows.len() as u64), fmt_count(t.len() as u64)),
                                _ => fmt_count(t.len() as u64),
                            };
                            let label = if dynamic && i + 1 < ports.len() { format!("\"{}\" {}", port, count) } else { format!("{} {}", port, count) };
                            let text = RichText::new(label).font(theme::mono(11.5));
                            if ui.selectable_label(i == *chosen, text).clicked() {
                                self.view.port = Some(port.clone());
                                self.view.feature = None;
                                self.view.more.clear();
                            }
                        }
                        let t = &ports[*chosen].1;
                        let kinds = geometry_kinds(t);
                        let system = if t.crs.is_none() && t.image.is_some() {
                            "no coordinates".to_string()
                        } else if t.crs.is_none() && t.features.iter().any(|f| f.geom.is_some()) {
                            "local coordinates, no coordinate system".to_string()
                        } else {
                            match t.crs.filter(|c| !og_engine::model::KNOWN_CRS.iter().any(|k| k.0 == *c)).and_then(|c| self.crs_list.iter().find(|e| e.code == c)) {
                                Some(e) => format!("{} (EPSG:{})", e.name, e.code),
                                None => crs_label(t.crs),
                            }
                        };
                        let mut meta = if kinds.is_empty() { system } else { format!("{} · {}", system, kinds) };
                        if let Some(total) = chunked.get(&ports[*chosen].0).filter(|n| **n > t.len()) {
                            meta.push_str(&format!(" · the first {} of {}, as the file went through in chunks", fmt_count(t.len() as u64), fmt_count(*total as u64)));
                        }
                        if let Some((every, total)) = self.cloud_totals.borrow().get(&(Arc::as_ptr(t) as usize)) {
                            meta.push_str(&format!(" · every {}th of {} points shown", every, fmt_count(*total as u64)));
                        }
                        ui.label(RichText::new(meta).font(theme::mono(12.0)).color(pal.muted));
                        ui.add_space(6.0);
                        if ui
                            .selectable_label(self.show_stats, "Statistics")
                            .on_hover_text("For each attribute: how many have a value, how many different values, the smallest and the largest, and for numbers the mean and the sum")
                            .clicked()
                        {
                            self.show_stats = !self.show_stats;
                        }
                    }
                    (Some(name), None) => {
                        ui.label(RichText::new(name).font(theme::strong(14.5)));
                        let msg = match &status {
                            Some((Status::Error, Some(e))) | Some((Status::Skipped, Some(e))) | Some((Status::Disabled, Some(e))) => e.clone(),
                            _ if self.result.is_none() => "Run the model to see data.".to_string(),
                            _ if was_let_go => {
                                "Memory ran short in the run, so what came out here was let go to make room. Run the node again to see it.".to_string()
                            }
                            _ => "This node has not run yet.".to_string(),
                        };
                        let color = if matches!(status, Some((Status::Error, _))) { pal.err } else { pal.muted };
                        // A long message is cut to the room beside the buttons of the map, and
                        // shown whole when pointed at and in the log, so that it does not push the
                        // panel wider than the window.
                        let controls = ui.ctx().data(|d| d.get_temp::<f32>(egui::Id::new("map-controls-width"))).unwrap_or(600.0);
                        let room = (ui.available_width() - controls - 16.0).max(120.0);
                        ui.scope(|ui| {
                            ui.set_max_width(room);
                            let shown = ui.add(egui::Label::new(RichText::new(&msg).color(color)).truncate().sense(egui::Sense::click())).on_hover_text(&msg);
                            // The message to paste elsewhere, with the node it is about.
                            shown.context_menu(|ui| {
                                if ui.button("Copy the message").clicked() {
                                    ui.ctx().copy_text(format!("{}: {}", name, msg));
                                    ui.close();
                                }
                            });
                        });
                    }
                    _ => {
                        let msg = if self.result.is_some() {
                            "Click a node or an output port to see its data."
                        } else {
                            "Run the model, then click a node to see its data."
                        };
                        ui.label(RichText::new(msg).color(pal.muted));
                    }
                }
                if self.map.maps != self.settings.maps {
                    self.map.maps = self.settings.maps.clone();
                }
                let want = crate::settings::default_background(&self.settings);
                if self.map.applied_default.as_deref() != Some(want.as_str()) {
                    self.map.osm = want != "none";
                    self.map.background =
                        (want != "none" && want != "osm").then(|| og_engine::basemap::built_in(&want).map(|b| b.name).unwrap_or_else(|| want.clone()));
                    self.map.applied_default = Some(want);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    self.map.controls(ui);
                    // How wide the buttons of the map are, for the room of a message beside them.
                    let wide = ui.min_rect().width();
                    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("map-controls-width"), wide));
                });
            });
        });
        ui.separator();

        let backend = self.backend.clone();
        let mut selected = self.view.feature;
        let mut more = std::mem::take(&mut self.view.more);
        let before_map = selected;
        // The tick boxes of a View: the hidden streams are kept in the View, with the model.
        if let Some(port) = hide_toggled {
            if let Some(id) = self.view.node.clone() {
                if let Some(n) = self.snarl.nodes_mut().find(|n| n.id == id) {
                    let mut list = og_gui_list(n.params.get("hidden"));
                    match list.iter().position(|p| *p == port) {
                        Some(i) => {
                            list.remove(i);
                        }
                        None => list.push(port),
                    }
                    n.params.insert("hidden".into(), serde_json::json!(list));
                    self.dirty = true;
                }
            }
        }
        // The map shows the rows the filter lets through, and picks among them.
        let shown_rows: Option<Arc<Vec<usize>>> = filtered.as_ref().filter(|_| together.is_none()).map(|f| f.rows.clone());
        let map_table = if all_hidden {
            None
        } else {
            together.as_ref().map(|t| t.table.clone()).or_else(|| filtered.as_ref().map(|f| f.table.clone())).or_else(|| table.clone())
        };
        // A series of rasters shows the picture of the picked row.
        let map_table = match (map_table, table.as_ref(), self.view.feature) {
            (Some(m), Some(t), Some(row)) if together.is_none() && t.series.is_some() => Some(self.series_view(&m, t, row)),
            (m, _, _) => m,
        };
        // While the rectangle of a download is chosen, a map to choose it on.
        let has_place = map_table.as_ref().is_some_and(|t| t.crs.is_some());
        let map_table = if has_place { map_table } else { self.area_table().or(map_table) };
        let to_map = |i: usize| -> Option<usize> { shown_rows.as_ref().map_or(Some(i), |r| r.binary_search(&i).ok()) };
        let from_map = |i: usize| -> Option<usize> { shown_rows.as_ref().map_or(Some(i), |r| r.get(i).copied()) };
        let skip = together.as_ref().map(|t| t.models);
        // Outline from above in 3D: the model that comes in, with the cuts as planes.
        let cutting =
            self.map.three_d && self.view.node.as_deref().and_then(|id| self.snarl.nodes().find(|n| n.id == id)).is_some_and(|n| n.kind == "OutlineFromAbove");
        // The plane of the cut, unless it is turned off in the tool.
        let plane = self
            .view
            .node
            .as_deref()
            .and_then(|id| self.snarl.nodes().find(|n| n.id == id))
            .is_none_or(|n| n.params.get("plane_3d").and_then(|v| v.as_str()) != Some("false"));
        let (map_table, planes) = match (cutting, self.view.node.clone()) {
            (true, Some(id)) => match self.input_table(&id, "Input") {
                Some(model) => (Some(model), if plane { table.as_deref().map(cut_planes).unwrap_or_default() } else { Vec::new() }),
                None => (map_table, Vec::new()),
            },
            _ => (map_table, Vec::new()),
        };
        // The frames of an animation, one at a time, with the views standing still.
        let map_table = self.player.frame_of(map_table, ui.ctx());
        self.map.keep_view = self.player.active();
        self.map.view3d.frame = self.player.active().then_some(self.player.extent).flatten();
        self.map.view3d.planes = planes;
        // Scenes of Gaussian splats are drawn as splats in 3D.
        self.map.view3d.splats = match (&together, &map_table) {
            (Some(t), _) => t.splats.clone(),
            (None, Some(m)) => self.splat_of(m).map(|c| vec![crate::view3d::SplatSource { cloud: c, first: 0, count: m.len() }]).unwrap_or_default(),
            _ => Vec::new(),
        };
        egui::Panel::right("map").resizable(true).default_size(460.0).min_size(200.0).frame(egui::Frame::NONE).show(ui, |ui| {
            let backend: Arc<dyn Backend + Send + Sync> = backend.clone();
            if self.player.active() {
                self.player.bar(ui);
            }
            // A picture, such as a rendered one, is shown as it is, also with 3D ticked.
            let picture = map_table.as_ref().is_some_and(|t| t.image.is_some() && t.grid.is_none() && t.mesh.is_none());
            // In a View's streams together, the chosen one's features are a run among the others.
            let (offset, len) = together.as_ref().map_or((0, usize::MAX), |t| (t.offset, t.len));
            // While frames play, a frame is a part of the stream: nothing is picked on the map.
            let playing = self.player.active();
            let mut picked = selected.and_then(to_map).filter(|i| *i < len).map(|i| i + offset).filter(|_| !playing);
            self.map.also = more.iter().filter_map(|i| to_map(*i)).filter(|i| *i < len).map(|i| i + offset).collect();
            if self.map.three_d && !picture {
                // A click on a feature in 3D picks it, as on the map.
                self.map.view3d.also = self.map.also.clone();
                if let Some(p) = self.map.view3d.show_skipping(ui, map_table.as_ref(), picked, skip).filter(|_| !cutting && !playing) {
                    let hit = p.and_then(|i| i.checked_sub(offset)).filter(|i| *i < len).and_then(from_map);
                    // Ctrl or Shift and a click adds to those picked, as on the map.
                    let keys = ui.input(|i| i.modifiers);
                    match hit {
                        Some(i) if keys.command || keys.shift => pick_row(&mut selected, &mut more, i, egui::Modifiers::COMMAND, None),
                        _ => {
                            selected = hit;
                            more.clear();
                        }
                    }
                }
            } else {
                let was = picked;
                self.map.shapes_over_picture = together.is_some();
                self.map.show(ui, map_table.as_ref(), &mut picked, &backend);
                self.take_picked_area();
                if playing {
                    self.map.multi_click = None;
                } else if let Some((hit, _)) = self.map.multi_click.take() {
                    // Ctrl or Shift and a click on a feature adds it to those picked, or
                    // takes it away.
                    if let Some(i) = hit.and_then(|i| i.checked_sub(offset)).filter(|i| *i < len).and_then(from_map) {
                        pick_row(&mut selected, &mut more, i, egui::Modifiers::COMMAND, None);
                    }
                } else if picked != was {
                    selected = picked.and_then(|i| i.checked_sub(offset)).filter(|i| *i < len).and_then(from_map);
                    more.clear();
                }
            }
        });
        egui::CentralPanel::default().frame(egui::Frame::new().inner_margin(egui::Margin { left: 12, right: 0, top: 0, bottom: 0 })).show(
            ui,
            |ui| {
            // The filter: plain text found in any value, or an expression.
            if table.as_ref().is_some_and(|t| !t.fields.is_empty()) {
                ui.horizontal(|ui| {
                    let mut text = filter_text.clone();
                    let field = crate::app::search_field(ui, &mut text, "Filter: text, or an expression such as population > 10000", 340.0);
                    field.on_hover_text("Text finds the rows where a value holds it. An expression, as in Test, keeps the rows where it is true; start with = to make sure it is read as one. Not saved in the model");
                    if text != filter_text {
                        if text.is_empty() {
                            self.row_filter.remove(&filter_key);
                        } else {
                            self.row_filter.insert(filter_key.clone(), text);
                        }
                    }
                    if let Some(e) = filtered.as_ref().and_then(|f| f.error.clone()).or_else(|| self.filter_error.clone().filter(|_| !filter_text.trim().is_empty())) {
                        ui.label(RichText::new(e).small().color(pal.err));
                    }
                    // How many rows are picked, with Ctrl and Shift too.
                    if let Some(first) = selected {
                        let n = 1 + more.iter().filter(|r| **r != first).count();
                        let text = if n == 1 { "1 row selected".to_string() } else { format!("{} rows selected", og_engine::model::fmt_count(n as u64)) };
                        ui.label(RichText::new(text).small().color(pal.muted));
                    }
                    // Buttons to scroll the attributes to the side, easier to hit than the
                    // scroll bar when there are many.
                    // Only when there is more to the side than shows.
                    if !self.show_stats && self.table_was && self.table_scroll.most() > 0.5 {
                        let s = self.table_scroll;
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_space(8.0);
                            let tip = "Scroll the table to the right. The arrow keys too, when the table was clicked last";
                            if ui.add_enabled(s.offset < s.most() - 0.5, egui::Button::new("▶")).on_hover_text(tip).clicked() {
                                self.table_scroll.page(1.0);
                            }
                            let tip = "Scroll the table to the left. The arrow keys too, when the table was clicked last";
                            if ui.add_enabled(s.offset > 0.5, egui::Button::new("◀")).on_hover_text(tip).clicked() {
                                self.table_scroll.page(-1.0);
                            }
                        });
                    }
                });
                ui.add_space(2.0);
            }
            // The statistics are of the rows the filter lets through.
            let counted = filtered.as_ref().map(|f| f.table.clone()).or_else(|| table.clone());
            match &table {
                Some(_) if self.show_stats && counted.as_ref().is_some_and(|t| !t.is_empty() || !t.fields.is_empty()) => {
                    let t = counted.as_ref().expect("checked above");
                    let key = Arc::as_ptr(t) as usize;
                    if self.stats_cache.as_ref().is_none_or(|c| c.0 != key) {
                        self.stats_cache = Some((key, crate::stats::column_stats(t)));
                    }
                    if let Some((_, stats)) = &self.stats_cache {
                        stats_ui(ui, stats, pal);
                    }
                }
                Some(t) if !t.is_empty() || !t.fields.is_empty() => {
                    // A feature that was just picked on the map is scrolled into view in the table.
                    let mut scroll_to = if selected != before_map { selected } else { None };
                    let order = self.row_order(t);
                    // The rows the filter lets through, in the order of the table.
                    let order: Option<Arc<Vec<usize>>> = match (order, &filtered) {
                        (Some(o), Some(f)) => Some(Arc::new(o.iter().copied().filter(|i| f.rows.binary_search(i).is_ok()).collect())),
                        (None, Some(f)) => Some(f.rows.clone()),
                        (o, None) => o,
                    };
                    let rows = order.as_ref().map_or(t.len(), |o| o.len());
                    // Page Up and Page Down move a page of rows at a time, when the pointer is over
                    // the table or a row is selected, and no text is being written.
                    let over = ui.rect_contains_pointer(ui.max_rect());
                    if (over || selected.is_some()) && !ui.ctx().egui_wants_keyboard_input() && rows > 0 {
                        let (down, up) = ui.input_mut(|i| {
                            (i.consume_key(egui::Modifiers::NONE, egui::Key::PageDown), i.consume_key(egui::Modifiers::NONE, egui::Key::PageUp))
                        });
                        if down || up {
                            let page = ((ui.available_height() - 30.0) / 22.0).floor().max(1.0) as usize;
                            let place = |i: usize| order.as_ref().map_or(Some(i), |o| o.iter().position(|x| *x == i));
                            let row_at = |p: usize| order.as_ref().map_or(p, |o| o[p]);
                            let last = rows - 1;
                            let next = match selected.and_then(place) {
                                Some(p) if down => (p + page).min(last),
                                Some(p) => p.saturating_sub(page),
                                None if down => page.min(last),
                                None => 0,
                            };
                            selected = Some(row_at(next));
                            more.clear();
                            scroll_to = selected;
                        }
                    }
                    // The arrow keys, when the table has them: left and right scroll it to the
                    // side, up and down pick the row before or after.
                    let has_keys = self.table_keys || ui.rect_contains_pointer(ui.available_rect_before_wrap());
                    if has_keys && !ui.ctx().egui_wants_keyboard_input() && rows > 0 {
                        let key = |k: egui::Key| ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
                        if key(egui::Key::ArrowRight) {
                            self.table_scroll.page(1.0);
                        }
                        if key(egui::Key::ArrowLeft) {
                            self.table_scroll.page(-1.0);
                        }
                        let (down, up) = (key(egui::Key::ArrowDown), key(egui::Key::ArrowUp));
                        if down || up {
                            let place = |i: usize| order.as_ref().map_or(Some(i), |o| o.iter().position(|x| *x == i));
                            let row_at = |p: usize| order.as_ref().map_or(p, |o| o[p]);
                            let next = match selected.and_then(place) {
                                Some(p) if down => (p + 1).min(rows - 1),
                                Some(p) => p.saturating_sub(1),
                                None => 0,
                            };
                            selected = Some(row_at(next));
                            more.clear();
                            scroll_to = selected;
                        }
                    }
                    let area = ui.available_rect_before_wrap();
                    let mut zoom = None;
                    if let Some(column) = table_ui(ui, t, &mut selected, &mut zoom, &mut more, scroll_to, self.sort, order.as_deref().map(|o| o.as_slice()), &mut self.table_scroll, pal) {
                        // A click on a column sorts by it: first upwards, then downwards,
                        // and a third click gives the order of the stream back.
                        self.sort = match self.sort {
                            Some((c, false)) if c == column => Some((c, true)),
                            Some((c, true)) if c == column => None,
                            _ => Some((column, false)),
                        };
                    }
                    // The map zooms to the feature on the next frame, as it is drawn first.
                    if let Some(i) = zoom {
                        let (offset, len) = together.as_ref().map_or((0, usize::MAX), |t| (t.offset, t.len));
                        self.map.zoom_to = to_map(i).filter(|i| *i < len).map(|i| i + offset);
                        ui.ctx().request_repaint();
                    }
                    // A click in the table gives it the arrow keys; a click elsewhere takes
                    // them back.
                    self.table_area = Some(area);
                    if let Some(at) = ui.input(|i| i.pointer.press_origin().filter(|_| i.pointer.any_pressed())) {
                        self.table_keys = area.contains(at);
                    }
                }
                Some(_) => {
                    ui.add_space(10.0);
                    ui.label(RichText::new("No features came out here.").color(pal.muted));
                }
                None => {}
            }
            },
        );
        if selected.is_none() {
            more.clear();
        }
        self.view.feature = selected;
        self.view.more = more;
    }
}

/// A click on row `i`. Alone it picks the row, or lets go of it when it was the one picked;
/// with Ctrl (Cmd on a Mac) the row is added to those picked, or taken away; with Shift every
/// row from the one picked first to it, in the order the table shows them, is picked.
pub(crate) fn pick_row(selected: &mut Option<usize>, more: &mut Vec<usize>, i: usize, keys: egui::Modifiers, order: Option<&[usize]>) {
    match *selected {
        Some(first) if keys.shift => {
            let place = |r: usize| order.map_or(Some(r), |o| o.iter().position(|x| *x == r));
            if let (Some(a), Some(b)) = (place(first), place(i)) {
                let (lo, hi) = (a.min(b), a.max(b));
                *more = (lo..=hi).map(|p| order.map_or(p, |o| o[p])).filter(|r| *r != first).collect();
            }
        }
        Some(first) if keys.command => {
            if first == i {
                *selected = more.pop();
            } else if let Some(at) = more.iter().position(|r| *r == i) {
                more.remove(at);
            } else {
                more.push(first);
                *selected = Some(i);
            }
        }
        Some(first) if first == i && more.is_empty() => *selected = None,
        _ => {
            more.clear();
            *selected = Some(i);
        }
    }
}

/// The rows of a table that the filter of the data view lets through, and those rows as a
/// table of their own, for the map and the statistics.
/// What the data view uses of a filter.
pub(super) struct FilteredView {
    pub rows: Arc<Vec<usize>>,
    pub table: Arc<Table>,
    pub error: Option<String>,
}

pub(super) struct Filtered {
    key: (usize, String),
    pub rows: Arc<Vec<usize>>,
    pub table: Arc<Table>,
    pub error: Option<String>,
}

/// Whether a filter is meant as an expression rather than text to find: it begins with =,
/// or compares, or has the words of one.
fn looks_like_expression(text: &str) -> bool {
    let t = text.trim();
    t.starts_with('=') || ["<", ">", "=", "<>", " like ", " ilike ", " and ", " or ", " is null", " in ("].iter().any(|op| t.to_lowercase().contains(op))
}

/// The rows a filter lets through: an expression that is true, or text found in a value,
/// without regard to case.
pub fn filter_table(t: &Table, text: &str) -> Result<Vec<usize>, String> {
    let text = text.trim();
    if looks_like_expression(text) {
        let src = text.strip_prefix('=').unwrap_or(text);
        let e = og_engine::expr::compile(src, &t.field_names()).map_err(|e| e.0)?;
        let geographic = t.crs.map(|c| c == 4326);
        let mut out = Vec::new();
        for (i, f) in t.features.iter().enumerate() {
            if e.test(&og_engine::expr::Row { feature: f, index: i, geographic }).map_err(|e| e.0)? {
                out.push(i);
            }
        }
        Ok(out)
    } else {
        let needle = text.to_lowercase();
        Ok(t.features
            .iter()
            .enumerate()
            .filter(|(_, f)| f.attrs.iter().any(|v| !v.is_null() && v.to_text().to_lowercase().contains(&needle)))
            .map(|(i, _)| i)
            .collect())
    }
}

/// The order of the rows of a table when it is sorted by a column. Kept until the table
/// or the column changes, since sorting a large table in every frame would be slow.
pub(super) struct Sorted {
    table: usize,
    by: (usize, bool),
    order: Arc<Vec<usize>>,
}
pub(super) fn level_tag(level: Level) -> &'static str {
    match level {
        Level::Info => "INFO ",
        Level::Warn => "WARN ",
        Level::Error => "ERROR",
    }
}
/// What the one feature of a stream with a picture or a grid stands for, as it is shown in
/// the table, or None for an ordinary stream.
pub(super) fn carried(t: &Table) -> Option<String> {
    if let Some(img) = &t.image {
        return Some(format!("picture {} × {}", img.width, img.height));
    }
    t.grid.as_ref().map(|g| format!("grid {} × {}", g.width, g.height))
}
pub(super) fn geometry_kinds(t: &Table) -> String {
    if t.image.is_some() {
        return "Picture".into();
    }
    if t.grid.is_some() {
        return "Grid of values".into();
    }
    let mut kinds: Vec<&str> = Vec::new();
    for f in t.features.iter().take(2000) {
        if let Some(g) = &f.geom {
            let k = og_engine::geom::type_name(g);
            if !kinds.contains(&k) {
                kinds.push(k);
            }
        }
    }
    kinds.join(", ")
}
/// The text of a value in a cell of the table: nothing for no value (NULL), '' for an empty
/// text, so that the two are told apart; on one line, and only the beginning of a long one, such as the answer of a web service, which can be megabytes. Laid out whole, such a
/// text would be more than the graphics card takes. The whole is copied from the menu.
pub(super) fn cell_text(v: &Value) -> String {
    const MOST: usize = 300;
    match v {
        Value::Null => String::new(),
        Value::Text(t) if t.is_empty() => "''".to_string(),
        Value::Text(t) => {
            let mut s: String = t.chars().take(MOST).map(|c| if c == '\n' || c == '\r' { ' ' } else { c }).collect();
            if t.chars().nth(MOST).is_some() {
                s.push_str(&format!(" … ({} characters)", og_engine::model::fmt_count(t.chars().count() as u64)));
            }
            s
        }
        other => other.to_text(),
    }
}
/// The statistics of a stream, one row per attribute.
pub(super) fn stats_ui(ui: &mut Ui, stats: &[crate::stats::ColumnStats], pal: &Palette) {
    let font = theme::mono(12.0);
    let heads = ["attribute", "type", "values", "empty", "unique", "min", "max", "mean", "sum"];
    ScrollArea::horizontal().auto_shrink([false, false]).show(ui, |ui| {
        TableBuilder::new(ui)
            .striped(true)
            .resizable(true)
            .cell_layout(Layout::left_to_right(Align::Center))
            .min_scrolled_height(0.0)
            .column(Column::auto().at_least(90.0).clip(true))
            .column(Column::auto().at_least(50.0))
            .columns(Column::auto().at_least(56.0), 3)
            .columns(Column::auto().at_least(70.0).clip(true), 2)
            .columns(Column::auto().at_least(70.0), 2)
            .header(24.0, |mut h| {
                for head in heads {
                    h.col(|ui| {
                        ui.label(RichText::new(head).font(font.clone()).color(pal.muted));
                    });
                }
            })
            .body(|body| {
                body.rows(22.0, stats.len(), |mut row| {
                    let s = &stats[row.index()];
                    let cells = [
                        s.name.clone(),
                        s.kind.clone(),
                        fmt_count(s.values as u64),
                        fmt_count(s.empty as u64),
                        fmt_count(s.unique as u64),
                        s.min.clone().unwrap_or_else(|| "–".into()),
                        s.max.clone().unwrap_or_else(|| "–".into()),
                        s.mean.map(crate::stats::fmt_number).unwrap_or_else(|| "–".into()),
                        s.sum.map(crate::stats::fmt_number).unwrap_or_else(|| "–".into()),
                    ];
                    for (k, text) in cells.into_iter().enumerate() {
                        row.col(|ui| {
                            let color = if text == "–" || k == 1 { pal.muted } else { pal.ink };
                            ui.label(RichText::new(text).font(font.clone()).color(color));
                        });
                    }
                });
            });
    });
}
/// The table only draws the rows that are visible, so it copes with large streams.
/// `order` is the order to show the rows in when the table is sorted. The number of a row
/// is always its place in the stream. Returns the column whose heading was clicked.
/// `zoom` is set to the row whose feature the user asked to zoom to on the map.
#[allow(clippy::too_many_arguments)]
pub(super) fn table_ui(
    ui: &mut Ui,
    t: &Table,
    selected: &mut Option<usize>,
    zoom: &mut Option<usize>,
    more: &mut Vec<usize>,
    scroll_to: Option<usize>,
    sort: Option<(usize, bool)>,
    order: Option<&[usize]>,
    scroll: &mut TableScroll,
    pal: &Palette,
) -> Option<usize> {
    let has_geom = t.crs.is_some() || carried(t).is_some();
    let what = carried(t);
    let font = theme::mono(12.0);
    let mut heading = None;
    let mut area = ScrollArea::horizontal().id_salt("data-table").auto_shrink([false, false]);
    if let Some(x) = scroll.go.take() {
        area = area.horizontal_scroll_offset(x);
    }
    let shown = area.show(ui, |ui| {
        let mut builder = TableBuilder::new(ui)
            .striped(true)
            .resizable(true)
            .sense(Sense::click())
            .cell_layout(Layout::left_to_right(Align::Center))
            .min_scrolled_height(0.0)
            .column(Column::auto().at_least(44.0));
        if has_geom {
            builder = builder.column(Column::auto().at_least(86.0));
        }
        builder = builder.columns(Column::auto().at_least(70.0).clip(true), t.fields.len());
        // Where the feature is in the table, which is not its number when the table is sorted.
        let place = |i: usize| order.map_or(Some(i), |o| o.iter().position(|x| *x == i));
        if let Some(row) = scroll_to.filter(|i| *i < t.len()).and_then(place) {
            builder = builder.scroll_to_row(row, Some(Align::Center));
        }
        let mut clicked = None;
        let zoom_row = std::cell::Cell::new(None);
        // The first item of the secondary button's menu, for a row with a geometry.
        let zoom_item = |ui: &mut Ui, i: usize, f: &og_engine::model::Feature| {
            if f.geom.is_some() && ui.button("Zoom to feature").on_hover_text("Shows the feature on the map, picked and filling the view").clicked() {
                zoom_row.set(Some(i));
                ui.close();
            }
        };
        let marked: std::collections::HashSet<usize> = more.iter().copied().collect();
        builder
            .header(24.0, |mut h| {
                h.col(|ui| {
                    ui.label(RichText::new("#").font(font.clone()).color(pal.muted));
                });
                if has_geom {
                    h.col(|ui| {
                        ui.label(RichText::new("geometry").font(font.clone()).color(pal.muted));
                    });
                }
                for (c, f) in t.fields.iter().enumerate() {
                    h.col(|ui| {
                        let (text, color) = match sort {
                            // The arrow comes first, so that it shows when the column is narrow.
                            Some((by, descending)) if by == c => (format!("{} {}", if descending { "▼" } else { "▲" }, f.name), pal.ink),
                            _ => (f.name.clone(), pal.muted),
                        };
                        let label = egui::Label::new(RichText::new(text).font(font.clone()).color(color)).sense(Sense::click());
                        if ui.add(label).on_hover_text(format!("{} · click to sort", f.ty.label())).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            heading = Some(c);
                        }
                    });
                }
            })
            .body(|body| {
                body.rows(22.0, order.map_or(t.len(), |o| o.len()), |mut row| {
                    let i = order.map_or(row.index(), |o| o[row.index()]);
                    let f = &t.features[i];
                    row.set_selected(*selected == Some(i) || marked.contains(&i));
                    row.col(|ui| {
                        let r = ui.add(egui::Label::new(RichText::new((i + 1).to_string()).font(font.clone()).color(pal.muted)).sense(Sense::click()));
                        if r.clicked() {
                            clicked = Some(i);
                        }
                        if f.geom.is_some() {
                            r.context_menu(|ui| zoom_item(ui, i, f));
                        }
                    });
                    if has_geom {
                        row.col(|ui| {
                            let kind = what.as_deref().unwrap_or_else(|| f.geom.as_ref().map_or("–", og_engine::geom::type_name));
                            // A geometry with heights says so, as GIS programs do.
                            let kind = if f.heights().is_some() { format!("{} Z", kind) } else { kind.to_string() };
                            let r = ui.add(egui::Label::new(RichText::new(kind).font(font.clone()).color(pal.muted)).sense(Sense::click()));
                            if r.clicked() {
                                clicked = Some(i);
                            }
                            if f.geom.is_some() {
                                r.context_menu(|ui| zoom_item(ui, i, f));
                            }
                        });
                    }
                    for (c, v) in f.attrs.iter().enumerate() {
                        row.col(|ui| {
                            let color = if v.is_null() || matches!(v, Value::Text(t) if t.is_empty()) { pal.muted } else { pal.ink };
                            let r = ui.add(egui::Label::new(RichText::new(cell_text(v)).font(font.clone()).color(color)).sense(Sense::click()));
                            // A click on the value picks the row, as a click beside it does.
                            if r.clicked() {
                                clicked = Some(i);
                            }
                            // The secondary button copies the value, the row or the column.
                            r.context_menu(|ui| {
                                let plain = |v: &og_engine::Value| if v.is_null() { String::new() } else { v.to_text() };
                                if f.geom.is_some() {
                                    zoom_item(ui, i, f);
                                    ui.separator();
                                }
                                if ui.button("Copy value").clicked() {
                                    ui.ctx().copy_text(plain(v));
                                    ui.close();
                                }
                                if ui.button("Copy row").on_hover_text("The names and the values, separated by tabs, to paste in a spreadsheet").clicked() {
                                    let names: Vec<&str> = t.fields.iter().map(|f| f.name.as_str()).collect();
                                    let values: Vec<String> = f.attrs.iter().map(plain).collect();
                                    ui.ctx().copy_text(format!("{}\n{}", names.join("\t"), values.join("\t")));
                                    ui.close();
                                }
                                if !marked.is_empty()
                                    && ui
                                        .button(format!("Copy the {} picked rows", marked.len() + 1))
                                        .on_hover_text("Picked with Ctrl or Shift, in the order shown")
                                        .clicked()
                                {
                                    let names: Vec<&str> = t.fields.iter().map(|f| f.name.as_str()).collect();
                                    let first = *selected;
                                    let mut lines = vec![names.join("\t")];
                                    for k in (0..order.map_or(t.len(), |o| o.len()))
                                        .map(|k| order.map_or(k, |o| o[k]))
                                        .filter(|k| marked.contains(k) || first == Some(*k))
                                    {
                                        lines.push(t.features[k].attrs.iter().map(plain).collect::<Vec<_>>().join("\t"));
                                    }
                                    ui.ctx().copy_text(lines.join("\n"));
                                    ui.close();
                                }
                                if ui
                                    .button(format!("Copy column {}", t.fields[c].name))
                                    .on_hover_text("Every value of the attribute, one per line, in the order shown")
                                    .clicked()
                                {
                                    let rows: Vec<String> = (0..order.map_or(t.len(), |o| o.len()))
                                        .map(|k| order.map_or(k, |o| o[k]))
                                        .map(|k| plain(&t.features[k].attrs[c]))
                                        .collect();
                                    ui.ctx().copy_text(format!("{}\n{}", t.fields[c].name, rows.join("\n")));
                                    ui.close();
                                }
                            });
                        });
                    }
                    if row.response().clicked() {
                        clicked = Some(i);
                    }
                });
            });
        if let Some(i) = clicked {
            let keys = ui.input(|k| k.modifiers);
            pick_row(selected, more, i, keys, order);
        }
        // Zooming to a feature picks it too, so that it is marked on the map.
        if let Some(i) = zoom_row.get() {
            *selected = Some(i);
            more.clear();
            *zoom = Some(i);
        }
    });
    scroll.offset = shown.state.offset.x;
    scroll.view = shown.inner_rect.width();
    scroll.content = shown.content_size.x;
    heading
}
/// The streams of a View put together for the map and the 3D view.
#[derive(Clone)]
pub(super) struct Together {
    /// The chosen stream, then each stream, by where it is kept.
    keys: Vec<usize>,
    table: Arc<Table>,
    /// Where the chosen stream's features begin among all, and how many they are.
    offset: usize,
    len: usize,
    /// The features first that the 3D models show already.
    models: usize,
    /// Scenes of Gaussian splats among the streams, with where their features are.
    splats: Vec<crate::view3d::SplatSource>,
}
/// Puts the streams of a View together in the coordinate system of the chosen one, or of the
/// first that has one: the features of all, the models of all, and a grid or a picture. The
/// features have the attributes of the chosen stream, empty for the others. Streams that
/// cannot be put in that system are left out.
pub(super) fn together(
    ports: &[(String, Arc<Table>)],
    chosen: usize,
    keys: Vec<usize>,
    backend: Option<&dyn Backend>,
    splat_of: &dyn Fn(&Arc<Table>) -> Option<Arc<og_engine::cloud::Cloud>>,
) -> Together {
    let crs = ports[chosen].1.crs.or_else(|| ports.iter().find_map(|p| p.1.crs));
    let base = &ports[chosen].1;
    let mut tables: Vec<(usize, Arc<Table>)> = Vec::new();
    let mut scenes: HashMap<usize, Arc<og_engine::cloud::Cloud>> = HashMap::new();
    for (i, (_, t)) in ports.iter().enumerate() {
        let scene = splat_of(t);
        let moved = match (t.crs, crs) {
            (Some(a), Some(b)) if a != b => match og_engine::nodes::reproject(t, b, backend) {
                Ok(r) => Some((Arc::new(r), a, b)),
                Err(_) => continue,
            },
            (None, Some(_)) if t.has_geometry() || t.mesh.is_some() => continue,
            _ => None,
        };
        let t = match moved {
            Some((r, a, b)) => {
                // The splats go along, in the same coordinate system.
                if let Some(c) = scene.and_then(|c| og_engine::cloud::reproject(&c, a, b, backend).ok()) {
                    scenes.insert(i, Arc::new(c));
                }
                r
            }
            None => {
                if let Some(c) = scene {
                    scenes.insert(i, c);
                }
                t.clone()
            }
        };
        tables.push((i, t));
    }
    // Models first, in the order they are merged, so that their faces are not drawn twice.
    tables.sort_by_key(|(i, t)| (t.mesh.is_none(), *i != chosen, *i));
    let mut out =
        Table { fields: base.fields.clone(), crs, features: Vec::new(), raster: false, image: None, grid: None, mesh: None, points: None, series: None };
    let (mut offset, mut len, mut models) = (0, 0, 0);
    let mut meshes = Vec::new();
    let mut splats = Vec::new();
    for (i, t) in &tables {
        if out.grid.is_none() && out.image.is_none() {
            out.grid = t.grid.clone();
            if t.crs.is_some() {
                out.image = t.image.clone();
            }
        }
        // The outline of a grid or a picture is not a feature to draw.
        let own = if t.grid.is_some() || t.image.is_some() { &[][..] } else { &t.features[..] };
        if *i == chosen {
            offset = out.features.len();
            len = own.len();
        }
        if let Some(m) = &t.mesh {
            meshes.push(m.clone());
            models += own.len();
        }
        if let Some(c) = scenes.get(i) {
            splats.push(crate::view3d::SplatSource { cloud: c.clone(), first: out.features.len(), count: own.len() });
        }
        let n = out.fields.len();
        for f in own {
            let mut f = f.clone();
            if *i != chosen {
                f.attrs = vec![og_engine::model::Value::Null; n];
            }
            out.features.push(f);
        }
    }
    if !meshes.is_empty() {
        let refs: Vec<&og_engine::mesh::Mesh> = meshes.iter().map(|m| m.as_ref()).collect();
        out.mesh = Some(if refs.len() == 1 { meshes[0].clone() } else { Arc::new(og_engine::mesh::Mesh::merge(&refs)) });
    }
    Together { keys, table: Arc::new(out), offset, len, models, splats }
}
/// A list of names kept in a parameter as a JSON list.
pub(super) fn og_gui_list(v: Option<&serde_json::Value>) -> Vec<String> {
    match v {
        Some(serde_json::Value::Array(a)) => a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect(),
        _ => Vec::new(),
    }
}

/// The level planes where Outline from above cut, from its outlines: each height of the cut,
/// over the outlines cut there.
fn cut_planes(t: &Table) -> Vec<(f64, [f64; 4])> {
    use geo::BoundingRect;
    let Some(at) = t.fields.iter().position(|f| f.name == "cut_z") else { return Vec::new() };
    let mut out: Vec<(f64, [f64; 4])> = Vec::new();
    for f in &t.features {
        let (Some(z), Some(r)) = (f.attrs.get(at).and_then(|v| v.as_f64()), f.geom.as_ref().and_then(|g| g.bounding_rect())) else { continue };
        match out.iter_mut().find(|(h, _)| (*h - z).abs() < 1e-6) {
            Some((_, b)) => *b = [b[0].min(r.min().x), b[1].min(r.min().y), b[2].max(r.max().x), b[3].max(r.max().y)],
            None => out.push((z, [r.min().x, r.min().y, r.max().x, r.max().y])),
        }
    }
    // A margin around, so that the plane reaches past the walls.
    for (_, b) in out.iter_mut() {
        let pad = ((b[2] - b[0]).max(b[3] - b[1]) * 0.05).max(0.5);
        *b = [b[0] - pad, b[1] - pad, b[2] + pad, b[3] + pad];
    }
    out
}
