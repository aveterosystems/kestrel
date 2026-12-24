//! Sizes of paper.
//!
//! Ported from KiCad's common/page_info.cpp.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use ecad_model::*;

/// Width and height of a page such as `A4`, `A4 portrait` or `User 200 100`.
pub fn paper(name: &str) -> (Nm, Nm) {
    let mut words = name.split_whitespace();
    let inch = |w: f64, h: f64| (w * 25.4, h * 25.4);
    let (w, h) = match words.next().unwrap_or("") {
        "User" => {
            let mut side = || {
                words
                    .next()
                    .and_then(|w| w.parse::<f64>().ok())
                    .filter(|w| w.is_finite())
            };
            let (w, h) = (side().unwrap_or(297.0), side().unwrap_or(210.0));
            (w.clamp(1.0, 5000.0), h.clamp(1.0, 5000.0))
        }
        "A5" => (210.0, 148.0),
        "A3" => (420.0, 297.0),
        "A2" => (594.0, 420.0),
        "A1" => (841.0, 594.0),
        "A0" => (1189.0, 841.0),
        "A" | "USLetter" => inch(11.0, 8.5),
        "B" | "USLedger" => inch(17.0, 11.0),
        "C" => inch(22.0, 17.0),
        "D" => inch(34.0, 22.0),
        "E" => inch(44.0, 34.0),
        "USLegal" => inch(14.0, 8.5),
        "GERBER" => inch(32.0, 32.0),
        _ => (297.0, 210.0),
    };
    let (w, h) = (mm(w), mm(h));
    if words.next() == Some("portrait") {
        (h, w)
    } else {
        (w, h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paper_has_the_size_its_name_says() {
        assert_eq!(paper("A4"), (mm(297.0), mm(210.0)));
        assert_eq!(paper("A3 portrait"), (mm(297.0), mm(420.0)));
        assert_eq!(paper("User 200.5 100"), (mm(200.5), mm(100.0)));
        assert_eq!(paper("User x 1e99"), (mm(297.0), mm(5000.0)));
        assert_eq!(paper("nonsense"), paper("A4"));
    }
}
