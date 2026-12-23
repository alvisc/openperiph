//! Remembers each device's settings between runs (the keyboard can't report its key table back,
//! so the app keeps its own copy). Stored as JSON under %APPDATA%\OpenPeriph on Windows and
//! ~/.config/OpenPeriph on Linux, along with imported VIA keyboard definitions.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::device::{KeySettings, LightingState, MouseState};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Saved {
    #[serde(default)]
    pub keys: KeySettings,
    #[serde(default)]
    pub lighting: Option<LightingState>,
    #[serde(default)]
    pub mouse: Option<MouseState>,
}

fn dir() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute()))
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    let dir = base.join("OpenPeriph");
    // The app was called "Peripherals" before; carry its saved settings over once.
    let old = base.join("Peripherals");
    if !dir.exists() && old.is_dir() {
        let _ = std::fs::rename(&old, &dir);
    }
    Some(dir)
}

pub fn load(device_id: &str) -> Saved {
    dir().map(|d| d.join(format!("{device_id}.json"))).and_then(|p| std::fs::read_to_string(p).ok()).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn save(device_id: &str, saved: &Saved) -> Result<(), String> {
    let d = dir().ok_or("No folder to save settings in.")?;
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(saved).map_err(|e| e.to_string())?;
    std::fs::write(d.join(format!("{device_id}.json")), text).map_err(|e| e.to_string())
}

fn definitions_dir() -> Option<PathBuf> {
    dir().map(|d| d.join("definitions"))
}

/// Every imported VIA definition, as JSON text.
pub fn imported_definitions() -> Vec<String> {
    let Some(d) = definitions_dir() else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(d) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
    files.sort();
    files.into_iter().filter_map(|p| std::fs::read_to_string(p).ok()).collect()
}

/// Keeps a copy of a VIA definition so the keyboard is recognised next time.
pub fn import_definition(text: &str, vendor_id: u16, product_id: u16) -> Result<(), String> {
    let d = definitions_dir().ok_or("No folder to save settings in.")?;
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    std::fs::write(d.join(format!("{vendor_id:04x}_{product_id:04x}.json")), text).map_err(|e| e.to_string())
}

/// App-wide choices.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Prefs {
    /// "plain" (or empty), "smoke" or "picture".
    #[serde(default)]
    pub background: String,
    /// Legends on the keys: "de" for German QWERTZ, otherwise UK.
    #[serde(default)]
    pub legends: String,
    /// QMK keyboards the app must leave alone: "vvvv:pppp" (USB ids) -> name.
    #[serde(default)]
    pub ignored: std::collections::BTreeMap<String, String>,
}

impl Prefs {
    pub fn ignore_key(vendor_id: u16, product_id: u16) -> String {
        format!("{vendor_id:04x}:{product_id:04x}")
    }

    pub fn ignores(&self, vendor_id: u16, product_id: u16) -> bool {
        self.ignored.contains_key(&Self::ignore_key(vendor_id, product_id))
    }

    /// The ignored keyboards as (vendor id, product id, name).
    pub fn ignored_keyboards(&self) -> Vec<(u16, u16, String)> {
        let hex = |s: &str| u16::from_str_radix(s, 16).ok();
        self.ignored.iter().filter_map(|(k, name)| k.split_once(':').and_then(|(v, p)| Some((hex(v)?, hex(p)?, name.clone())))).collect()
    }
}

pub fn prefs() -> Prefs {
    dir().map(|d| d.join("prefs.json")).and_then(|p| std::fs::read_to_string(p).ok()).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn save_prefs(p: &Prefs) -> Result<(), String> {
    let d = dir().ok_or("No folder to save settings in.")?;
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    std::fs::write(d.join("prefs.json"), serde_json::to_string_pretty(p).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

const PICTURE_TYPES: [&str; 4] = ["png", "jpg", "jpeg", "webp"];

fn pictures_dir() -> Option<PathBuf> {
    dir().map(|d| d.join("pictures"))
}

/// A kept picture ("background", or "device-<id>"), if there is one.
pub fn picture(name: &str) -> Option<PathBuf> {
    let d = pictures_dir()?;
    PICTURE_TYPES.iter().map(|e| d.join(format!("{name}.{e}"))).find(|p| p.is_file())
}

/// Keeps a copy of a picture under `name`, replacing the one there was.
pub fn keep_picture(name: &str, from: &std::path::Path) -> Result<PathBuf, String> {
    let ext = from.extension().map(|e| e.to_string_lossy().to_lowercase()).filter(|e| PICTURE_TYPES.contains(&e.as_str())).ok_or("Pick a PNG, JPEG or WebP picture.")?;
    let d = pictures_dir().ok_or("No folder to save settings in.")?;
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    remove_picture(name);
    let to = d.join(format!("{name}.{ext}"));
    std::fs::copy(from, &to).map_err(|e| e.to_string())?;
    Ok(to)
}

pub fn remove_picture(name: &str) {
    while let Some(p) = picture(name) {
        if std::fs::remove_file(&p).is_err() {
            break;
        }
    }
}
