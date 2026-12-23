//! Cooler Master CK351 with the custom QMK port: RGB over QMK raw HID, without VIA.
//! VIA's message ids overlap with this protocol (VIA's "protocol version" is 0x01, which here
//! sets an LED), so the generic QMK scan must leave this keyboard alone (see `qmk::scan`).

use crate::device::{AnyColour, Capabilities, DeviceInfo, DeviceKind, Driver, EffectInfo, KeySettings, LightingState, Progress};
use crate::hid;

pub const ID: (u16, u16) = (0x2516, 0x014F);

const SET_ALL: u8 = 0x02;
const RESUME: u8 = 0x03;
const SAVE: u8 = 0x04;
const LOAD: u8 = 0x07;
/// [layer, row, col] -> status, keycode (high byte, low byte). Status 0x06: no such position.
const KEYCODE: u8 = 0x09;
const MAX_LAYERS: u8 = 16;

const LEVELS: u8 = 10;
const PROFILES: u8 = 8;
/// Position of the first stored profile in `EFFECTS`.
const FIRST_PROFILE: usize = 2;

const fn effect(name: &'static str, any_colour: bool) -> EffectInfo {
    EffectInfo { name, speed: false, brightness: false, direction: false, colour: false, colourful: false, groups: 0, off: false, any_colour }
}

static EFFECTS: [EffectInfo; FIRST_PROFILE + PROFILES as usize] = [
    effect("One colour", true),
    effect("QMK effects", false),
    effect("Profile 0", false),
    effect("Profile 1", false),
    effect("Profile 2", false),
    effect("Profile 3", false),
    effect("Profile 4", false),
    effect("Profile 5", false),
    effect("Profile 6", false),
    effect("Profile 7", false),
];

pub struct Ck351 {
    info: DeviceInfo,
}

impl Ck351 {
    pub fn new() -> Ck351 {
        Ck351 {
            info: DeviceInfo { id: "cm-ck351".into(), name: "CK351".into(), maker: "Cooler Master".into(), kind: DeviceKind::Keyboard, vendor_id: ID.0, product_id: ID.1 },
        }
    }

    fn find(&self) -> Option<hid::Collection> {
        hid::collections(ID.0, ID.1).into_iter().find(|c| c.usage_page == 0xFF51 && c.usage == 0x01)
    }
}

/// Sends one command and waits for its answer (`cmd | 0x80`, status).
fn command(h: &hid::Handle, data: &[u8]) -> Result<(), String> {
    let reply = request(h, data)?;
    match reply[2] {
        0x00 => Ok(()),
        0x01 => Err("The firmware doesn't know this command.".into()),
        0x03 => Err("The keyboard couldn't save the profile.".into()),
        0x05 => Err("This profile is still empty. Save a colour to it first.".into()),
        s => Err(format!("The keyboard reported error {s:#04x}.")),
    }
}

/// The answer as read: byte 1 is `cmd | 0x80`, byte 2 the status, data follows.
fn request(h: &hid::Handle, data: &[u8]) -> Result<[u8; 33], String> {
    // byte 0 is the report id; the 32 payload bytes follow
    let mut out = [0u8; 33];
    out[1..=data.len()].copy_from_slice(data);
    if !h.write(&out, 500) {
        return Err("Couldn't send to the keyboard.".into());
    }
    let mut reply = [0u8; 33];
    // saving waits for the EEPROM, so be patient; skip answers meant for someone else
    for _ in 0..4 {
        if h.read(&mut reply, 1000).is_some() && reply[1] == data[0] | 0x80 {
            return Ok(reply);
        }
    }
    Err("The keyboard didn't answer.".into())
}

/// The chosen colour dimmed to its brightness level.
fn scaled(a: AnyColour) -> [u8; 3] {
    let level = a.brightness.clamp(1, LEVELS) as u16;
    a.rgb.map(|c| (c as u16 * level / LEVELS as u16) as u8)
}

impl Driver for Ck351 {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities { lighting: true, ..Default::default() }
    }

    fn detect(&self) -> bool {
        self.find().is_some()
    }

    fn effects(&self) -> &[EffectInfo] {
        &EFFECTS
    }

    fn max_brightness(&self) -> u8 {
        LEVELS
    }

    fn brightness_labels(&self) -> Vec<String> {
        (1..=LEVELS).map(|l| format!("{} %", l as u16 * 100 / LEVELS as u16)).collect()
    }

    fn default_lighting(&self) -> LightingState {
        LightingState { effect: 0, per_effect: Vec::new(), group: 0, any: AnyColour { rgb: [255, 127, 0], brightness: LEVELS } }
    }

    fn can_read_lighting(&self) -> bool {
        false
    }

    fn save_slots(&self) -> u8 {
        PROFILES
    }

    fn any_colour_note(&self) -> &'static str {
        "The whole keyboard in one colour. It changes as you move the controls and is saved to the chosen profile when you let go of the mouse."
    }

    fn shows_keymap(&self) -> bool {
        true
    }

    fn read_keymap(&self, def: &crate::qmk::definition::Definition) -> Result<Vec<Vec<u16>>, String> {
        let c = self.find().ok_or("The keyboard isn't connected.")?;
        let h = hid::open_io(&c.path)?;
        let mut layers = Vec::new();
        // layers until the firmware says there's no such one
        for layer in 0..MAX_LAYERS {
            let mut codes = vec![0u16; def.rows * def.cols];
            for k in &def.keys {
                let reply = request(&h, &[KEYCODE, layer, k.row, k.col])?;
                match reply[2] {
                    0x00 => codes[k.row as usize * def.cols + k.col as usize] = u16::from_be_bytes([reply[3], reply[4]]),
                    0x01 => return Err("The firmware can't report the keymap yet (command 0x09 is missing).".into()),
                    0x06 if layer > 0 => return Ok(layers),
                    _ => return Err(format!("The keyboard has no key at {},{}. Is this the right via.json?", k.row, k.col)),
                }
            }
            layers.push(codes);
        }
        Ok(layers)
    }

    fn live_lighting(&self) -> bool {
        true
    }

    fn profile_of(&self, effect: usize) -> Option<u8> {
        (FIRST_PROFILE..EFFECTS.len()).contains(&effect).then(|| (effect - FIRST_PROFILE) as u8)
    }

    fn apply_live(&self, lighting: &LightingState, save: bool) -> Result<(), String> {
        self.send(lighting, save)
    }

    fn apply(&self, _keys: Option<&KeySettings>, lighting: Option<&LightingState>, progress: Progress) -> Result<(), String> {
        let Some(l) = lighting else {
            return Ok(());
        };
        progress("Sending the lighting…");
        self.send(l, true)
    }
}

impl Ck351 {
    /// `lighting.group` is the profile (0..7) a colour is saved to when `save` is set.
    fn send(&self, l: &LightingState, save: bool) -> Result<(), String> {
        let c = self.find().ok_or("The keyboard isn't connected.")?;
        let h = hid::open_io(&c.path)?;
        match l.effect {
            0 => {
                let [r, g, b] = scaled(l.any);
                command(&h, &[SET_ALL, r, g, b])?;
                if save {
                    command(&h, &[SAVE, l.group.min(PROFILES - 1)])?;
                }
                Ok(())
            }
            1 => command(&h, &[RESUME]),
            n if n < EFFECTS.len() => command(&h, &[LOAD, (n - FIRST_PROFILE) as u8]),
            _ => Err("Unknown lighting choice.".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brightness_dims_the_colour() {
        assert_eq!(scaled(AnyColour { rgb: [255, 100, 0], brightness: 10 }), [255, 100, 0]);
        assert_eq!(scaled(AnyColour { rgb: [255, 100, 0], brightness: 5 }), [127, 50, 0]);
    }
}
