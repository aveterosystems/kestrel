//! Colours as KiCad writes them in its JSON files.
//!
//! The words are those of KiCad's `common/gal/color4d.cpp`.
//! Copyright 2012 Torsten Hueter, torstenhtr <at> gmx.de. Copyright The KiCad Developers, see AUTHORS.txt for
//! contributors. GPL-2.0-or-later.

/// What stands for no colour at all.
pub(crate) const NO_COLOUR: &str = "rgba(0, 0, 0, 0.000)";

/// `rgb(1, 2, 3)`, `rgba(1, 2, 3, 0.500)`, `#010203` or `#01020380` as `0xRRGGBB`. `None` for one that cannot be seen
/// at all, and for text that is no colour.
///
/// shortcut: how much a colour lets through is left out, so a half transparent net shows as an opaque one. Keep it once
/// boards use it.
pub(crate) fn colour_of_text(text: &str) -> Option<u32> {
    let text = text.trim();
    if let Some(digits) = text.strip_prefix('#') {
        let number = u32::from_str_radix(digits, 16).ok()?;
        return match digits.len() {
            6 => Some(number),
            8 if number & 0xff > 0 => Some(number >> 8),
            _ => None,
        };
    }
    let inside = text.strip_prefix("rgb")?.trim_start_matches('a').trim();
    let mut parts = inside.strip_prefix('(')?.strip_suffix(')')?.split(',').map(str::trim);
    let mut colour = 0;
    for _ in 0..3 {
        colour = colour << 8 | u32::from(parts.next()?.parse::<u8>().ok()?);
    }
    let shows = parts.next().map_or(Some(1.0), |part| part.parse::<f64>().ok())?;
    (shows > 0.0).then_some(colour)
}

pub(crate) fn text_of_colour(colour: Option<u32>) -> String {
    colour.map_or(NO_COLOUR.to_owned(), |colour| {
        let [_, r, g, b] = colour.to_be_bytes();
        format!("rgb({r}, {g}, {b})")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_are_read_as_kicad_writes_them() {
        for (text, want) in [
            ("rgb(255, 0, 4)", Some(0xff0004)),
            ("rgba(0, 194, 0, 0.502)", Some(0x00c200)),
            ("#0104A0", Some(0x0104a0)),
            ("#0104A080", Some(0x0104a0)),
            ("#0104A000", None),
            (NO_COLOUR, None),
            ("rgb(256, 0, 0)", None),
            ("rgb(1, 2)", None),
            ("", None),
            ("#é00000", None),
        ] {
            assert_eq!(colour_of_text(text), want, "{text}");
        }
        assert_eq!(text_of_colour(Some(0x0104a0)), "rgb(1, 4, 160)");
        assert_eq!(colour_of_text(&text_of_colour(None)), None);
    }
}
