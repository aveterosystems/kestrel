//! How nets, footprints and lengths are written, and the order of names.

use std::cmp::Ordering;

use ecad_model::{Track, TrackShape};
use ecad_text::{plain, unescape};

pub(crate) fn length(track: &Track) -> f64 {
    match &track.shape {
        TrackShape::Line { start, end } => start.distance(*end),
        TrackShape::Arc(a) => a.length(),
    }
}

/// A name as people write it: no sheet path, and none of KiCad's marks for bars and lowered letters.
pub(crate) fn net_short(n: &str) -> String {
    plain(&net_marked(n))
}

/// The same with its marks, to be drawn with `widgets::marked`.
pub(crate) fn net_marked(n: &str) -> String {
    if n.starts_with("unconnected-(") {
        return "Not connected".to_owned();
    }
    let n = n
        .strip_prefix('/')
        .map_or(n, |r| r.split_once('/').map_or(r, |(_, r)| r));
    unescape(n)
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

/// Orders names the way people do, with C2 before C10.
pub(crate) fn by_name(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a, b);
    loop {
        let (Some(c), Some(d)) = (x.chars().next(), y.chars().next()) else {
            return x.len().cmp(&y.len()).then_with(|| a.cmp(b));
        };
        if c.is_ascii_digit() && d.is_ascii_digit() {
            let run = |s: &str| s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
            let ((p, x2), (q, y2)) = (x.split_at(run(x)), y.split_at(run(y)));
            let (p, q) = (p.trim_start_matches('0'), q.trim_start_matches('0'));
            let order = p.len().cmp(&q.len()).then_with(|| p.cmp(q));
            if order.is_ne() {
                return order;
            }
            (x, y) = (x2, y2);
        } else {
            let order = c.to_lowercase().cmp(d.to_lowercase());
            if order.is_ne() {
                return order;
            }
            (x, y) = (&x[c.len_utf8()..], &y[d.len_utf8()..]);
        }
    }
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
