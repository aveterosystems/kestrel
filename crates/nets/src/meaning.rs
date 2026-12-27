//! What the name of a net tells a reader: a short form of it, whether it is a ground, and its voltage.

use ecad_text::{plain, unescape};

/// A name as people write it: no sheet path, and none of KiCad's marks for bars and lowered letters.
pub fn net_short(n: &str) -> String {
    plain(&net_marked(n))
}

/// The same with its marks for bars and lowered letters.
pub fn net_marked(n: &str) -> String {
    if n.starts_with("unconnected-(") {
        return "Not connected".to_owned();
    }
    let n = n
        .strip_prefix('/')
        .map_or(n, |r| r.split_once('/').map_or(r, |(_, r)| r));
    unescape(n)
}

/// Whether a net is a ground, by its name.
pub fn is_ground(net: &str) -> bool {
    let n = net_short(net).to_uppercase();
    n.contains("GND") || n.starts_with("VSS") || n == "0V" || n == "EARTH"
}

/// The voltage in a net's name: 3V3, 3.3V and VBUS all say one.
pub fn volts(net: &str) -> Option<f64> {
    let n = net_short(net).to_uppercase();
    let figure = |c: char| c.is_ascii_digit() || c == '.';
    for (i, _) in n.match_indices('V') {
        let (before, after) = (&n[..i], &n[i + 1..]);
        let whole = &before[before.trim_end_matches(figure).len()..];
        let part = &after[..after.len() - after.trim_start_matches(|c: char| c.is_ascii_digit()).len()];
        let text = if whole.contains('.') || part.is_empty() {
            whole.to_owned()
        } else {
            format!("{whole}.{part}")
        };
        if let Some(v) = text
            .parse::<f64>()
            .ok()
            .filter(|v| !whole.is_empty() && (0.1..=100.).contains(v))
        {
            let below = before.strip_suffix(whole).is_some_and(|b| b == "-");
            return Some(if below { -v } else { v });
        }
    }
    n.contains("VBUS").then_some(5.)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_say_their_voltage() {
        for (name, wanted) in [
            ("+3V3", Some(3.3)),
            ("/Power/+5V", Some(5.)),
            ("VDD_3.3V", Some(3.3)),
            ("P1V05", Some(1.05)),
            ("-12V", Some(-12.)),
            ("+12V0", Some(12.)),
            ("/Debugger/USB.VBUS", Some(5.)),
            ("VDD", None),
            ("LEVEL1", None),
            ("V1", None),
        ] {
            assert_eq!(volts(name), wanted, "{name}");
        }
        for (name, wanted) in [("GND", true), ("/x/AGND", true), ("VSSA", true), ("+3V3", false)] {
            assert_eq!(is_ground(name), wanted, "{name}");
        }
    }
}
