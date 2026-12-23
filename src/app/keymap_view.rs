//! Read-only keymap for keyboards with their own protocol (CK351): the physical layout comes
//! from an imported via.json, the keycodes from the keyboard.

use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Rect, RichText, Sense, Ui, Vec2};

use super::theme::{self, ACCENT, TEXT_DIM};
use super::{segment, Msg, OpenPeriphApp};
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
        // keep long names inside the cap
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
        ui.interact(r, ui.id().with(("keymap", n)), Sense::hover()).on_hover_text(format!("{}  ·  matrix {},{}", keycodes::name(code), k.row, k.col));
    }
    ui.add_space(6.0);
    ui.label(theme::small("Read only. Change the keymap in the firmware."));
}
