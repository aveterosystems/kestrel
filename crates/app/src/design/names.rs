//! How nets, footprints and lengths are written, and the order of names.

pub(crate) use ecad_actions::names::by_name;
use ecad_model::{Track, TrackShape};
pub(crate) use ecad_nets::{net_marked, net_short};
use ecad_text::plain;

pub(crate) fn length(track: &Track) -> f64 {
    match &track.shape {
        TrackShape::Line { start, end } => start.distance(*end),
        TrackShape::Arc(a) => a.length(),
    }
}

/// Whether somebody gave a net its name, and it is not only called after one of its pins.
pub(crate) fn is_named(n: &str) -> bool {
    !(n.is_empty() || n.starts_with("Net-(") || n.starts_with("unconnected-("))
}

/// Whether a name with its marks is what was asked for in lower case, typed with them, without, or only in part.
pub(crate) fn is_found(name: &str, ask: &str) -> bool {
    let name = name.to_lowercase();
    name.contains(ask)
        || name.contains('{') && (plain(&name).contains(ask) || name.replace(['{', '}'], "").contains(ask))
}

pub(crate) fn footprint_name(library: &str) -> &str {
    library.split_once(':').map_or(library, |(_, n)| n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_shown_without_marks_and_found_with_or_without() {
        assert_eq!(net_short("/power/5V_{AON}_EN"), "5VAON_EN");
        assert_eq!(net_marked("/a/~{CS}{slash}A"), "~{CS}/A");
        assert_eq!(net_short("unconnected-(U1-Pad3)"), "Not connected");
        for ask in ["5v_{aon}_en", "5v_{a", "5vaon", "5v_aon_en", "en"] {
            assert!(is_found("5V_{AON}_EN", ask), "{ask}");
        }
        assert!(is_found("~{RESET}", "~{res") && is_found("~{RESET}", "reset"));
        assert!(!is_found("~{RESET}", "rst") && is_found("GND", ""));
    }
}
