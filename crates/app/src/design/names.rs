//! How nets, footprints and lengths are written, and the order of names.

use std::cmp::Ordering;

use ecad_model::{Track, TrackShape};

pub(crate) fn length(track: &Track) -> f64 {
    match &track.shape {
        TrackShape::Line { start, end } => start.distance(*end),
        TrackShape::Arc(a) => a.length(),
    }
}

/// A name as people write it: no sheet path, and KiCad's marks taken out.
pub(crate) fn net_short(n: &str) -> String {
    if n.starts_with("unconnected-(") {
        return "Not connected".to_owned();
    }
    let n = n
        .strip_prefix('/')
        .map_or(n, |r| r.split_once('/').map_or(r, |(_, r)| r));
    unbarred(&n.replace("{slash}", "/"))
}

/// KiCad writes a bar over RESET as ~{RESET}. This leaves only the name.
pub(crate) fn unbarred(n: &str) -> String {
    let mut out = String::with_capacity(n.len());
    let mut rest = n.to_owned();
    while let Some(i) = rest.find("~{") {
        out += &rest[..i];
        let tail = rest.split_off(i + 2);
        match tail.split_once('}') {
            Some((name, more)) => {
                out += name;
                rest = more.to_owned();
            }
            None => rest = tail,
        }
    }
    out + &rest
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
