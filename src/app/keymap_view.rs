//! Read-only keymap and per-key RGB editor for keyboards with their own protocol (CK351):
//! the physical layout comes from an imported via.json, the keycodes from the keyboard.

use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};

use super::theme::{self, ACCENT, TEXT_DIM};
use super::{primary_button, qmk_ui, segment, Msg, OpenPeriphApp};
use crate::qmk::definition::{self, Definition};
use crate::qmk::keycodes;

impl OpenPeriphApp {
    pub(super) fn keymap_page(&mut self, ui: &mut Ui) {
        let i = self.selected;
        let id = self.devices[i].driver.info().clone();
        let def = definition::all_definitions().into_iter().find(|d| (d.vendor_id, d.product_id) == (id.vendor_id, id.product_id));
        let connected = self.devices[i].connected == Some(true);
        let loading = self.devices[i].keymap_loading;
        let mut load = false;

        ui.horizontal(|ui| {
            if ui.button("Load via.json…").clicked() {
                self.load_via_json(i);
            }
            if def.is_some() {
                load |= ui.add_enabled(connected && !loading, egui::Button::new("Read again")).clicked();
            }
        });
        ui.add_space(10.0);
        let Some(def) = def else {
            ui.label(RichText::new("Load the keyboard's via.json to see its keymap.").color(TEXT_DIM));
            return;
        };

        // read once by itself; after an error only on "Read again"
        load |= connected && !loading && self.devices[i].keymap.is_none();
        if load {
            self.devices[i].keymap_loading = true;
            let (driver, tx, ctx, def) = (self.devices[i].driver.clone(), self.tx.clone(), ui.ctx().clone(), def.clone());
            std::thread::spawn(move || {
                let _ = tx.send(Msg::Keymap(i, driver.read_keymap(&def)));
                ctx.request_repaint();
            });
        }

        let d = &mut self.devices[i];
        match &d.keymap {
            None => {
                ui.label(RichText::new(if connected { "Reading the keymap…" } else { "The keyboard isn't connected." }).color(TEXT_DIM));
            }
            Some(Err(e)) => {
                ui.label(e.as_str());
            }
            Some(Ok(layers)) => {
                d.keymap_layer = d.keymap_layer.min(layers.len().saturating_sub(1));
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Layer").color(TEXT_DIM));
                    for l in 0..layers.len() {
                        if segment(ui, &l.to_string(), d.keymap_layer == l) {
                            d.keymap_layer = l;
                        }
                    }
                });
                ui.add_space(10.0);
                if let Some(codes) = layers.get(d.keymap_layer) {
                    draw(ui, &def, codes);
                }
            }
        }
    }

    pub(super) fn per_key_page(&mut self, ui: &mut Ui) {
        let i = self.selected;
        let id = self.devices[i].driver.info().clone();
        let def = definition::all_definitions().into_iter().find(|d| (d.vendor_id, d.product_id) == (id.vendor_id, id.product_id));
        let connected = self.devices[i].connected == Some(true);
        let loading = self.devices[i].keymap_loading;

        let Some(def) = def else {
            ui.horizontal(|ui| {
                if ui.button("Load via.json…").clicked() {
                    self.load_via_json(i);
                }
            });
            ui.add_space(10.0);
            ui.label(RichText::new("Load the keyboard's via.json to see and colour its keys.").color(TEXT_DIM));
            return;
        };

        // Read keycodes once in background so keycaps show their real legends
        if connected && !loading && self.devices[i].keymap.is_none() {
            self.devices[i].keymap_loading = true;
            let (driver, tx, ctx, def_clone) = (self.devices[i].driver.clone(), self.tx.clone(), ui.ctx().clone(), def.clone());
            std::thread::spawn(move || {
                let _ = tx.send(Msg::Keymap(i, driver.read_keymap(&def_clone)));
                ctx.request_repaint();
            });
        }

        let mut changed = false;
        let mut save_now = false;

        theme::card(ui, |ui| {
            ui.columns(2, |cols| {
                let ui = &mut cols[0];
                ui.label(theme::title("Key colour"));
                ui.add_space(6.0);
                let [r, g, b] = self.devices[i].per_key_brush;
                let (h, s) = qmk_ui::parse_hex(&format!("{r:02x}{g:02x}{b:02x}")).unwrap_or((0, 0));
                if let Some((nh, ns)) = qmk_ui::colour_picker(ui, egui::Id::unique("ck351-per-key-picker"), h, s) {
                    let c = qmk_ui::hsv_colour(nh, ns);
                    let rgb = [c.r(), c.g(), c.b()];
                    self.devices[i].per_key_brush = rgb;
                    if let Some(led) = self.devices[i].per_key_selected {
                        if let Some(slot) = self.devices[i].per_key_colours.get_mut(led as usize) {
                            *slot = rgb;
                            changed = true;
                        }
                    }
                }

                let ui = &mut cols[1];
                ui.label(theme::title("Actions & Profile"));
                ui.add_space(6.0);
                ui.label(RichText::new("Left-click a key to paint it. Right-click a key to turn its LED off.").color(TEXT_DIM));
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Fill all keys").clicked() {
                        let brush = self.devices[i].per_key_brush;
                        self.devices[i].per_key_colours.fill(brush);
                        changed = true;
                    }
                    if ui.button("All off").clicked() {
                        self.devices[i].per_key_colours.fill([0, 0, 0]);
                        changed = true;
                    }
                });

                let slots = self.devices[i].driver.save_slots();
                if slots > 0 {
                    ui.add_space(10.0);
                    ui.label(RichText::new("Target profile").color(TEXT_DIM));
                    ui.horizontal_wrapped(|ui| {
                        for g in 0..slots {
                            if segment(ui, &g.to_string(), self.devices[i].lighting.group == g) {
                                self.devices[i].lighting.group = g;
                            }
                        }
                    });
                    ui.add_space(8.0);
                    if ui.add_enabled(connected, primary_button(&format!("Save to Profile {}", self.devices[i].lighting.group))).clicked() {
                        changed = true;
                        save_now = true;
                    }
                }
            });
        });

        ui.add_space(12.0);

        theme::card(ui, |ui| {
            let codes: Vec<u16> = self.devices[i]
                .keymap
                .as_ref()
                .and_then(|r| r.as_ref().ok())
                .and_then(|layers| layers.first())
                .cloned()
                .unwrap_or_default();

            let keys = def.visible_keys(&vec![0; def.options.len()]);
            let width = keys.iter().map(|k| k.x + k.w).fold(1.0f32, f32::max);
            let height = keys.iter().map(|k| k.y + k.h).fold(1.0f32, f32::max);
            let unit = (ui.available_width() / width).min(54.0);
            let (area, _) = ui.allocate_exact_size(Vec2::new(width * unit, height * unit), Sense::hover());

            for (n, k) in keys.iter().enumerate() {
                let r = Rect::from_min_size(area.min + Vec2::new(k.x, k.y) * unit, Vec2::new(k.w, k.h) * unit).shrink(1.5);
                let lower = k.second.map(|[x, y, w, h]| {
                    Rect::from_min_size(area.min + Vec2::new(k.x + x, k.y + y) * unit, Vec2::new(w, h) * unit).shrink(1.5)
                });

                let id_key = ui.scope_id().with(("perkey", n));
                let mut resp = ui.interact(r, id_key, Sense::click());
                if let Some(l) = lower {
                    resp = resp.union(ui.interact(l, id_key.with("lower"), Sense::click()));
                }

                let led_idx = self.devices[i].driver.led_at(k.row, k.col);
                let rgb = led_idx
                    .and_then(|idx| self.devices[i].per_key_colours.get(idx as usize))
                    .copied()
                    .unwrap_or([0, 0, 0]);

                let is_selected = led_idx.is_some() && self.devices[i].per_key_selected == led_idx;
                
                let led_on = rgb != [0u8, 0u8, 0u8];

                let base = Color32::from_rgb(38, 42, 52);
                let fill = if led_on {
                    Color32::from_rgb(
                        (base.r() as u16 / 3 + rgb[0] as u16 * 2 / 3) as u8,
                        (base.g() as u16 / 3 + rgb[1] as u16 * 2 / 3) as u8,
                        (base.b() as u16 / 3 + rgb[2] as u16 * 2 / 3) as u8,
                    )
                } else {
                    base
                };

                let p = ui.painter();
                p.rect_filled(r, CornerRadius::same(5), fill);
                if let Some(l) = lower {
                    p.rect_filled(l, CornerRadius::same(5), fill);
                }

                let stroke = if is_selected {
                    Some(Stroke::new(2.0, Color32::WHITE))
                } else if led_on {
                    Some(Stroke::new(1.5, Color32::from_rgb(rgb[0], rgb[1], rgb[2])))
                } else if resp.hovered() {
                    Some(Stroke::new(1.0, ACCENT))
                } else {
                    None
                };
                if let Some(st) = stroke {
                    p.rect_stroke(r, CornerRadius::same(5), st, StrokeKind::Inside);
                    if let Some(l) = lower {
                        p.rect_stroke(l, CornerRadius::same(5), st, StrokeKind::Inside);
                    }
                }

                let code = codes.get(k.row as usize * def.cols + k.col as usize).copied().unwrap_or(0);
                let (main, sub) = if code != 0 {
                    keycodes::cap(code, &def.custom_keycodes)
                } else {
                    (format!("{},{}", k.row, k.col), None)
                };
                let p_clip = p.with_clip_rect(r);
                let size = (unit * 0.22).clamp(8.0, 13.0);
                let (cr, cg, cb) = (rgb[0], rgb[1], rgb[2]);
                let luma = 0.299 * cr as f32 + 0.587 * cg as f32 + 0.114 * cb as f32;
                let text_col = if led_on && luma > 165.0 { Color32::BLACK } else { Color32::WHITE };

                match sub {
                    Some(s) => {
                        p_clip.text(r.center() - Vec2::new(0.0, size * 0.55), Align2::CENTER_CENTER, main, FontId::proportional(size), text_col);
                        p_clip.text(r.center() + Vec2::new(0.0, size * 0.65), Align2::CENTER_CENTER, s, FontId::proportional(size * 0.8), text_col);
                    }
                    None => {
                        p_clip.text(r.center(), Align2::CENTER_CENTER, main, FontId::proportional(size), text_col);
                    }
                }

                if let Some(led) = led_idx {
                    if resp.clicked() {
                        self.devices[i].per_key_selected = Some(led);
                        let brush = self.devices[i].per_key_brush;
                        if let Some(slot) = self.devices[i].per_key_colours.get_mut(led as usize) {
                            *slot = brush;
                            changed = true;
                        }
                    } else if resp.secondary_clicked() {
                        self.devices[i].per_key_selected = Some(led);
                        if let Some(slot) = self.devices[i].per_key_colours.get_mut(led as usize) {
                            *slot = [0u8, 0u8, 0u8];
                            changed = true;
                        }
                    }
                    resp.on_hover_text(format!("LED #{led} · RGB({cr}, {cg}, {cb})"));
                }
            }
        });

        if changed {
            let d = &mut self.devices[i];
            d.per_key_send = true;
            if save_now {
                d.per_key_save = true;
            }
            ui.ctx().request_repaint();
        }
    }

    fn load_via_json(&mut self, i: usize) {
        let Some(path) = rfd::FileDialog::new().add_filter("VIA definition", &["json"]).set_title("Load via.json").pick_file() else {
            return;
        };
        let info = self.devices[i].driver.info().clone();
        let result = std::fs::read_to_string(path).map_err(|e| e.to_string()).and_then(|text| {
            let def = Definition::parse(&text)?;
            if (def.vendor_id, def.product_id) != (info.vendor_id, info.product_id) {
                return Err(format!("This file is for {:04X}:{:04X}, not {:04X}:{:04X}.", def.vendor_id, def.product_id, info.vendor_id, info.product_id));
            }
            crate::store::import_definition(&text, def.vendor_id, def.product_id).map_err(|e| e.to_string())
        });
        match result {
            Ok(_) => {
                self.devices[i].keymap = None;
                self.set_status("via.json loaded.".into(), true);
            }
            Err(e) => self.set_status(e, false),
        }
    }
}

/// The keyboard with its keycodes (first choice of every layout option). Nothing is clickable.
fn draw(ui: &mut Ui, def: &Definition, codes: &[u16]) {
    let keys = def.visible_keys(&vec![0; def.options.len()]);
    let width = keys.iter().map(|k| k.x + k.w).fold(1.0f32, f32::max);
    let height = keys.iter().map(|k| k.y + k.h).fold(1.0f32, f32::max);
    let unit = (ui.available_width() / width).min(54.0);
    let (area, _) = ui.allocate_exact_size(Vec2::new(width * unit, height * unit), Sense::hover());
    for (n, k) in keys.iter().enumerate() {
        let r = Rect::from_min_size(area.min + Vec2::new(k.x, k.y) * unit, Vec2::new(k.w, k.h) * unit).shrink(1.5);
        let p = ui.painter();
        p.rect_filled(r, CornerRadius::same(5), Color32::from_rgb(38, 42, 52));
        if let Some([x, y, w, h]) = k.second {
            let lower = Rect::from_min_size(area.min + Vec2::new(k.x + x, k.y + y) * unit, Vec2::new(w, h) * unit).shrink(1.5);
            p.rect_filled(lower, CornerRadius::same(5), Color32::from_rgb(38, 42, 52));
        }
        let code = codes.get(k.row as usize * def.cols + k.col as usize).copied().unwrap_or(0);
        let (main, sub) = keycodes::cap(code, &def.custom_keycodes);
        let p = p.with_clip_rect(r);
        let size = (unit * 0.22).clamp(8.0, 13.0);
        match sub {
            Some(s) => {
                p.text(r.center() - Vec2::new(0.0, size * 0.55), Align2::CENTER_CENTER, main, FontId::proportional(size), Color32::WHITE);
                p.text(r.center() + Vec2::new(0.0, size * 0.65), Align2::CENTER_CENTER, s, FontId::proportional(size * 0.8), ACCENT);
            }
            None => {
                p.text(r.center(), Align2::CENTER_CENTER, main, FontId::proportional(size), Color32::WHITE);
            }
        }
            ui.interact(r, ui.scope_id().with(("keymap", n)), Sense::hover()).on_hover_text(format!("{}  ·  matrix {},{}", keycodes::describe(code, &def.custom_keycodes), k.row, k.col));

    }
    ui.add_space(6.0);
    ui.label(theme::small("Read only. Change the keymap in the firmware."));
}

