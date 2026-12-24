use super::*;
use crate::Program;

fn options() -> Options {
    let program = Program {
        vendor: "V".into(),
        name: "N".into(),
        version: "1".into(),
    };
    Options::new("board", program)
}

fn mark(ink: Ink) -> Mark<'static> {
    Mark {
        ink,
        clear: false,
        function: None,
        owner: Owner::default(),
    }
}

/// What follows the header.
fn body(marks: &[Mark]) -> String {
    let (text, left_out) = document(&[], marks, &options());
    assert!(left_out.is_empty());
    text.split_once("G75*\nG01*\n").unwrap().1.to_owned()
}

fn arc(start: (f64, f64), mid: (f64, f64), end: (f64, f64)) -> Mark<'static> {
    let [start, mid, end] = [start, mid, end].map(|(x, y)| Point::mm(x, y));
    let arc = Arc3 { start, mid, end };
    mark(Ink::Arc { arc, width: 100_000 })
}

#[test]
fn arcs_turn_the_right_way() {
    // From the right to the top of the screen, which is anticlockwise.
    let quarter = body(&[arc((5.0, 0.0), (4.0, -3.0), (0.0, -5.0))]);
    assert_eq!(
        quarter,
        "%ADD10C,0.1*%\nD10*\nG03*\nX5000000Y0D02*\nX0Y5000000I-5000000J0D01*\nM02*\n"
    );
}

#[test]
fn a_circle_is_two_halves_and_a_speck_is_a_flash() {
    let circle = body(&[arc((1.0, 0.0), (-1.0, 0.0), (1.0, 0.0))]);
    assert_eq!(circle.matches("D01*").count(), 2);
    assert!(circle.contains("X-1000000Y0I-1000000J0D01*\nX1000000Y0I1000000J0D01*"));
    let dot = Point::mm(3.0, 4.0);
    let speck = body(&[mark(Ink::Line {
        start: dot,
        end: dot,
        width: 1000,
    })]);
    assert!(speck.ends_with("D10*\nX3000000Y-4000000D03*\nM02*\n"));
}

#[test]
fn attributes_are_set_once_and_taken_back() {
    let owned = |part, net, number| Mark {
        owner: Owner {
            part,
            net,
            pin: Some(crate::image::Pin { number, name: None }),
        },
        ..mark(Ink::Flash {
            aperture: Aperture::circle(1000),
            at: Point::ZERO,
        })
    };
    let text = body(&[
        owned(Some("R1"), Some("GND"), "1"),
        owned(Some("R1"), Some("GND"), "2"),
        mark(Ink::Region(vec![vec![
            Point::ZERO,
            Point::mm(1.0, 0.0),
            Point::mm(0.0, 1.0),
        ]])),
    ]);
    for (what, count) in [
        ("%TO.P,R1,1*%", 1),
        ("%TO.P,R1,2*%", 1),
        ("%TO.N,GND*%", 1),
        ("%TO.C", 0),
    ] {
        assert_eq!(text.matches(what).count(), count, "{what}");
    }
    assert!(text.contains("%TD.P*%\n%TD.N*%\nG36*\n"), "{text}");
}

#[test]
fn a_hole_that_meets_the_outside_at_a_corner_opens_there() {
    let ring = |corners: &[(Nm, Nm)]| corners.iter().map(|&(x, y)| Point::new(x, y)).collect();
    let notched = ring(&[(1000, 0), (3000, 0), (3000, 3000), (0, 3000), (0, 1000), (1000, 1000)]);
    let hole = ring(&[(1000, 1000), (2000, 1000), (2000, 2000), (1000, 2000)]);
    let text = body(&[mark(Ink::Region(vec![notched, hole]))]);
    let mut places: Vec<&str> = text.lines().filter_map(|l| l.strip_suffix("D01*")).collect();
    let count = places.len();
    places.sort();
    places.dedup();
    // The hole opens to the outside there, by a few nanometres.
    assert_eq!((places.len(), text.matches("G36").count()), (count, 1), "{text}");
}

#[test]
fn what_is_out_of_reach_is_left_out_whole_and_told() {
    let far = Point::mm(3000.0, 0.0);
    let line = mark(Ink::Line {
        start: Point::ZERO,
        end: far,
        width: 1000,
    });
    let (text, left_out) = document(&[], &[line], &options());
    assert_eq!(left_out, [far]);
    assert!(!text.contains("D0"));
}
