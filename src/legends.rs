//! What is printed on the keys. The keyboard only sends USB usages (key positions); which
//! character that gives depends on the computer's layout. UK is what the drivers and QMK's
//! tables already use, German (QWERTZ) replaces the characters here.

use std::sync::atomic::{AtomicBool, Ordering};

static GERMAN: AtomicBool = AtomicBool::new(false);

pub fn set_german(on: bool) {
    GERMAN.store(on, Ordering::Relaxed);
}

fn german() -> bool {
    GERMAN.load(Ordering::Relaxed)
}

/// The German cap for a USB usage: the key's character and what Shift gives.
/// `None` where it's the same as on the UK layout.
fn de(usage: u8) -> Option<(&'static str, Option<&'static str>)> {
    Some(match usage {
        0x1C => ("Z", None),
        0x1D => ("Y", None),
        0x1E => ("1", Some("!")),
        0x1F => ("2", Some("\"")),
        0x20 => ("3", Some("§")),
        0x21 => ("4", Some("$")),
        0x22 => ("5", Some("%")),
        0x23 => ("6", Some("&")),
        0x24 => ("7", Some("/")),
        0x25 => ("8", Some("(")),
        0x26 => ("9", Some(")")),
        0x27 => ("0", Some("=")),
        0x2D => ("ß", Some("?")),
        0x2E => ("´", Some("`")),
        0x2F => ("Ü", None),
        0x30 => ("+", Some("*")),
        // ISO boards send 0x32 for this key, others 0x31
        0x31 | 0x32 => ("#", Some("'")),
        0x33 => ("Ö", None),
        0x34 => ("Ä", None),
        0x35 => ("^", Some("°")),
        0x36 => (",", Some(";")),
        0x37 => (".", Some(":")),
        0x38 => ("-", Some("_")),
        0x64 => ("<", Some(">")),
        _ => return None,
    })
}

/// The chosen layout's cap for a usage, if it differs from the built-in one.
pub fn key(usage: u8) -> Option<(&'static str, Option<&'static str>)> {
    if german() {
        de(usage)
    } else {
        None
    }
}

/// The USB usage behind a UK legend, as the drivers' layouts write them.
fn uk_usage(label: &str) -> Option<u8> {
    Some(match label {
        "Y" => 0x1C,
        "Z" => 0x1D,
        "1" => 0x1E,
        "2" => 0x1F,
        "3" => 0x20,
        "4" => 0x21,
        "5" => 0x22,
        "6" => 0x23,
        "7" => 0x24,
        "8" => 0x25,
        "9" => 0x26,
        "0" => 0x27,
        "-" => 0x2D,
        "=" => 0x2E,
        "[" => 0x2F,
        "]" => 0x30,
        "#" => 0x31,
        ";" => 0x33,
        "'" => 0x34,
        "`" => 0x35,
        "," => 0x36,
        "." => 0x37,
        "/" => 0x38,
        "\\" => 0x64,
        _ => return None,
    })
}

/// A driver's UK cap (label and Shift character) in the chosen layout.
pub fn cap(label: &'static str, shifted: Option<&'static str>) -> (&'static str, Option<&'static str>) {
    uk_usage(label).and_then(key).unwrap_or((label, shifted))
}

/// Name for pickers and descriptions, if it differs from the built-in one.
pub fn name(usage: u8) -> Option<String> {
    key(usage).map(|(main, shifted)| match shifted {
        Some(s) => format!("{main} {s}"),
        None => main.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // tests the table directly: the global switch would affect tests running in parallel
    #[test]
    fn german_table() {
        assert_eq!(de(uk_usage("Y").unwrap()), Some(("Z", None)));
        assert_eq!(de(uk_usage("Z").unwrap()), Some(("Y", None)));
        assert_eq!(de(uk_usage("\\").unwrap()), Some(("<", Some(">"))));
        assert_eq!(de(0x32), de(0x31));
        assert_eq!(de(0x04), None);
    }
}
