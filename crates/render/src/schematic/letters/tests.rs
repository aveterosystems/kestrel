use ecad_model::{HAlign, MM, TextStyle, VAlign};

use super::*;
use crate::schematic::painter::PEN;

fn style(h: HAlign) -> TextStyle {
    TextStyle {
        size: (2 * MM, 2 * MM),
        thickness: Some(PEN),
        bold: false,
        italic: false,
        mirrored: false,
        h,
        v: VAlign::Bottom,
        face: None,
    }
}

/// How far the text reaches to the left, up, to the right and down, in ours and in KiCad's letters.
fn reach(text: &str, style: &TextStyle) -> [[f64; 4]; 2] {
    [set(text, style), set_in_strokes(text, style)].map(|set| {
        let set = set.unwrap();
        [set.min[0], set.min[1], set.max[0], set.max[1]]
    })
}

#[test]
fn capitals_reach_as_far_up_and_down_as_kicads() {
    for (bold, size, pen) in [(false, 2, PEN), (true, 2, 2 * MM / 5), (false, 1, PEN), (false, 5, MM)] {
        for v in [VAlign::Top, VAlign::Middle, VAlign::Bottom] {
            let style = TextStyle {
                size: (size * MM, size * MM),
                thickness: Some(pen),
                bold,
                v,
                ..style(HAlign::Left)
            };
            let [ours, kicad] = reach("HE\nHE", &style);
            for side in [1, 3] {
                assert!((ours[side] - kicad[side]).abs() < 10.0, "{ours:?} {kicad:?}");
            }
        }
    }
}

#[test]
fn a_text_starts_or_ends_at_its_anchor() {
    let [left, centre, right] = [HAlign::Left, HAlign::Centre, HAlign::Right].map(|h| reach("HOUSE", &style(h)));
    // Letters of the two fonts have a little more or less room beside them: less than a tenth of the size.
    let near = |a: f64, b: f64| assert!((a - b).abs() < 0.2e6, "{a} {b}");
    near(left[0][0], left[1][0]);
    near(right[0][2], right[1][2]);
    near((centre[0][0] + centre[0][2]) / 2.0, 0.0);
    // It is narrower all the same.
    assert!(left[0][2] < left[1][2] - 0.5e6 && right[0][0] > right[1][0] + 0.5e6);
}

#[test]
fn no_line_gets_wider_than_kicads() {
    let style = style(HAlign::Left);
    let widest = |text: &str| {
        let room = ecad_text::width(text, &style) + 0.2 * style.size.0 as f64;
        let set = set(text, &style).unwrap();
        (
            set.max[0],
            room,
            set.letters.iter().map(|l| l.em[0] / l.em[1]).fold(1.0, f64::min),
        )
    };
    for text in ["WWWWWWWW", "50%_^^^^", "RESET", "0.1 µF"] {
        let (reach, room, _) = widest(text);
        assert!(reach < room + 0.1e6, "{text} {reach} {room}");
    }
    // Only a line that needs it gets narrower, and all of it by the same amount.
    assert!(widest("WWWWWWWW").2 < 1.0);
    assert_eq!(widest("RESET").2, 1.0);
    let two = set("WWWWWWWW\nRESET", &style).unwrap();
    let narrow = two.letters.iter().filter(|l| l.em[0] < l.em[1]).count();
    assert_eq!((narrow, two.letters.len()), (8, 13));
}

#[test]
fn what_the_font_lacks_is_drawn_with_a_pen_as_high_as_the_rest() {
    let style = style(HAlign::Left);
    let whole = set("H", &style).unwrap();
    // A Cyrillic capital of four strokes, which looks like an H with a lid.
    let other = set("П", &style).unwrap();
    assert!(other.letters.is_empty() && !other.lines.is_empty());
    assert!((whole.min[1] - other.min[1]).abs() < 10.0 && (whole.max[1] - other.max[1]).abs() < 10.0);
    let mixed = set("HПH", &style).unwrap();
    assert_eq!((mixed.letters.len(), mixed.lines.len()), (2, other.lines.len()));
    // It has room between its neighbours.
    let ends = |i: usize| mixed.lines.iter().map(move |l| [l.from[0], l.to[0]][i]);
    let width = weight('H') / 1000.0 * mixed.letters[0].em[0];
    assert!(
        ends(0)
            .chain(ends(1))
            .all(|x| x > mixed.letters[0].at[0] + width && x < mixed.letters[1].at[0])
    );
    // A letter that KiCad lacks too is a question mark, and it is one of ours.
    let lost = set("😀", &style).unwrap();
    assert_eq!(lost.letters[0].number, set("?", &style).unwrap().letters[0].number);
}

fn weight(c: char) -> f64 {
    ecad_text::plex::weight(false).letter(c).unwrap().max[0]
}

#[test]
fn a_bar_stays_clear_of_the_letters_under_it() {
    for bold in [false, true] {
        let style = TextStyle {
            bold,
            thickness: Some(if bold { 2 * MM / 5 } else { PEN }),
            ..style(HAlign::Left)
        };
        let (bare, barred) = (set("bdhl", &style).unwrap(), set("~{bdhl}", &style).unwrap());
        let bar = &barred.lines[0];
        assert!(bar.from[1] + bar.pen / 2.0 < bare.min[1] - 0.05e6, "{bold}");
        // It reaches no further up than KiCad's.
        assert!(barred.min[1] > set_in_strokes("~{bdhl}", &style).unwrap().min[1] - 10.0);
    }
}

#[test]
fn nothing_is_drawn_for_nothing() {
    for text in ["", " ", "\n\n", "~{"] {
        assert_eq!(set(text, &style(HAlign::Left)).is_some(), text == "~{", "{text:?}");
    }
    let flat = TextStyle {
        size: (0, 0),
        ..style(HAlign::Left)
    };
    assert!(set("A", &flat).is_none_or(|set| set.letters.iter().all(|l| l.em[0].is_finite())));
}

/// Adds up the packed curves of a letter: how much lies left of those that rise, less those that fall.
#[test]
fn packed_letters_cover_what_their_outlines_hold() {
    let font = ecad_text::plex::weight(false);
    for c in "HOBg8@%".chars() {
        let place = font.place(c).unwrap() as usize;
        let head = packed()[packed::HEAD * place + 1];
        let curves = packed()[(head[0] as usize) + ((head[1] as usize) << 15)..]
            .as_chunks::<2>()
            .0;
        let mut sum = 0.0;
        for [ends, past] in curves.iter().take_while(|c| c[0][0] < i16::MAX) {
            let [y0, y1, x0, x1] = ends.map(|v| f64::from(v) / 8000.0);
            let [y, x] = [past[0], past[1]].map(|v| f64::from(v) / 8000.0);
            sum += area([[x0, y0], [x, y], [x1, y1]]);
        }
        let whole: f64 = font.letters[place]
            .curves
            .iter()
            .map(|c| area(c.map(|p| p.map(|v| v / 1000.0))))
            .sum();
        assert!((sum - whole).abs() < 1e-3 && whole.abs() > 0.05, "{c} {sum} {whole}");
    }
}

/// What lies left of a curve: the integral of x over y.
fn area([a, p, b]: [[f64; 2]; 3]) -> f64 {
    let step = |i: usize| {
        let t = (i as f64 + 0.5) / 200.0;
        let at = |i: usize| (1.0 - t) * ((1.0 - t) * a[i] + t * p[i]) + t * ((1.0 - t) * p[i] + t * b[i]);
        at(0) * 2.0 * ((1.0 - t) * (p[1] - a[1]) + t * (b[1] - p[1])) / 200.0
    };
    (0..200).map(step).sum()
}

#[test]
fn every_letter_fits_the_numbers() {
    for bold in [false, true] {
        for letter in &ecad_text::plex::weight(bold).letters {
            assert!(letter.min.iter().chain(&letter.max).all(|v| v.abs() < 4000.0));
        }
    }
    assert_eq!(packed().len() % WIDE as usize, 0);
}
