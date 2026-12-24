//! What mask, printing and bare copper look like, by the names fabrication has for them.

use super::Finish;
use crate::colour::{Colour, rgb};

/// A colour as fabrication names it, or as `#RRGGBB`. The last number is how much of what is below it hides.
pub(super) fn named(colour: Option<&str>, plain: Colour) -> Colour {
    let Some(name) = colour else { return plain };
    if let Some(hex) = name.strip_prefix('#')
        && hex.len() >= 6
        && let Ok(v) = u32::from_str_radix(hex.get(..6).unwrap_or(""), 16)
    {
        return rgb(v);
    }
    rgb(match name.to_ascii_lowercase().as_str() {
        "green" => 0x0b5a33,
        "red" => 0x9c1a1e,
        "blue" => 0x0d3f8f,
        "purple" => 0x3c1468,
        "black" => 0x15171a,
        "white" => 0xe9ebea,
        "yellow" => 0xb99a12,
        _ => return plain,
    })
}

/// The nearest of the finishes there are.
pub(super) fn finish(name: Option<&str>) -> Finish {
    let name = name.unwrap_or_default().to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    if has(&["hasl", "hal", "tin"]) {
        Finish::Tin
    } else if has(&["silver"]) {
        Finish::Silver
    } else if has(&["osp", "bare", "copper"]) {
        Finish::Copper
    } else {
        // Most boards are gilded, and so is one that does not say.
        Finish::Gold
    }
}
