//! The rows of the layers of Draw map, the GeoSpatial PDF and the QGIS project: colours, rasters,
//! values, labels and icons.

use super::*;

/// A colour as egui has it.
/// A colour as a code, #rrggbb, or #rrggbbaa when it is not opaque: as QGIS writes them.
pub(crate) fn colour_code(c: [u8; 4]) -> String {
    if c[3] == 255 {
        format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
    } else {
        format!("#{:02x}{:02x}{:02x}{:02x}", c[0], c[1], c[2], c[3])
    }
}

/// A colour from a code: #rrggbb, #rrggbbaa or #rgb, with or without #.
pub(crate) fn parse_colour_code(text: &str) -> Option<[u8; 4]> {
    let t = text.trim().trim_start_matches('#');
    let hex = |s: &str| u8::from_str_radix(s, 16).ok();
    match t.len() {
        3 => {
            let v: Vec<u8> = t.chars().map(|ch| hex(&format!("{}{}", ch, ch))).collect::<Option<_>>()?;
            Some([v[0], v[1], v[2], 255])
        }
        6 | 8 => {
            let v: Vec<u8> = (0..t.len()).step_by(2).map(|k| t.get(k..k + 2).and_then(hex)).collect::<Option<_>>()?;
            Some([v[0], v[1], v[2], v.get(3).copied().unwrap_or(255)])
        }
        _ => None,
    }
}

/// The colour last copied with the secondary button on a colour, to paste on another.
pub(super) const COPIED_COLOUR: &str = "ographis-copied-colour";

/// A button of a colour. A click opens the colour picker with the code of the colour, which
/// can be typed, such as #80d3ff; the secondary button copies the colour or pastes the one
/// copied. Gives whether the colour changed.
pub(crate) fn colour_button(ui: &mut Ui, c: &mut [u8; 4]) -> bool {
    let before = *c;
    let (rect, r) = ui.allocate_exact_size(egui::vec2(34.0, 18.0), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let stroke = if r.hovered() { ui.visuals().widgets.hovered.fg_stroke } else { ui.visuals().widgets.inactive.bg_stroke };
        ui.painter().rect(rect, 3.0, to_color(*c), stroke, egui::StrokeKind::Inside);
    }
    let r = r.on_hover_text(format!("{}. Click to choose, or type its code. The secondary button copies it or pastes a copied one", colour_code(*c)));
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::ColorButton, true, colour_code(before)));
    let code_id = r.id.with("code");
    egui::Popup::from_toggle_button_response(&r).id(r.id.with("picker")).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        let mut col = to_color(*c);
        if egui::color_picker::color_picker_color32(ui, &mut col, egui::color_picker::Alpha::OnlyBlend) {
            let [r, g, b, a] = col.to_srgba_unmultiplied();
            *c = [r, g, b, a];
            ui.data_mut(|d| d.remove::<String>(code_id));
        }
        ui.horizontal(|ui| {
            ui.label("Code");
            let mut text: String = ui.data(|d| d.get_temp(code_id)).unwrap_or_else(|| colour_code(*c));
            let edit = ui
                .add(TextEdit::singleline(&mut text).desired_width(90.0).hint_text("#80d3ff"))
                .on_hover_text("As in QGIS: #rrggbb, or #rrggbbaa with how opaque it is");
            if edit.changed() {
                if let Some(v) = parse_colour_code(&text) {
                    *c = v;
                }
                ui.data_mut(|d| d.insert_temp(code_id, text.clone()));
            }
            if edit.lost_focus() {
                ui.data_mut(|d| d.remove::<String>(code_id));
            }
            if parse_colour_code(&text).is_none() {
                ui.label(RichText::new("not a colour").small().color(ui.visuals().warn_fg_color));
            }
        });
    });
    let copied_id = egui::Id::new(COPIED_COLOUR);
    r.context_menu(|ui| {
        let copied: Option<[u8; 4]> = ui.ctx().data(|d| d.get_temp(copied_id));
        if ui.button("Copy colour").clicked() {
            let v = *c;
            ui.ctx().data_mut(|d| d.insert_temp(copied_id, v));
            ui.ctx().copy_text(colour_code(v));
            ui.close();
        }
        let paste = copied.map_or("Paste colour".to_string(), |v| format!("Paste colour {}", colour_code(v)));
        if ui.add_enabled(copied.is_some(), egui::Button::new(paste)).clicked() {
            if let Some(v) = copied {
                *c = v;
            }
            ui.close();
        }
    });
    *c != before
}

pub(super) fn to_color(c: [u8; 4]) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}

/// The layers of Draw map: one for each stream connected to its port, top first, each with
/// whether it is drawn, its colours and sizes, and arrows for the order. Once something is
/// changed the whole list is stored.
#[allow(clippy::too_many_arguments)]
pub(super) fn map_layer_rows(
    ui: &mut Ui,
    node: &mut GNode,
    spec: &ParamSpec,
    connected: &[(String, String)],
    pal: &Palette,
    stream_fields: &dyn Fn(&str) -> Vec<(String, bool)>,
    stream_raster: &dyn Fn(&str) -> Option<og_engine::rasterlook::RasterInfo>,
    (base, relative): (&std::path::Path, bool),
) -> bool {
    use og_engine::nodes::{arrange_layers, map_layers, map_layers_json};
    if connected.is_empty() {
        ui.label(RichText::new("Connect the streams to draw to Layers on the node. Each connection is a layer.").small().color(pal.muted));
        return false;
    }
    let keys: Vec<String> = connected.iter().map(|c| c.0.clone()).collect();
    let named = matches!(node.kind.as_str(), "LayeredPdfWriter" | "QgisProjectWriter" | "WebMapWriter" | "SldWriter");
    // QGIS, the web map and the styles draw by values and labels, as Draw map does; the PDF
    // does not.
    let qgis = matches!(node.kind.as_str(), "QgisProjectWriter" | "WebMapWriter" | "SldWriter");
    let place = match node.kind.as_str() {
        "QgisProjectWriter" => "QGIS",
        "SldWriter" => "GeoServer",
        "WebMapWriter" => "the web map",
        _ => "the PDF",
    };
    let stored = map_layers(&node.params);
    let mut rows = arrange_layers(&stored, &keys);
    let before = rows.clone();
    let count = rows.len();
    let mut moved: Option<(usize, usize)> = None;
    // A layer dragged by its handle and let go over another: (from, to).
    let mut dropped: Option<(usize, usize)> = None;
    let copied_id = egui::Id::new(COPIED_COLOUR);
    for (i, row) in rows.iter_mut().enumerate() {
        let label = connected.iter().find(|c| c.0 == row.from).map_or(row.from.as_str(), |c| c.1.as_str());
        let frame = egui::Frame::new().fill(pal.bg).corner_radius(4).inner_margin(egui::Margin::symmetric(6, 4)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                // The handle to drag the layer by, to another place in the list.
                ui.dnd_drag_source(egui::Id::new(("layer-drag", spec.key, i)), i, |ui| {
                    // Six dots, drawn, so that they look the same whatever the font holds.
                    let (r, resp) = ui.allocate_exact_size(egui::vec2(10.0, 16.0), egui::Sense::hover());
                    for k in 0..6 {
                        let (cx, cy) = (r.left() + 3.0 + (k % 2) as f32 * 4.0, r.center().y - 4.0 + (k / 2) as f32 * 4.0);
                        ui.painter().circle_filled(egui::pos2(cx, cy), 1.1, pal.muted);
                    }
                    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, "Drag handle"));
                    resp.on_hover_cursor(egui::CursorIcon::Grab);
                })
                .response
                .on_hover_text("Drag to move the layer up or down in the list");
                ui.add_space(4.0);
                if symbol(ui, "▲", i > 0, "Move up: drawn above the layer over it") {
                    moved = Some((i, i - 1));
                }
                if symbol(ui, "▼", i + 1 < count, "Move down: drawn under the layer below it") {
                    moved = Some((i, i + 1));
                }
                ui.add_space(4.0);
                ui.checkbox(&mut row.show, "").on_hover_text(if named { format!("On or off when {} opens it", place) } else { "Drawn or not".to_string() });
                // The name of the layer: in the PDF, or in the legend of the map. The name of
                // the stream until another is given.
                let what = if named { format!("The name of the layer in {}", place) } else { "The name of the layer in the legend".to_string() };
                let colour = if row.show { pal.ink } else { pal.muted };
                ui.add(TextEdit::singleline(&mut row.name).id_salt(("layer-name", i)).hint_text(label).text_color(colour).desired_width(ui.available_width()))
                    .on_hover_text(format!("{}. Empty gives {}", what, label))
                    // Screen readers, and the tests, know the field by the layer it names.
                    .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, label));
            });
            // A style made in QGIS, read each time the model runs: it takes the place of what
            // is set below. Shown once one is chosen, with the button beside the point size.
            if (!named || qgis) && !row.qml.trim().is_empty() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(RichText::new("QGIS style").small().color(pal.muted));
                    if symbol(ui, "×", true, "No QGIS style: the settings below decide the look") {
                        row.qml.clear();
                    }
                    if ui.small_button("…").on_hover_text("Choose another style saved in QGIS (.qml)").clicked() {
                        if let Some(p) = pick_qml(base) {
                            row.qml = if relative { super::relative_to(base, &p) } else { p.to_string_lossy().into_owned() };
                        }
                    }
                    ui.add(TextEdit::singleline(&mut row.qml).id_salt(("layer-qml", i)).desired_width(ui.available_width()))
                        .on_hover_text("A .qml saved in QGIS. It is read each time the model runs, and its colours, classes, labels and scales take the place of the settings below, which fill in the rest")
                        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, "QGIS style"));
                });
            }
            // A raster is drawn by its cells, with settings of its own.
            let raster = if named { None } else { stream_raster(&row.from) };
            if let Some(info) = &raster {
                raster_rows(ui, &mut row.raster, info, &row.from, pal);
                // One opacity for the layer, kept as that of the raster.
                row.style.opacity = row.raster.opacity;
                return;
            }
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 2.0);
                // The secondary button on a colour copies it, and pastes a copied one on another.
                let menu = |r: egui::Response, value: &mut Option<[u8; 4]>| {
                    r.context_menu(|ui| {
                        let copied: Option<[u8; 4]> = ui.ctx().data(|d| d.get_temp(copied_id));
                        if ui.add_enabled(value.is_some(), egui::Button::new("Copy colour")).clicked() {
                            if let Some(c) = *value {
                                ui.ctx().data_mut(|d| d.insert_temp(copied_id, c));
                                ui.ctx().copy_text(format!("#{:02x}{:02x}{:02x}{:02x}", c[0], c[1], c[2], c[3]));
                            }
                            ui.close();
                        }
                        let paste = match copied {
                            Some(c) => format!("Paste colour #{:02x}{:02x}{:02x}", c[0], c[1], c[2]),
                            None => "Paste colour".to_string(),
                        };
                        if ui.add_enabled(copied.is_some(), egui::Button::new(paste)).clicked() {
                            *value = copied;
                            ui.close();
                        }
                    });
                };
                let colour = |ui: &mut Ui, value: &mut Option<[u8; 4]>, name: &str, hint: &str, fallback: [u8; 4]| {
                    let mut on = value.is_some();
                    let r = ui.checkbox(&mut on, name).on_hover_text(hint);
                    if r.changed() {
                        *value = if on { Some(fallback) } else { None };
                    }
                    menu(r, value);
                    if let Some(c) = value {
                        colour_button(ui, c);
                    }
                    ui.add_space(6.0);
                };
                let defaults = og_engine::mapdraw::LayerStyle::default_for(i);
                colour(ui, &mut row.style.fill, "Fill", "The colour of areas and points", defaults.fill.unwrap_or([0, 0, 0, 255]));
                colour(
                    ui,
                    &mut row.style.stroke,
                    "Line",
                    "The colour of lines, and of the outlines of areas and points",
                    defaults.stroke.unwrap_or([0, 0, 0, 255]),
                );
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(RichText::new("width").small().color(pal.muted));
                ui.add(egui::DragValue::new(&mut row.style.width).range(0.0..=50.0).speed(0.1).max_decimals(1))
                    .on_hover_text("Of lines and outlines, in pixels");
                ui.add_space(6.0);
                ui.label(RichText::new("point size").small().color(pal.muted));
                ui.add(egui::DragValue::new(&mut row.style.size).range(0.0..=100.0).speed(0.2).max_decimals(1))
                    .on_hover_text("The diameter of a point, in pixels");
                if (!named || qgis) && row.qml.trim().is_empty() {
                    ui.add_space(6.0);
                    if ui
                        .small_button("QGIS style…")
                        .on_hover_text("Use a style saved in QGIS (.qml) for this layer. It is read each time the model runs, so a change made in QGIS follows")
                        .clicked()
                    {
                        if let Some(p) = pick_qml(base) {
                            row.qml = if relative { super::relative_to(base, &p) } else { p.to_string_lossy().into_owned() };
                        }
                    }
                }
            });
            // How the lines are drawn: dashes, and an edge under them as on a road map.
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(RichText::new("line").small().color(pal.muted));
                let shown = og_engine::mapdraw::DASHES.iter().find(|d| d.0 == row.style.dash).map_or("Solid", |d| d.1);
                egui::ComboBox::from_id_salt(("dash", i)).selected_text(shown).width(110.0).show_ui(ui, |ui| {
                    for (key, name) in og_engine::mapdraw::DASHES {
                        ui.selectable_value(&mut row.style.dash, key.to_string(), *name);
                    }
                });
                ui.add_space(6.0);
                let mut edge = row.style.casing.is_some();
                if ui.checkbox(&mut edge, "Edge").on_hover_text("A wider line under each line, as the edge of a road").changed() {
                    row.style.casing = if edge { Some([0x55, 0x55, 0x55, 255]) } else { None };
                }
                if let Some(c) = &mut row.style.casing {
                    colour_button(ui, c);
                    ui.add(egui::DragValue::new(&mut row.style.casing_width).range(0.0..=20.0).speed(0.1).max_decimals(1))
                        .on_hover_text("How much wider than the line, in pixels on each side");
                }
            });
            // Arrow heads on the lines, such as on flows or one-way streets: in Draw map.
            if !named {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(RichText::new("arrows").small().color(pal.muted));
                    let shown = og_engine::mapdraw::ARROWS.iter().find(|d| d.0 == row.style.arrows).map_or("No arrows", |d| d.1);
                    egui::ComboBox::from_id_salt(("arrows", i))
                        .selected_text(shown)
                        .width(110.0)
                        .show_ui(ui, |ui| {
                            for (key, name) in og_engine::mapdraw::ARROWS {
                                ui.selectable_value(&mut row.style.arrows, key.to_string(), *name);
                            }
                        })
                        .response
                        .on_hover_text("A head on each line, the way it was drawn: from its first point to its last");
                    if !row.style.arrows.is_empty() {
                        ui.label(RichText::new("as long as").small().color(pal.muted));
                        ui.add(egui::DragValue::new(&mut row.style.arrow_size).range(1.0..=10.0).speed(0.1).max_decimals(1))
                            .on_hover_text("How long the head is, in widths of the line, but at least 7 pixels");
                        ui.label(RichText::new("widths").small().color(pal.muted));
                    }
                    ui.label(RichText::new("short by").small().color(pal.muted));
                    ui.add(egui::DragValue::new(&mut row.style.gap).range(0.0..=100.0).speed(0.2).max_decimals(1))
                        .on_hover_text("Lines stop this many pixels short of their ends, as flows short of the towns, so that the arrows show");
                });
                // How it is laid on what is under it, smoothed, and with a glow or a shadow.
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(RichText::new("laid on").small().color(pal.muted));
                    let shown = og_engine::mapdraw::BLENDS.iter().find(|d| d.0 == row.style.blend).map_or("Normal", |d| d.1);
                    egui::ComboBox::from_id_salt(("blend", i))
                        .selected_text(shown)
                        .width(90.0)
                        .show_ui(ui, |ui| {
                            for (key, name) in og_engine::mapdraw::BLENDS {
                                ui.selectable_value(&mut row.style.blend, key.to_string(), *name);
                            }
                        })
                        .response
                        .on_hover_text("Multiply lets shading or an aerial photo under it show through the colours, as in a map of relief");
                    ui.checkbox(&mut row.style.smooth, RichText::new("smooth").small())
                        .on_hover_text("Corners rounded off, so that coarse lines and areas look smooth");
                    let mut in_legend = !row.style.no_legend;
                    if ui
                        .checkbox(&mut in_legend, RichText::new("in legend").small())
                        .on_hover_text("Shown in the legend. Off for a layer that explains itself, such as a line a profile is drawn along")
                        .changed()
                    {
                        row.style.no_legend = !in_legend;
                    }
                    ui.checkbox(&mut row.style.waterlines, RichText::new("waterlines").small())
                        .on_hover_text("Thin lines along the shores of the areas, fading outwards, as water is drawn on old maps");
                    ui.checkbox(&mut row.style.waterlines_in, RichText::new("inside").small())
                        .on_hover_text("Thin lines inside the areas along their shores, fading inwards, as along the quays of a canal or a harbour");
                    ui.label(RichText::new("band").small().color(pal.muted)).on_hover_text(
                        "A band of this many pixels inside the edge of each area, in the colour of the edge, as along a border on a topographic map. 0: none",
                    );
                    ui.add(egui::DragValue::new(&mut row.style.band).range(0.0..=60.0).speed(0.2).max_decimals(1).suffix(" px"));
                });
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(RichText::new("around").small().color(pal.muted));
                    let shown = og_engine::mapdraw::GLOWS.iter().find(|d| d.0 == row.style.glow).map_or("Nothing", |d| d.1);
                    egui::ComboBox::from_id_salt(("glow", i))
                        .selected_text(shown)
                        .width(110.0)
                        .show_ui(ui, |ui| {
                            for (key, name) in og_engine::mapdraw::GLOWS {
                                ui.selectable_value(&mut row.style.glow, key.to_string(), *name);
                            }
                        })
                        .response
                        .on_hover_text("A soft glow around the features, or a shadow under them, to lift them from the map");
                    if !row.style.glow.is_empty() {
                        let default = if row.style.glow == "shadow" { [0x1e, 0x24, 0x2c, 255] } else { [255, 255, 255, 255] };
                        let mut c = row.style.glow_colour.unwrap_or(default);
                        if colour_button(ui, &mut c) {
                            row.style.glow_colour = Some(c);
                        }
                    }
                });
                // Drawn only at some scales, such as small roads from 1:50 000 and closer.
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(RichText::new("drawn from 1:").small().color(pal.muted));
                    ui.add(egui::DragValue::new(&mut row.style.scale_max).range(0.0..=1.0e9).speed(100.0).max_decimals(0))
                        .on_hover_text("The layer is drawn at this scale and closer. 0: at every scale");
                    ui.label(RichText::new("to 1:").small().color(pal.muted));
                    ui.add(egui::DragValue::new(&mut row.style.scale_min).range(0.0..=1.0e9).speed(100.0).max_decimals(0))
                        .on_hover_text("And not closer than this. 0: as close as you like");
                });
            }
            // A pattern over the fill of areas, and how much the layer covers what is under
            // it: in Draw map.
            if !named {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(RichText::new("pattern").small().color(pal.muted));
                    let shown = og_engine::mapdraw::PATTERNS.iter().find(|d| d.0 == row.style.pattern).map_or("No pattern", |d| d.1);
                    egui::ComboBox::from_id_salt(("pattern", i)).selected_text(shown).width(110.0).show_ui(ui, |ui| {
                        for (key, name) in og_engine::mapdraw::PATTERNS {
                            ui.selectable_value(&mut row.style.pattern, key.to_string(), *name);
                        }
                    });
                    if !row.style.pattern.is_empty() {
                        let mut own = row.style.pattern_colour.is_some();
                        if ui.checkbox(&mut own, "Colour").on_hover_text("A colour of its own. Without it, the colour of the line").changed() {
                            row.style.pattern_colour = if own { row.style.stroke.or(Some([0x33, 0x33, 0x33, 255])) } else { None };
                        }
                        if let Some(c) = &mut row.style.pattern_colour {
                            colour_button(ui, c);
                        }
                        ui.label(RichText::new("every").small().color(pal.muted));
                        ui.add(egui::DragValue::new(&mut row.style.pattern_every).range(2.0..=100.0).speed(0.2).max_decimals(1))
                            .on_hover_text("The space between the lines or dots, in pixels");
                    }
                });
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(RichText::new("opacity").small().color(pal.muted));
                    let mut pct = (row.style.opacity * 100.0).round();
                    if ui
                        .add(egui::Slider::new(&mut pct, 0.0..=100.0).suffix(" %").step_by(5.0))
                        .on_hover_text("How much the layer covers what is under it, such as a background map")
                        .changed()
                    {
                        row.style.opacity = pct / 100.0;
                        row.raster.opacity = row.style.opacity;
                    }
                });
            }

            // Drawing by the values of an attribute: Draw map and QGIS, not the PDF. Icons
            // only in Draw map.
            if !named || qgis {
                let fields = stream_fields(&row.from);
                theme_rows(ui, &mut row.theme, &row.from, &fields, pal);
                label_rows(ui, &mut row.labels, &row.from, &fields, pal);
                if !named {
                    icon_rows(ui, &mut row.icon, &row.from, &fields, pal);
                    chart_rows(ui, &mut row.chart, &row.from, &fields, pal);
                    // Contours: index contours heavier and named, for layers with heights.
                    let heights = fields.iter().any(|f| {
                        let f = f.0.to_lowercase();
                        ["height", "elevation", "elev", "z", "höjd", "hojd", "level", "contour"].contains(&f.as_str())
                    });
                    if heights || !row.style.index_by.is_empty() {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            ui.label(RichText::new("index contours by").small().color(pal.muted))
                                .on_hover_text("Contours: the lines whose height is a whole number of the step are drawn heavier, and only they are named");
                            attribute_pick(ui, ("index-by", &row.from), &mut row.style.index_by, &fields, true, 90.0);
                            if !row.style.index_by.is_empty() {
                                ui.label(RichText::new("every").small().color(pal.muted));
                                ui.add(egui::DragValue::new(&mut row.style.index_every).range(0.0..=100000.0).speed(1.0).max_decimals(2));
                            }
                        });
                    }
                    finer_rows(ui, &mut row.style, &row.from, &fields, pal);
                }
            }
        });
        // A layer dragged over this one: a line shows where it goes, above or below.
        let r = &frame.response;
        if let (Some(from), Some(p)) = (r.dnd_hover_payload::<usize>(), ui.ctx().pointer_hover_pos()) {
            if *from != i {
                let below = p.y > r.rect.center().y;
                let y = if below { r.rect.bottom() + 1.0 } else { r.rect.top() - 1.0 };
                ui.painter().hline(r.rect.x_range(), y, egui::Stroke::new(2.0, pal.accent));
            }
        }
        if let (Some(from), Some(p)) = (r.dnd_release_payload::<usize>(), ui.ctx().pointer_interact_pos()) {
            if *from != i {
                let below = p.y > r.rect.center().y;
                // The place in the list without the dragged layer.
                let mut to = if below { i + 1 } else { i };
                if *from < to {
                    to -= 1;
                }
                dropped = Some((*from, to));
            }
        }
        ui.add_space(2.0);
    }
    if let Some((a, b)) = moved {
        rows.swap(a, b);
    }
    if let Some((from, to)) = dropped {
        let layer = rows.remove(from);
        rows.insert(to.min(rows.len()), layer);
    }
    // Nothing changed: the list stays as it is stored, or not stored at all.
    if rows == before {
        return false;
    }
    node.params.insert(spec.key.to_string(), map_layers_json(&rows));
    true
}

/// A style saved in QGIS, chosen in a window.
fn pick_qml(base: &std::path::Path) -> Option<std::path::PathBuf> {
    rfd::FileDialog::new().set_directory(base).add_filter("QGIS style", &["qml"]).pick_file()
}

/// How a layer of Draw map draws a raster: a picture as it is; a grid by a colour ramp, a
/// colour for each value, or as relief; and how see-through.
pub(super) fn raster_rows(ui: &mut Ui, r: &mut og_engine::rasterlook::RasterSpec, info: &og_engine::rasterlook::RasterInfo, from: &str, pal: &Palette) {
    use og_engine::rasterlook::{class_colour, value_text};
    if !info.image {
        const MODES: &[(&str, &str)] = &[
            ("", "By its values"),
            ("ramp", "Colour ramp"),
            ("classes", "A colour for each value"),
            ("shade", "Grey relief, as heights"),
            ("soft", "Soft grey relief, lit from several sides"),
            ("relief", "Heights in colours, with relief"),
            ("swiss", "Swiss relief: hazy lowland, clear heights"),
            ("hachures", "Hachures: strokes down the slopes"),
            ("hachure_rows", "Hachures in rows, from contour to contour, as engraved"),
            ("molehills", "Hills seen from the side, as on old maps"),
            ("texture", "Texture shading: ridges and valleys as a web"),
            ("depths", "Land and sea: heights above 0, depths in blues below"),
            ("seafloor", "Sea floor: depths in blues with relief, land as paper"),
            ("sea", "The sea alone: depths in blues with relief, land see-through"),
            ("landsea", "Land and sea in a colour each, both with relief"),
            ("bands", "Steps: a colour from each value to the next"),
            ("paper", "Steps as layers of paper, with soft shadows"),
        ];
        let auto = if info.classes.is_some() { "classes" } else { "ramp" };
        let shown = MODES.iter().find(|m| m.0 == r.mode).map_or("By its values", |m| m.1);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Draw as").small().color(pal.muted));
            egui::ComboBox::from_id_salt(("raster-mode", from)).selected_text(shown).width(190.0).show_ui(ui, |ui| {
                for (v, l) in MODES {
                    ui.selectable_value(&mut r.mode, v.to_string(), *l);
                }
            });
        });
        let mode = if r.mode.is_empty() { auto } else { r.mode.as_str() };
        match mode {
            "classes" => {
                // Each value, with its colour, whether it is drawn, and its name in the legend.
                let mut values: Vec<f64> = info.classes.clone().unwrap_or_default();
                for (v, _, _) in &r.colors {
                    if let Some(v) = og_engine::model::parse_number(v) {
                        if !values.contains(&v) {
                            values.push(v);
                        }
                    }
                }
                values.sort_by(f64::total_cmp);
                if values.is_empty() {
                    ui.label(RichText::new("Run the model, and the values of the raster are listed here.").small().color(pal.muted));
                }
                for (k, v) in values.iter().enumerate() {
                    let text = value_text(*v);
                    let at = r.colors.iter().position(|c| og_engine::model::parse_number(&c.0) == Some(*v));
                    let (colour, label) = match at {
                        Some(i) => (og_engine::mapdraw::parse_color(&r.colors[i].1).ok().unwrap_or(Some(class_colour(k))), r.colors[i].2.clone()),
                        None => (Some(class_colour(k)), String::new()),
                    };
                    let (mut on, mut c, mut name) = (colour.is_some(), colour.unwrap_or(class_colour(k)), label);
                    let mut changed = false;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        changed |= ui
                            .checkbox(&mut on, RichText::new(&text).monospace())
                            .on_hover_text("Drawn or not: a value that is not drawn lets the map under it show")
                            .changed();
                        if on {
                            changed |= colour_button(ui, &mut c);
                        }
                        changed |= ui
                            .add(TextEdit::singleline(&mut name).id_salt(("raster-class", from, k)).hint_text("name in the legend").desired_width(120.0))
                            .on_hover_text(format!("What {} stands for, such as Seen. Empty shows the value", text))
                            .changed();
                    });
                    if changed {
                        let colour = if on { og_engine::mapdraw::color_text(Some(c)) } else { "none".to_string() };
                        match at {
                            Some(i) => r.colors[i] = (text.clone(), colour, name),
                            None => r.colors.push((text.clone(), colour, name)),
                        }
                    }
                }
            }
            "seafloor" | "landsea" => {
                // The colours of the land, and of the sea for land and sea, kept in the ramp.
                let defaults: &[[u8; 4]] = if mode == "landsea" { &[[0xec, 0xdc, 0xc6, 255], [0x8e, 0xd2, 0xd2, 255]] } else { &[[0xee, 0xe7, 0xd7, 255]] };
                let mut own: Vec<[u8; 4]> = r.ramp.split([' ', ',', ';']).filter_map(|t| og_engine::mapdraw::parse_color(t.trim()).ok().flatten()).collect();
                own.resize(defaults.len().max(own.len()), [0, 0, 0, 255]);
                for (k, d) in defaults.iter().enumerate() {
                    if r.ramp.split([' ', ',', ';']).filter(|t| !t.trim().is_empty()).count() <= k {
                        own[k] = *d;
                    }
                }
                let mut changed = false;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(RichText::new("Land").small().color(pal.muted));
                    changed |= colour_button(ui, &mut own[0]);
                    if mode == "landsea" {
                        ui.label(RichText::new("Sea").small().color(pal.muted));
                        changed |= colour_button(ui, &mut own[1]);
                    }
                });
                if changed {
                    r.ramp = own[..defaults.len()].iter().map(|c| og_engine::mapdraw::color_text(Some(*c))).collect::<Vec<_>>().join(" ");
                }
            }
            "bands" | "paper" => {
                // Each step: from a value up to the next, its colour and its name in the legend.
                if r.colors.is_empty() {
                    ui.label(
                        RichText::new("Empty: the depths of an atlas, at 200 m, 1 000 m and every 1 000 m down, from pale lilac through blues to black; or six even steps")
                            .small()
                            .color(pal.muted),
                    );
                }
                let mut remove = None;
                for (k, (v, c, name)) in r.colors.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        ui.label(RichText::new("from").small().color(pal.muted));
                        ui.add(TextEdit::singleline(v).id_salt(("raster-step", from, k)).hint_text("-200").desired_width(60.0));
                        let mut col = og_engine::mapdraw::parse_color(c).ok().flatten().unwrap_or([0xa9, 0xbd, 0xdc, 255]);
                        if colour_button(ui, &mut col) {
                            *c = og_engine::mapdraw::color_text(Some(col));
                        }
                        ui.add(TextEdit::singleline(name).id_salt(("raster-step-name", from, k)).hint_text("name in the legend").desired_width(110.0));
                        if ui.small_button("×").on_hover_text("Remove this step").clicked() {
                            remove = Some(k);
                        }
                    });
                }
                if let Some(k) = remove {
                    r.colors.remove(k);
                }
                ui.horizontal(|ui| {
                    if ui.small_button("Add a step").clicked() {
                        r.colors.push((String::new(), "#a9bddc".into(), String::new()));
                    }
                    if r.colors.is_empty() && ui.small_button("Start from the depths of an atlas").clicked() {
                        r.colors = og_engine::rasterlook::DEPTH_STEPS
                            .iter()
                            .map(|(v, c, n)| {
                                let v = if v.is_finite() { value_text(*v) } else { "-1000000".into() };
                                (v, og_engine::mapdraw::color_text(Some([c[0], c[1], c[2], 255])), n.to_string())
                            })
                            .collect();
                    }
                });
            }
            "ramp" => {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Colours").small().color(pal.muted));
                    let shown = if r.ramp == "own" {
                        "Colours of my own"
                    } else {
                        og_engine::thematic::RAMPS.iter().find(|x| x.0 == r.ramp).map_or("Yellow to blue", |x| x.1)
                    };
                    egui::ComboBox::from_id_salt(("raster-ramp", from)).selected_text(shown).width(150.0).show_ui(ui, |ui| {
                        for (v, l, _) in og_engine::thematic::RAMPS {
                            ui.selectable_value(&mut r.ramp, v.to_string(), *l);
                        }
                        ui.selectable_value(&mut r.ramp, "own".to_string(), "Colours of my own")
                            .on_hover_text("A colour at each value of your own, such as greens in the valleys and white on the tops, blended between them");
                    });
                });
                if r.ramp == "own" {
                    // Each stop: a value, its colour and its name in the legend.
                    let mut remove = None;
                    for (k, (v, c, name)) in r.colors.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            ui.label(RichText::new("at").small().color(pal.muted));
                            ui.add(TextEdit::singleline(v).id_salt(("raster-stop", from, k)).hint_text("1500").desired_width(60.0));
                            let mut col = og_engine::mapdraw::parse_color(c).ok().flatten().unwrap_or([0xe3, 0xec, 0xd3, 255]);
                            if colour_button(ui, &mut col) {
                                *c = og_engine::mapdraw::color_text(Some(col));
                            }
                            ui.add(TextEdit::singleline(name).id_salt(("raster-stop-name", from, k)).hint_text("name in the legend").desired_width(110.0));
                            if ui.small_button("×").on_hover_text("Remove this colour").clicked() {
                                remove = Some(k);
                            }
                        });
                    }
                    if let Some(k) = remove {
                        r.colors.remove(k);
                    }
                    if ui.small_button("Add a colour").clicked() {
                        let (lo, hi) = info.range.unwrap_or((0.0, 1.0));
                        let v = if r.colors.is_empty() { lo } else { hi };
                        r.colors.push((value_text((v * 100.0).round() / 100.0), "#e3ecd3".into(), String::new()));
                    }
                    if r.colors.len() < 2 {
                        ui.label(RichText::new("At least two colours, each at a value").small().color(pal.muted));
                    }
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let (lo, hi) = info.range.unwrap_or((0.0, 1.0));
                    let edit = |ui: &mut Ui, v: &mut Option<f64>, hint: f64, id: &str| {
                        let mut t = v.map(value_text).unwrap_or_default();
                        let resp =
                            ui.add(TextEdit::singleline(&mut t).id_salt((id, from)).hint_text(value_text((hint * 100.0).round() / 100.0)).desired_width(70.0));
                        if resp.changed() {
                            *v = og_engine::model::parse_number(&t);
                        }
                    };
                    ui.label(RichText::new("from").small().color(pal.muted));
                    edit(ui, &mut r.min, lo, "raster-min");
                    ui.label(RichText::new("to").small().color(pal.muted));
                    edit(ui, &mut r.max, hi, "raster-max");
                })
                .response
                .on_hover_text("The values at the ends of the colours. Empty takes the smallest and the largest");
            }
            _ => {}
        }
        // Marks on heights, as on a printed map or a sea chart: each 0 for none.
        let m = &mut r.marks;
        ui.checkbox(&mut r.smooth, RichText::new("smooth between the cells").small()).on_hover_text(
            "Where the cells are larger than the pixels: values of a ramp read between the cells, and the edges of classes curved rather than squares",
        );
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(RichText::new("cliffs steeper than").small().color(pal.muted))
                .on_hover_text("Slopes steeper than this drawn as cliffs: a line along the top with teeth down the slope. 0: none");
            ui.add(egui::DragValue::new(&mut m.cliffs).range(0.0..=89.0).speed(0.5).max_decimals(0).suffix("°"));
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(RichText::new("heights of").small().color(pal.muted))
                .on_hover_text("The heights of at most this many tops, with a dot, the most marked first: each the highest point for some way around, rising clearly over it. 0: none");
            ui.add(egui::DragValue::new(&mut m.spot_heights).range(0..=1000).speed(0.2));
            ui.label(RichText::new("tops, depths every").small().color(pal.muted))
                .on_hover_text("Depths over the water, values below 0, about this many pixels apart: the shallowest in each square, rounded down, as on a sea chart. 0: none");
            ui.add(egui::DragValue::new(&mut m.spot_depths).range(0.0..=2000.0).speed(1.0).max_decimals(0).suffix(" px"));
        });
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.label(RichText::new("Only above").small().color(pal.muted))
            .on_hover_text("Cells at or below this value are not drawn, such as the sea of a grid of heights. Empty: all of them");
        let mut t = r.above.map(value_text).unwrap_or_default();
        if ui.add(TextEdit::singleline(&mut t).id_salt(("raster-above", from)).desired_width(70.0)).changed() {
            r.above = og_engine::model::parse_number(&t);
        }
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new("Opacity").small().color(pal.muted));
        let mut pct = (r.opacity * 100.0).round();
        if ui.add(egui::Slider::new(&mut pct, 0.0..=100.0).suffix(" %").step_by(5.0)).on_hover_text("How much it covers what is under it").changed() {
            r.opacity = pct / 100.0;
        }
    });
}

/// How a layer of Draw map shows the values of its features: size, colour, order, arrows,
/// heatmap and clusters, folded in under "Values" until it is used.
/// The colours of one's own of a layer's values: a value, its colour and its name in the
/// legend for each, in the order of the legend; "other" for the values none of them has.
fn own_colour_rows(ui: &mut Ui, t: &mut og_engine::thematic::ThemeSpec, from: &str, pal: &Palette) {
    use og_engine::thematic::{ClassKey, OwnClass};
    let mut remove = None;
    for (k, c) in t.own.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let mut value = match &c.key {
                ClassKey::Value(v) => v.clone(),
                ClassKey::Other => "other".to_string(),
                ClassKey::Range(lo, hi) if lo == hi => og_engine::rasterlook::value_text(*lo),
                _ => String::new(),
            };
            if ui.add(TextEdit::singleline(&mut value).id_salt(("own-value", from, k)).hint_text("value").desired_width(70.0)).changed() {
                c.key = if value.eq_ignore_ascii_case("other") { ClassKey::Other } else { ClassKey::Value(value) };
            }
            colour_button(ui, &mut c.colour);
            ui.add(TextEdit::singleline(&mut c.label).id_salt(("own-name", from, k)).hint_text("name in the legend").desired_width(150.0));
            if ui.small_button("×").on_hover_text("Remove this colour").clicked() {
                remove = Some(k);
            }
        });
    }
    if let Some(k) = remove {
        t.own.remove(k);
    }
    ui.horizontal(|ui| {
        if ui.small_button("Add a colour").clicked() {
            t.own.push(OwnClass { key: ClassKey::Value(String::new()), colour: [0xa9, 0xbd, 0xdc, 255], label: String::new() });
        }
        ui.label(RichText::new("in the order of the legend; other for the rest").small().color(pal.muted));
    });
}

pub(super) fn theme_rows(ui: &mut Ui, t: &mut og_engine::thematic::ThemeSpec, from: &str, fields: &[(String, bool)], pal: &Palette) {
    let on = !t.is_off();
    let title = if on { "Values · in use" } else { "Values" };
    egui::CollapsingHeader::new(RichText::new(title).small().color(if on { pal.accent } else { pal.muted })).id_salt(("theme", from)).default_open(on).show(
        ui,
        |ui| {
            if fields.is_empty() {
                ui.label(RichText::new("Run the model, and the attributes of this layer can be chosen.").small().color(pal.muted));
            }
            let pick = |ui: &mut Ui, id: &str, value: &mut String, numbers_only: bool| {
                let shown = if value.is_empty() { "None".to_string() } else { value.clone() };
                egui::ComboBox::from_id_salt((id, from)).selected_text(shown).width(150.0).show_ui(ui, |ui| {
                    ui.selectable_value(value, String::new(), "None");
                    for (f, num) in fields {
                        if *num || !numbers_only {
                            ui.selectable_value(value, f.clone(), f);
                        }
                    }
                });
            };
            ui.horizontal(|ui| {
                ui.label(RichText::new("Size by").small().color(pal.muted)).on_hover_text("Points get larger with the value: the area of the point follows it");
                pick(ui, "size-by", &mut t.size_by, true);
            });
            if !t.size_by.is_empty() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(RichText::new("from").small().color(pal.muted));
                    ui.add(egui::DragValue::new(&mut t.size_min).range(1.0..=200.0).speed(0.2).max_decimals(1));
                    ui.label(RichText::new("to").small().color(pal.muted));
                    ui.add(egui::DragValue::new(&mut t.size_max).range(1.0..=300.0).speed(0.2).max_decimals(1));
                    ui.label(RichText::new("pixels").small().color(pal.muted));
                    ui.checkbox(&mut t.nested, RichText::new("within each other").small())
                        .on_hover_text("The sizes in the legend as circles standing within each other, each with its value");
                });
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new("Colour by").small().color(pal.muted))
                    .on_hover_text("A colour after the value: classes of a number, or a colour per text. For areas, a choropleth map");
                pick(ui, "color-by", &mut t.color_by, false);
            });
            if !t.color_by.is_empty() {
                let numeric = fields.iter().find(|f| f.0 == t.color_by).is_none_or(|f| f.1) && t.ramp != "categories" && t.ramp != "as_written";
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let own = og_engine::thematic::own_ramp(&t.ramp);
                    let shown = if t.ramp == "categories" {
                        "A colour per value"
                    } else if t.ramp == "as_written" {
                        "The colours written in it"
                    } else if own.is_some() {
                        "Between two colours"
                    } else if og_engine::thematic::own_stops(&t.ramp).is_some() {
                        "Colours of my own in turn"
                    } else {
                        og_engine::thematic::RAMPS.iter().find(|r| r.0 == t.ramp).map_or("Blues", |r| r.1)
                    };
                    egui::ComboBox::from_id_salt(("ramp", from)).selected_text(shown).width(130.0).show_ui(ui, |ui| {
                        for (v, l, _) in og_engine::thematic::RAMPS {
                            ui.selectable_value(&mut t.ramp, v.to_string(), *l);
                        }
                        if ui.selectable_label(own.is_some(), "Between two colours").on_hover_text("A ramp of your own, from a light colour to a dark one").clicked() && own.is_none() {
                            t.ramp = "#fff5eb,#7f2704".to_string();
                        }
                        ui.selectable_value(&mut t.ramp, "categories".to_string(), "A colour per value");
                        ui.selectable_value(&mut t.ramp, "as_written".to_string(), "The colours written in it")
                            .on_hover_text("For an attribute that holds colours as #rrggbb, such as colour in a CAD drawing");
                        ui.selectable_value(&mut t.ramp, "own".to_string(), "Colours of my own")
                            .on_hover_text("A colour and a name in the legend for each value, in the order of the legend, such as the periods of a geological map");
                    });
                    // The two colours of a ramp of one's own.
                    if let Some((a, b)) = og_engine::thematic::own_ramp(&t.ramp) {
                        let mut a4 = [a[0], a[1], a[2], 255];
                        let mut b4 = [b[0], b[1], b[2], 255];
                        let ca = colour_button(ui, &mut a4);
                        ui.label(RichText::new("to").small().color(pal.muted));
                        let cb = colour_button(ui, &mut b4);
                        if ca || cb {
                            t.ramp = format!("#{:02x}{:02x}{:02x},#{:02x}{:02x}{:02x}", a4[0], a4[1], a4[2], b4[0], b4[1], b4[2]);
                        }
                    }
                    if t.ramp != "categories" && t.ramp != "as_written" && t.ramp != "own" {
                        ui.checkbox(&mut t.reverse, "the other way").on_hover_text("Dark for the smallest values and light for the largest");
                    }
                    if numeric {
                        let own_breaks = t.method == "breaks";
                        if !own_breaks {
                            ui.add(egui::DragValue::new(&mut t.classes).range(1..=12).speed(0.1)).on_hover_text("The number of classes");
                            ui.label(RichText::new("classes").small().color(pal.muted));
                        }
                        let methods = [("equal", "Equal intervals"), ("quantile", "As many in each"), ("natural", "Natural breaks"), ("breaks", "Breaks of my own")];
                        let shown = methods.iter().find(|m| m.0 == t.method).map_or("Equal intervals", |m| m.1);
                        egui::ComboBox::from_id_salt(("method", from)).selected_text(shown).width(130.0).show_ui(ui, |ui| {
                            for (v, l) in methods {
                                ui.selectable_value(&mut t.method, v.to_string(), l);
                            }
                        });
                        if own_breaks {
                            ui.add(egui::TextEdit::singleline(&mut t.breaks).hint_text("15, 30, 45, 60").desired_width(120.0)).on_hover_text(
                                "Where one class ends and the next begins. The first class holds all up to the first, the last all over the last, and all are in the legend",
                            );
                        } else {
                            ui.checkbox(&mut t.round_breaks, RichText::new("even numbers").small())
                                .on_hover_text("The limits of the classes rounded, as 1 000 – 2 000 rather than 1 237 – 2 191");
                        }
                    }
                    ui.checkbox(&mut t.histogram, RichText::new("bars in the legend").small())
                        .on_hover_text("Under the classes, a bar for each, as high as how many features it has");
                });
                if t.ramp == "own" || !t.own.is_empty() {
                    own_colour_rows(ui, t, from, pal);
                }
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if numeric {
                        ui.label(RichText::new("Unit").small().color(pal.muted)).on_hover_text("After the numbers in the legend, such as min in 15 – 30 min");
                        ui.add(egui::TextEdit::singleline(&mut t.unit).hint_text("min").desired_width(50.0));
                    }
                    ui.label(RichText::new("No value").small().color(pal.muted)).on_hover_text("The features without a value: their name in the legend and their colour");
                    ui.add(egui::TextEdit::singleline(&mut t.empty_label).hint_text("No value").desired_width(110.0));
                    let none = t.empty_colour.trim().eq_ignore_ascii_case("none");
                    if !none {
                        let mut c = og_engine::mapdraw::parse_color(t.empty_colour.trim()).ok().flatten().unwrap_or([0xd9, 0xd7, 0xcf, 255]);
                        if colour_button(ui, &mut c) {
                            t.empty_colour = format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]);
                        }
                    }
                    let mut hide = none;
                    if ui.checkbox(&mut hide, RichText::new("leave out").small()).on_hover_text("Not drawn, and not in the legend").changed() {
                        t.empty_colour = if hide { "none".to_string() } else { String::new() };
                    }
                });
                if numeric {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("and by").small().color(pal.muted)).on_hover_text(
                            "A second attribute: both in thirds, in a square of nine colours, as in a bivariate map. The ramp is then the nine colours",
                        );
                        pick(ui, "color-by2", &mut t.color_by2, true);
                    });
                    if !t.color_by2.is_empty() {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Colours").small().color(pal.muted)).on_hover_text("The square of nine colours of the bivariate map");
                            let schemes = og_engine::thematic::BIVARIATE_SCHEMES;
                            let shown = schemes.iter().find(|s| s.0 == t.bivariate).map_or(schemes[0].1, |s| s.1);
                            egui::ComboBox::from_id_salt(("bivariate", from)).selected_text(shown).width(130.0).show_ui(ui, |ui| {
                                for (key, words, _) in schemes {
                                    let picked = t.bivariate == *key || (t.bivariate.is_empty() && *key == "teal_pink");
                                    if ui.selectable_label(picked, *words).clicked() {
                                        t.bivariate = if *key == "teal_pink" { String::new() } else { key.to_string() };
                                    }
                                }
                            });
                        });
                    }
                }
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new("Dots by").small().color(pal.muted))
                    .on_hover_text("A dot for every so many of the value, strewn over each area, as in a dot density map");
                pick(ui, "dots-by", &mut t.dots_by, true);
                if !t.dots_by.is_empty() {
                    ui.label(RichText::new("a dot for").small().color(pal.muted));
                    ui.add(egui::DragValue::new(&mut t.dots_per).range(0.0..=1.0e9).speed(1.0).max_decimals(2))
                        .on_hover_text("0: a round number that gives about 2 000 dots");
                }
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("Order").small().color(pal.muted))
                    .on_hover_text("Which are drawn first, and so lie underneath. By the attribute of the size, or else of the colour");
                let orders = [("", "As they come"), ("large_below", "Largest underneath"), ("small_below", "Smallest underneath")];
                let shown = orders.iter().find(|o| o.0 == t.order).map_or("As they come", |o| o.1);
                egui::ComboBox::from_id_salt(("order", from)).selected_text(shown).width(150.0).show_ui(ui, |ui| {
                    for (v, l) in orders {
                        ui.selectable_value(&mut t.order, v.to_string(), l);
                    }
                });
            });
            if !t.order.is_empty() && t.size_by.is_empty() && t.color_by.is_empty() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("by").small().color(pal.muted));
                    pick(ui, "order-by", &mut t.order_by, true);
                });
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new("Arrows by").small().color(pal.muted))
                    .on_hover_text("Points become arrows the way of this attribute: degrees from north, clockwise, such as the direction of wind or a current. Their length is the size, which Size by can set by the speed");
                pick(ui, "arrow-by", &mut t.arrow_by, true);
            });
            if !t.arrow_by.is_empty() {
                ui.checkbox(&mut t.arrow_from, RichText::new("It says where it comes from, as for wind").small())
                    .on_hover_text("Wind from 270° comes from the west, so the arrow points east");
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new("Heatmap within").small().color(pal.muted))
                    .on_hover_text("Points become a heatmap: how many lie near each place, coloured by the ramp of Colour by, or yellow to red. 0 draws the points");
                ui.add(egui::DragValue::new(&mut t.heat).range(0.0..=300.0).speed(0.5).max_decimals(0));
                ui.label(RichText::new("pixels").small().color(pal.muted));
            });
            if t.heat > 0.0 {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("each counting as").small().color(pal.muted)).on_hover_text("Such as the number of people at an address. None: each point counts as one");
                    pick(ui, "heat-by", &mut t.heat_by, true);
                });
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new("Gather points within").small().color(pal.muted))
                    .on_hover_text("Points closer than this on the map are drawn as one, with their number in it. 0 draws every point");
                ui.add(egui::DragValue::new(&mut t.cluster).range(0.0..=200.0).speed(0.5).max_decimals(0));
                ui.label(RichText::new("pixels").small().color(pal.muted));
            });
        },
    );
}

/// A list of the attributes of a layer to choose one from, or none.
/// The finer craft of a layer, folded away: illuminated contours, widths by a value and
/// widening lines, areas faint by a value, bridges, tunnels, one-way streets and road signs.
fn finer_rows(ui: &mut Ui, st: &mut og_engine::mapdraw::LayerStyle, from: &str, fields: &[(String, bool)], pal: &Palette) {
    let set = st.tanaka
        || st.taper
        || !st.compass.is_empty()
        || !st.width_by.is_empty()
        || !st.alpha_by.is_empty()
        || !st.bridge_where.is_empty()
        || !st.tunnel_where.is_empty()
        || !st.oneway_where.is_empty()
        || !st.shield.is_empty();
    egui::CollapsingHeader::new(RichText::new("Finer").small().color(pal.muted)).id_salt(("finer", from)).default_open(set).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.checkbox(&mut st.tanaka, RichText::new("lit contours").small()).on_hover_text(
                "Areas between contours: their edges light towards the north-west and dark away from it, so that the land rises from the paper (Tanaka)",
            );
            ui.checkbox(&mut st.taper, RichText::new("widen along").small())
                .on_hover_text("Lines widen from where they begin to where they end, as rivers downstream");
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(RichText::new("points as").small().color(pal.muted)).on_hover_text(
                "Points as compass roses, as on an old chart, as large as the point size, with lines out from them over the map in the directions of the winds",
            );
            let kinds = [("", "points"), ("rose", "compass roses"), ("lines", "lines of the winds"), ("both", "roses and lines")];
            let shown = kinds.iter().find(|k| k.0 == st.compass).map_or("points", |k| k.1);
            egui::ComboBox::from_id_salt(("compass", from)).selected_text(shown).width(130.0).show_ui(ui, |ui| {
                for (v, t) in kinds {
                    ui.selectable_value(&mut st.compass, v.to_string(), t);
                }
            });
            if matches!(st.compass.as_str(), "lines" | "both") {
                let mut n = if st.compass_lines == 0 { 32 } else { st.compass_lines };
                if ui.add(egui::DragValue::new(&mut n).range(4..=128).speed(0.2).suffix(" lines")).changed() {
                    st.compass_lines = n;
                }
            }
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(RichText::new("width by").small().color(pal.muted))
                .on_hover_text("Lines as wide as a value, such as the order of a stream or the traffic on a road");
            attribute_pick(ui, ("width-by", from), &mut st.width_by, fields, true, 90.0);
            ui.label(RichText::new("faint by").small().color(pal.muted))
                .on_hover_text("Areas see-through by a value, faint where it is small, such as how many live there (value by alpha)");
            attribute_pick(ui, ("alpha-by", from), &mut st.alpha_by, fields, true, 90.0);
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(RichText::new("raised by").small().color(pal.muted)).on_hover_text(
                "Areas raised by the height in metres in this attribute, as buildings seen at a slant from the south, the walls lit from the west",
            );
            attribute_pick(ui, ("extrude-by", from), &mut st.extrude_by, fields, true, 90.0);
            if !st.extrude_by.is_empty() {
                ui.label(RichText::new("slant").small().color(pal.muted));
                ui.add(egui::DragValue::new(&mut st.extrude_scale).range(0.0..=10.0).speed(0.02).max_decimals(2))
                    .on_hover_text("How much of a metre of height is a metre up the map. 0: 0.6");
                ui.checkbox(&mut st.extrude_shadow, RichText::new("shadow").small())
                    .on_hover_text("A soft shadow of the buildings on the ground, to the south-east");
            }
        });
        for (label, value, hint, salt) in [
            ("bridges where", &mut st.bridge_where, "An expression, such as bridge = 1: drawn with dark edges and wings over the rest", "bridge-where"),
            ("tunnels where", &mut st.tunnel_where, "An expression, such as tunnel = 1: drawn dashed and pale", "tunnel-where"),
            ("one way where", &mut st.oneway_where, "An expression, such as oneway = 'yes': arrows along the line, the way it is drawn", "oneway-where"),
        ] {
            ui.horizontal(|ui| {
                ui.label(RichText::new(label).small().color(pal.muted)).on_hover_text(hint);
                ui.add(TextEdit::singleline(value).id_salt((salt, from)).hint_text("an expression").desired_width(ui.available_width()));
            });
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(RichText::new("road signs from").small().color(pal.muted))
                .on_hover_text("The number of the road in a sign along it: E roads in green, national roads in blue, others in white");
            attribute_pick(ui, ("shield", from), &mut st.shield, fields, false, 90.0);
            if !st.shield.is_empty() {
                ui.label(RichText::new("every").small().color(pal.muted));
                ui.add(egui::DragValue::new(&mut st.shield_every).range(60.0..=5000.0).speed(2.0).max_decimals(0).suffix(" px"));
            }
        });
    });
}

pub(super) fn attribute_pick(ui: &mut Ui, id: (&str, &str), value: &mut String, fields: &[(String, bool)], numbers_only: bool, width: f32) {
    let shown = if value.is_empty() { "None".to_string() } else { value.clone() };
    egui::ComboBox::from_id_salt(id).selected_text(shown).width(width).show_ui(ui, |ui| {
        ui.selectable_value(value, String::new(), "None");
        for (f, num) in fields {
            if *num || !numbers_only {
                ui.selectable_value(value, f.clone(), f);
            }
        }
    });
}

/// A colour that can be switched off, with a button to choose it.
pub(super) fn optional_colour(ui: &mut Ui, value: &mut Option<[u8; 4]>, name: &str, hint: &str, fallback: [u8; 4]) {
    let mut on = value.is_some();
    if ui.checkbox(&mut on, name).on_hover_text(hint).changed() {
        *value = if on { Some(fallback) } else { None };
    }
    if let Some(c) = value {
        colour_button(ui, c);
    }
}

/// How a layer of Draw map labels its features, folded in under "Labels" until it is used.
pub(super) fn label_rows(ui: &mut Ui, l: &mut og_engine::mapdraw::LabelSpec, from: &str, fields: &[(String, bool)], pal: &Palette) {
    let on = !l.text.trim().is_empty();
    let title = if on { "Labels · in use" } else { "Labels" };
    egui::CollapsingHeader::new(RichText::new(title).small().color(if on { pal.accent } else { pal.muted })).id_salt(("labels", from)).default_open(on).show(
        ui,
        |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Text").small().color(pal.muted)).on_hover_text("An attribute, or an expression such as name || ' ' || year");
                let mut chosen = if fields.iter().any(|f| f.0 == l.text) { l.text.clone() } else { String::new() };
                let before = chosen.clone();
                attribute_pick(ui, ("label-attr", from), &mut chosen, fields, false, 120.0);
                if chosen != before {
                    l.text = chosen;
                }
            });
            // Shift+Enter breaks the line: each line of the text is a line of the label.
            ui.add(
                TextEdit::multiline(&mut l.text)
                    .id_salt(("label-text", from))
                    .hint_text("an attribute or an expression")
                    .desired_rows(1)
                    .return_key(Some(egui::KeyboardShortcut::new(egui::Modifiers::SHIFT, egui::Key::Enter)))
                    .desired_width(ui.available_width()),
            )
            .on_hover_text("An attribute, or an expression such as name || ' ' || year. Shift+Enter starts a new line of the label, such as the name on one line and round(area_km2) || ' km²' on the next")
            .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, "Label text"));
            ui.horizontal(|ui| {
                ui.label(RichText::new("Placed").small().color(pal.muted));
                let places = [
                    ("auto", "Beside points, bending along lines"),
                    ("straight", "Beside points, straight along lines"),
                    ("center", "On the point, in the middle"),
                    ("xy", "At x and y from attributes"),
                ];
                let shown = places.iter().find(|p| p.0 == l.place).map_or(places[0].1, |p| p.1);
                egui::ComboBox::from_id_salt(("label-place", from)).selected_text(shown).width(170.0).show_ui(ui, |ui| {
                    for (v, t) in places {
                        ui.selectable_value(&mut l.place, v.to_string(), t);
                    }
                });
            });
            if l.place == "xy" {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("x").small().color(pal.muted));
                    attribute_pick(ui, ("label-x", from), &mut l.x_attr, fields, true, 90.0);
                    ui.label(RichText::new("y").small().color(pal.muted));
                    attribute_pick(ui, ("label-y", from), &mut l.y_attr, fields, true, 90.0);
                });
            }
            ui.horizontal(|ui| {
                ui.checkbox(&mut l.all, "All, also where they overlap")
                    .on_hover_text("Otherwise a label that would cover another, or reach outside the map, is left out");
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("Bold where").small().color(pal.muted))
                    .on_hover_text("An expression: the labels of the features where it is true are bold, such as kind = 'county seat'. Empty: as Bold says, for all");
                ui.add(TextEdit::singleline(&mut l.bold_where).id_salt(("label-bold-where", from)).hint_text("an expression").desired_width(ui.available_width()));
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("Capitals where").small().color(pal.muted))
                    .on_hover_text("An expression: the labels of the features where it is true are in capitals, such as population > 100000. Empty: as Capitals says, for all");
                ui.add(TextEdit::singleline(&mut l.upper_where).id_salt(("label-upper-where", from)).hint_text("an expression").desired_width(ui.available_width()));
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(RichText::new("areas from").small().color(pal.muted))
                    .on_hover_text("Areas fewer pixels across than this get no label, or one beside them with a line, if that is ticked. 0: every area");
                ui.add(egui::DragValue::new(&mut l.min_px).range(0.0..=2000.0).speed(0.5).max_decimals(0).suffix(" px"));
                ui.checkbox(&mut l.leaders, "beside, with a line").on_hover_text("A label that does not fit in its area is put beside it, with a thin line in to it");
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.checkbox(&mut l.make_way, "make way when there is no room")
                    .on_hover_text("A label that has no room is tried again on two lines, a little smaller, and shortened, before it is left out. The log names those left out");
                ui.label(RichText::new("shrink to").small().color(pal.muted))
                    .on_hover_text("A label that has no room is tried again smaller and smaller, down to letters this high, before it is left out. 0: not smaller");
                ui.add(egui::DragValue::new(&mut l.size_min).range(0.0..=200.0).speed(0.2).max_decimals(1).suffix(" px"));
                ui.checkbox(&mut l.border, "also along borders")
                    .on_hover_text("The names of areas also along the borders they share, inside each area, so that each border has the names of both sides, as on a printed map of parishes or municipalities");
            });
            if l.make_way {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Shortened").small().color(pal.muted))
                        .on_hover_text("Words and their short forms, used when a label still has no room, such as Norra=N., Södra=S., Sankt=S:t");
                    ui.add(TextEdit::singleline(&mut l.abbreviations).id_salt(("label-abbreviations", from)).hint_text("Norra=N., Sankt=S:t").desired_width(ui.available_width()));
                });
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.checkbox(&mut l.curved, "curved along long areas")
                    .on_hover_text("The names of long areas, such as lakes and valleys, along a gentle curve through the middle of the area");
                let classic = l.prefer == "classic";
                let mut c = classic;
                if ui.checkbox(&mut c, "corners first").on_hover_text("Labels of points tried first above to the right, then below to the right, above and below to the left, then beside").changed() {
                    l.prefer = if c { "classic".into() } else { String::new() };
                }
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(RichText::new("rank").small().color(pal.muted))
                    .on_hover_text("The highest rank is placed first: labels of a layer of rank 6 get their places before those of rank 2, whatever layer is on top. 0: by the order of the layers");
                ui.add(egui::DragValue::new(&mut l.rank).range(-100..=100).speed(0.1));
                ui.label(RichText::new("not again within").small().color(pal.muted))
                    .on_hover_text("A label is left out when the same words already stand this close, from this layer or one placed before it, such as a street named as its square. 0: always written");
                ui.add(egui::DragValue::new(&mut l.unique).range(0.0..=5000.0).speed(1.0).max_decimals(0).suffix(" px"));
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(RichText::new("along lines every").small().color(pal.muted))
                    .on_hover_text("A label every so many pixels along a long line, such as the number of a road or the name of a river. 0: once");
                ui.add(egui::DragValue::new(&mut l.repeat).range(0.0..=20000.0).speed(2.0).max_decimals(0).suffix(" px"));
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("First").small().color(pal.muted))
                    .on_hover_text("When there is not room for all: the largest values of this attribute get it first");
                attribute_pick(ui, ("label-priority", from), &mut l.priority_by, fields, true, 120.0);
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(RichText::new("size").small().color(pal.muted));
                ui.add(egui::DragValue::new(&mut l.size).range(4.0..=200.0).speed(0.2).max_decimals(1)).on_hover_text("The height of the letters, in pixels");
                ui.label(RichText::new("by").small().color(pal.muted));
                let mut by_area = l.size_by == "@area";
                if by_area {
                    ui.label(RichText::new("the size of the area").small());
                } else {
                    attribute_pick(ui, ("label-size-by", from), &mut l.size_by, fields, true, 100.0);
                }
                if ui.checkbox(&mut by_area, RichText::new("area").small()).on_hover_text("Larger the larger the area, as the names of lakes and seas").changed() {
                    l.size_by = if by_area { "@area".into() } else { String::new() };
                }
                if !l.size_by.is_empty() {
                    ui.label(RichText::new("to").small().color(pal.muted));
                    ui.add(egui::DragValue::new(&mut l.size_max).range(4.0..=300.0).speed(0.2).max_decimals(1)).on_hover_text("The size of the largest value");
                }
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("Font").small().color(pal.muted))
                    .on_hover_text("A font file of its own for these labels, such as a TTF or an OTF, beside the model. Empty: the font of the map");
                ui.add(TextEdit::singleline(&mut l.font).id_salt(("label-font", from)).hint_text("fonts/MyFont.ttf").desired_width(200.0));
                if !l.font.trim().is_empty() {
                    ui.label(RichText::new("weight").small().color(pal.muted))
                        .on_hover_text("The weight of a variable font, such as 300 for light, 400 regular, 600 semibold; Bold is heavier still. 0: regular. A font without weights is as it is");
                    ui.add(egui::DragValue::new(&mut l.weight).range(0.0..=1000.0).speed(5.0).max_decimals(0));
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.checkbox(&mut l.bold, "Bold");
                ui.checkbox(&mut l.italic, "Italic").on_hover_text("Leaning letters, as the names of lakes, rivers and the sea are written");
                ui.checkbox(&mut l.upper, "CAPITALS");
                ui.checkbox(&mut l.spaced, "Spread out").on_hover_text("The letters spread out over an area, as the name of a lake or a district");
                ui.checkbox(&mut l.small_caps, "Small caps").on_hover_text("In capitals a little smaller than the size, as the names of regions and islands are often written");
                ui.label(RichText::new("Spacing").small().color(pal.muted));
                ui.add(egui::DragValue::new(&mut l.tracking).range(0.0..=2.0).speed(0.01).max_decimals(2))
                    .on_hover_text("Room between the letters, in parts of the size: 0.2 is a little, 1 is a whole letter");
                ui.checkbox(&mut l.uphill, "Reads uphill").on_hover_text("Along lines, the top of the letters towards the higher ground, as contour numbers are written. Needs a grid of heights among the layers");
                ui.checkbox(&mut l.detail, "Lines after the first smaller")
                    .on_hover_text("A description under the name, smaller and not bold, such as the depth under the name of a seamount: write the name and the description on lines of their own under Labels");
                ui.checkbox(&mut l.coast, "Along the coast").on_hover_text("The names of islands and lakes written along the inside of their shore, bending with it");
                let mut c = Some(l.colour);
                optional_colour(ui, &mut c, "Colour", "The colour of the letters", [0x22, 0x22, 0x22, 255]);
                if let Some(c) = c {
                    l.colour = c;
                }
                optional_colour(ui, &mut l.halo, "Halo", "An edge around the letters, so that they can be read on anything", [255, 255, 255, 255]);
                if l.halo.is_some() {
                    ui.add(egui::DragValue::new(&mut l.halo_width).range(0.0..=20.0).speed(0.1).max_decimals(1))
                        .on_hover_text("How wide the halo is, in pixels");
                }
            });
        },
    );
}

/// Icons for the points of a layer of Draw map, from Maki, folded in under "Icons".
pub(super) fn icon_rows(ui: &mut Ui, ic: &mut og_engine::mapdraw::IconSpec, from: &str, fields: &[(String, bool)], pal: &Palette) {
    let on = !ic.is_off();
    let title = if on { "Icons · in use" } else { "Icons" };
    egui::CollapsingHeader::new(RichText::new(title).small().color(if on { pal.accent } else { pal.muted })).id_salt(("icons", from)).default_open(on).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Icon").small().color(pal.muted)).on_hover_text("The same icon for every point. Icons from Maki, by Mapbox (CC0)");
            let shown = if ic.name.is_empty() { "None".to_string() } else { ic.name.clone() };
            egui::ComboBox::from_id_salt(("icon-name", from)).selected_text(shown).width(170.0).height(320.0).show_ui(ui, |ui| {
                ui.selectable_value(&mut ic.name, String::new(), "None");
                for (n, _) in og_engine::icons::MAKI {
                    ui.selectable_value(&mut ic.name, n.to_string(), *n);
                }
            });
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("or by").small().color(pal.muted))
                .on_hover_text("An attribute whose values name the icons, such as amenity from OpenStreetMap: hospital, doctors, police, charging_station, hotel. Swedish words such as vårdcentral and apotek work too. A value can also be a drawing of your own beside the model, in an SVG file or a picture in PNG or JPEG, such as art/sea_serpent.svg or art/leviathan.png, drawn in one colour as the other icons; a picture covers as much as it is dark");
            attribute_pick(ui, ("icon-by", from), &mut ic.by, fields, false, 140.0);
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("Drawn").small().color(pal.muted));
            let styles = [("plain", "In the fill colour, edged in the line colour"), ("circle", "White on a circle of the fill colour")];
            let shown = styles.iter().find(|s| s.0 == ic.style).map_or(styles[0].1, |s| s.1);
            egui::ComboBox::from_id_salt(("icon-style", from)).selected_text(shown).width(230.0).show_ui(ui, |ui| {
                for (v, t) in styles {
                    ui.selectable_value(&mut ic.style, v.to_string(), t);
                }
            });
        });
        if !ic.by.trim().is_empty() {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Called").small().color(pal.muted))
                    .on_hover_text("What the values are called in the legend, as castle=City, church=Town. A value without a name keeps its own");
                ui.add(TextEdit::singleline(&mut ic.names).id_salt(("icon-names", from)).hint_text("castle=City, church=Town").desired_width(230.0));
            });
        }
        ui.label(RichText::new("The point size is the size of the icon; below 10 it is 18.").small().color(pal.muted));
    });
}

/// Small charts on the features of a layer of Draw map, folded in under "Charts".
pub(super) fn chart_rows(ui: &mut Ui, ch: &mut og_engine::mapdraw::ChartSpec, from: &str, fields: &[(String, bool)], pal: &Palette) {
    let on = !ch.kind.is_empty();
    let title = if on { "Charts · in use" } else { "Charts" };
    egui::CollapsingHeader::new(RichText::new(title).small().color(if on { pal.accent } else { pal.muted })).id_salt(("charts", from)).default_open(on).show(
        ui,
        |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Chart").small().color(pal.muted))
                    .on_hover_text("A small chart on each area or point, of the values of the attributes ticked below");
                let kinds = [("", "None"), ("pie", "Pie"), ("ring", "Ring with shares"), ("bars", "Bars")];
                let shown = kinds.iter().find(|k| k.0 == ch.kind).map_or("None", |k| k.1);
                egui::ComboBox::from_id_salt(("chart-kind", from)).selected_text(shown).width(120.0).show_ui(ui, |ui| {
                    for (v, t) in kinds {
                        ui.selectable_value(&mut ch.kind, v.to_string(), t);
                    }
                });
                if ch.size < 4.0 {
                    ch.size = 40.0;
                }
                ui.label(RichText::new("width").small().color(pal.muted));
                ui.add(egui::DragValue::new(&mut ch.size).range(4.0..=500.0).speed(0.5).max_decimals(0))
                    .on_hover_text("The width of the largest chart, in pixels");
            });
            if ch.kind.is_empty() {
                return;
            }
            ui.label(RichText::new("Of").small().color(pal.muted))
                .on_hover_text("The numbers that make the slices or the bars, each in a colour of its own, in this order");
            for (f, num) in fields.iter().filter(|(_, n)| *n) {
                let _ = num;
                let mut ticked = ch.of.contains(f);
                ui.horizontal(|ui| {
                    if ui.checkbox(&mut ticked, f.as_str()).changed() {
                        if let Some(i) = ch.of.iter().position(|x| x == f).filter(|_| !ticked) {
                            ch.of.remove(i);
                            if i < ch.colours.len() {
                                ch.colours.remove(i);
                            }
                        } else if ticked {
                            ch.of.push(f.clone());
                        }
                    }
                    // Its colour, when it is ticked: the one chosen until another is set.
                    if let Some(i) = ch.of.iter().position(|x| x == f) {
                        if ch.colours.len() < ch.of.len() {
                            ch.colours.resize(ch.of.len(), String::new());
                        }
                        let mut c = og_engine::mapdraw::parse_color(&ch.colours[i]).ok().flatten().unwrap_or_else(|| og_engine::nodes::map_chart_colour(i));
                        if colour_button(ui, &mut c) {
                            ch.colours[i] = colour_code(c);
                        }
                    }
                });
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new("Size by").small().color(pal.muted))
                    .on_hover_text("All as large, as large as the sum of their values, or as large as an attribute, by area");
                let shown = match ch.size_by.as_str() {
                    "" => "All the same".to_string(),
                    "total" => "The total".to_string(),
                    a => a.to_string(),
                };
                egui::ComboBox::from_id_salt(("chart-size-by", from)).selected_text(shown).width(150.0).show_ui(ui, |ui| {
                    ui.selectable_value(&mut ch.size_by, String::new(), "All the same");
                    ui.selectable_value(&mut ch.size_by, "total".to_string(), "The total");
                    for (f, num) in fields {
                        if *num {
                            ui.selectable_value(&mut ch.size_by, f.clone(), f.as_str());
                        }
                    }
                });
            });
        },
    );
}
