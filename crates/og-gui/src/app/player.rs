//! Plays the frames of an animation in the map and 3D views: the features of one frame at a
//! time, as from Animate positions, or the pictures of one, as from Draw map or Render 3D scene
//! with Frames by. A bar over the map plays, pauses and steps through them.

use eframe::egui;
use og_engine::model::{Table, Value};
use std::sync::Arc;

/// What is played.
enum Frames {
    /// Features with the frame each is in: the rows of each frame, in order, and its time.
    Features { rows: Vec<Vec<usize>>, labels: Vec<String> },
    /// The pictures of a moving picture: the first and the pages after it.
    Pictures { labels: Vec<String> },
}

#[derive(Default)]
pub struct Player {
    /// The stream it plays, by its address.
    source: usize,
    frames: Option<Frames>,
    pub at: usize,
    pub playing: bool,
    pub fps: f32,
    /// When the frame was last stepped on, in seconds of the window.
    last: f64,
    /// The frame made, by the frame it is of.
    made: Option<(usize, Arc<Table>)>,
    /// The extent of all the frames, and their lowest and highest heights, so that the views
    /// stand still while the frames change.
    pub extent: Option<([f64; 4], [f32; 2])>,
    /// The whole stream has been shown once, for the map to fit it.
    shown_whole: bool,
}

/// The frames of a stream: features with an attribute frame of more than one value, or a
/// picture with pages that are frames.
fn frames_of(t: &Table) -> Option<Frames> {
    if let Some(pic) = t.image.as_ref().and_then(|i| i.vector.as_ref()).filter(|v| v.moving && !v.pages.is_empty()) {
        let mut labels = vec![pic.pages.first().map(|_| String::new()).unwrap_or_default()];
        labels.extend(pic.pages.iter().map(|(n, _)| n.clone()));
        return Some(Frames::Pictures { labels });
    }
    let k = t.field_index("frame")?;
    let time = t.field_index("frame_time");
    let mut by: std::collections::BTreeMap<i64, (Vec<usize>, String)> = std::collections::BTreeMap::new();
    for (r, f) in t.features.iter().enumerate() {
        let v = match &f.attrs[k] {
            Value::Int(i) => *i,
            other => other.as_f64()? as i64,
        };
        let e = by.entry(v).or_insert_with(|| (Vec::new(), time.map(|ti| f.attrs[ti].to_text()).unwrap_or_else(|| format!("Frame {}", v))));
        e.0.push(r);
    }
    if by.len() < 2 {
        return None;
    }
    let (rows, labels) = by.into_values().unzip();
    Some(Frames::Features { rows, labels })
}

/// The box around all the features and the models, and their heights.
fn extent_of(t: &Table) -> Option<([f64; 4], [f32; 2])> {
    use geo::BoundingRect;
    let mut e = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for r in t.features.iter().filter_map(|f| f.geom.as_ref().and_then(|g| g.bounding_rect())) {
        e = [e[0].min(r.min().x), e[1].min(r.min().y), e[2].max(r.max().x), e[3].max(r.max().y)];
    }
    let z = t.mesh.as_ref().and_then(|m| m.bounds()).map_or([0.0, 0.0], |(lo, hi)| [lo[2] as f32, hi[2] as f32]);
    e[0].is_finite().then_some((e, z))
}

impl Player {
    pub fn active(&self) -> bool {
        self.frames.is_some()
    }

    fn count(&self) -> usize {
        match &self.frames {
            Some(Frames::Features { rows, .. }) => rows.len(),
            Some(Frames::Pictures { labels }) => labels.len(),
            None => 0,
        }
    }

    pub fn label(&self) -> String {
        match &self.frames {
            Some(Frames::Features { labels, .. }) | Some(Frames::Pictures { labels }) => labels.get(self.at).cloned().unwrap_or_default(),
            None => String::new(),
        }
    }

    /// The stream to show: the frame that is at, or the stream itself when it has no frames.
    pub fn frame_of(&mut self, table: Option<Arc<Table>>, ctx: &egui::Context) -> Option<Arc<Table>> {
        let Some(t) = table else {
            self.frames = None;
            return None;
        };
        let key = Arc::as_ptr(&t) as usize;
        if key != self.source {
            self.source = key;
            self.frames = frames_of(&t);
            self.made = None;
            self.extent = extent_of(&t);
            self.shown_whole = false;
            if self.fps <= 0.0 {
                self.fps = 8.0;
            }
            let n = self.count();
            if self.at >= n {
                self.at = 0;
            }
        }
        let n = self.count();
        if n == 0 {
            return Some(t);
        }
        // Playing: a step when its time has come, and back to the start after the last.
        let now = ctx.input(|i| i.time);
        if self.playing {
            if now - self.last >= 1.0 / self.fps as f64 {
                self.at = (self.at + 1) % n;
                self.last = now;
            }
            ctx.request_repaint_after(std::time::Duration::from_secs_f32((1.0 / self.fps).min(0.25)));
        }
        if !self.shown_whole {
            // The whole of it once, so that the map is fitted to all the frames.
            self.shown_whole = true;
            ctx.request_repaint();
            if matches!(self.frames, Some(Frames::Features { .. })) {
                return Some(t);
            }
        }
        if let Some((at, made)) = &self.made {
            if *at == self.at {
                return Some(made.clone());
            }
        }
        let made = match &self.frames {
            Some(Frames::Features { rows, .. }) => {
                let rows = &rows[self.at];
                let mut f = t.like();
                f.features = rows.iter().map(|r| t.features[*r].clone()).collect();
                f.mesh = t.mesh.as_ref().map(|m| Arc::new(m.pick(rows)));
                Arc::new(f)
            }
            Some(Frames::Pictures { .. }) => {
                let img = t.image.as_ref().expect("a picture");
                let page = if self.at == 0 {
                    let mut first = (**img).clone();
                    first.vector = None;
                    Arc::new(first)
                } else {
                    img.vector.as_ref().and_then(|v| v.pages.get(self.at - 1)).map(|p| p.1.clone()).unwrap_or_else(|| img.clone())
                };
                let mut f = (*t).clone();
                f.image = Some(page);
                Arc::new(f)
            }
            None => t.clone(),
        };
        self.made = Some((self.at, made.clone()));
        Some(made)
    }

    /// The bar that plays: play or pause, the frame, its time, and how fast.
    pub fn bar(&mut self, ui: &mut egui::Ui) {
        let n = self.count();
        if n == 0 {
            return;
        }
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            let icon = if self.playing { "⏸" } else { "▶" };
            if ui.button(icon).on_hover_text(if self.playing { "Pause" } else { "Play the frames" }).clicked() {
                self.playing = !self.playing;
                self.last = ui.input(|i| i.time);
            }
            if ui.button("⏮").on_hover_text("The first frame").clicked() {
                self.at = 0;
            }
            if ui.button("◀").on_hover_text("The frame before").clicked() {
                self.at = (self.at + n - 1) % n;
                self.playing = false;
            }
            if ui.button("▶|").on_hover_text("The next frame").clicked() {
                self.at = (self.at + 1) % n;
                self.playing = false;
            }
            let mut at = self.at + 1;
            if ui.add(egui::Slider::new(&mut at, 1..=n).show_value(false)).on_hover_text("Drag to a frame").changed() {
                self.at = at - 1;
            }
            ui.label(format!("{} / {}", self.at + 1, n));
            let label = self.label();
            if !label.is_empty() {
                ui.label(egui::RichText::new(label).strong());
            }
            egui::ComboBox::from_id_salt("player-fps").width(70.0).selected_text(format!("{} /s", self.fps)).show_ui(ui, |ui| {
                for f in [1.0, 2.0, 4.0, 8.0, 12.0, 24.0] {
                    ui.selectable_value(&mut self.fps, f, format!("{} frames a second", f));
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use og_engine::model::{Feature, Field, FieldType};

    #[test]
    fn the_frames_of_a_stream_are_played_one_at_a_time() {
        let mut t =
            Table { crs: Some(3006), fields: vec![Field::new("frame", FieldType::Int), Field::new("frame_time", FieldType::Text)], ..Default::default() };
        for (fr, x) in [(0, 0.0), (0, 10.0), (1, 20.0), (2, 30.0)] {
            t.features.push(Feature {
                attrs: vec![Value::Int(fr), Value::Text(format!("10:0{}", fr))],
                geom: Some(geo::Geometry::Point(geo::Point::new(x, 0.0))),
                z: None,
            });
        }
        let t = Arc::new(t);
        let ctx = egui::Context::default();
        let mut p = Player::default();
        // First the whole, then the frames.
        assert_eq!(p.frame_of(Some(t.clone()), &ctx).unwrap().len(), 4);
        assert!(p.active());
        assert_eq!(p.frame_of(Some(t.clone()), &ctx).unwrap().len(), 2);
        p.at = 2;
        let f = p.frame_of(Some(t.clone()), &ctx).unwrap();
        assert_eq!(f.len(), 1);
        assert_eq!(p.label(), "10:02");
        assert_eq!(p.extent.unwrap().0, [0.0, 0.0, 30.0, 0.0]);
        // A stream without frames is shown as it is.
        let plain = Arc::new(Table::default());
        assert!(Arc::ptr_eq(&p.frame_of(Some(plain.clone()), &ctx).unwrap(), &plain));
        assert!(!p.active());
    }
}
