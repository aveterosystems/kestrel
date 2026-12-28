//! Names that nothing else has.

use std::hash::{BuildHasher, RandomState};
use std::sync::Arc;

use ecad_model::Schematic;

/// A random uuid, of the kind KiCad makes.
pub(super) fn new_uuid() -> Arc<str> {
    // The standard library seeds each of these with random numbers from the system, and counts on.
    let half = |n: u8| RandomState::new().hash_one(n);
    let bits = (u128::from(half(0)) << 64) | u128::from(half(1));
    let bits = bits & !(0xf << 76) & !(0x3 << 62) | (0x4 << 76) | (0x2 << 62);
    let hex = format!("{bits:032x}");
    let parts = [&hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..]];
    parts.join("-").into()
}

/// The name of a file for a new sheet, relative to the project, that no sheet has and that isn't `taken` otherwise, such
/// as by a file on disk.
pub fn new_sheet_file(schematic: &Schematic, name: &str, taken: impl Fn(&str) -> bool) -> Arc<str> {
    let is_free = |file: &String| {
        let mut sheets = schematic.sheets.iter();
        !taken(file) && !sheets.any(|sheet| sheet.file.eq_ignore_ascii_case(file))
    };
    let stem = file_stem(name);
    let first = format!("{stem}.kicad_sch");
    let mut names = std::iter::once(first.clone()).chain((2..1000).map(|n| format!("{stem}_{n}.kicad_sch")));
    // The engine refuses a name that is taken, should all of them be.
    names.find(is_free).unwrap_or(first).into()
}

/// The name of a sheet as that of a file: small letters, figures and lines only.
fn file_stem(name: &str) -> String {
    let small = name.trim().to_lowercase();
    let words = small
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty());
    let stem = words.collect::<Vec<_>>().join("_");
    if stem.is_empty() { "sheet".into() } else { stem }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sheet_gets_a_plain_file_name() {
        assert_eq!(file_stem("Power supply"), "power_supply");
        assert_eq!(file_stem(" USB-C / 5V "), "usb_c_5v");
        assert_eq!(file_stem("$%"), "sheet");
        let none = Schematic::default();
        assert_eq!(
            &*new_sheet_file(&none, "Power", |file| file == "power.kicad_sch"),
            "power_2.kicad_sch"
        );
    }

    #[test]
    fn uuids_are_random_ones_and_differ() {
        let (a, b) = (new_uuid(), new_uuid());
        assert_ne!(a, b);
        assert_eq!((a.len(), &a[14..15]), (36, "4"));
        assert!("89ab".contains(&a[19..20]));
    }
}
