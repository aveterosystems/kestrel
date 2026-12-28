//! Changes by hand against the lines that they should come to.

use ecad_render::three::pads::Outline;

use super::*;

const BODY: &str = "[1] X datasheet, page 3
[2] assumed: no radius is given
total 10,6,8 [1]
box black at 0,0,0 size 10,6,8 round 0.3[2] [1]
cut box at 0,0,7 size 2,2,1 [1]
pins metal straight size 0.6 below 3.5 up 1 [1]
";

fn body() -> Body {
    Body::read(BODY).unwrap()
}

#[test]
fn what_can_be_selected_is_in_the_order_it_is_told() {
    let body = body();
    assert_eq!(body.parts(), [Part::Solid(0), Part::Cut(0, 0), Part::Pins(0)]);
    let told: Vec<_> = body
        .told()
        .into_iter()
        .map(|told| (told.what, told.size, told.from))
        .collect();
    let line = |what: &str, size: &str, from: &[usize]| (what.to_owned(), size.to_owned(), from.to_vec());
    assert_eq!(
        told,
        [
            line("Total", "10 × 6 × 8 mm", &[0]),
            line("Black box", "10 × 6 × 8 mm, rounded 0.3", &[0, 1]),
            line("Cut-out, box", "2 × 2 × 1 mm", &[0]),
            line("Straight pins", "⌀ 0.6 mm, 3.5 below the board", &[0]),
        ]
    );
    assert_eq!(body.assumed().collect::<Vec<_>>(), ["no radius is given"]);
}

#[test]
fn a_typed_size_is_from_the_source_of_its_solid() {
    let (mut body, solid) = (body(), Part::Solid(0));
    body.set_length(solid, Length::Round, 500_000).unwrap();
    body.set_length(solid, Length::Size(1), 7_000_000).unwrap();
    let text = body.to_string();
    assert!(text.contains("size 10,7,8 round 0.5 [1]"), "{text}");
    assert!(!text.contains("no radius"), "nothing is from there any more: {text}");
    body.set_word(solid, Word::Source, "X drawing, page 1").unwrap();
    assert_eq!(body.word(solid, Word::Source).unwrap(), "X drawing, page 1");
    assert_eq!(body.word(Part::Cut(0, 0), Word::Source).unwrap(), "X datasheet, page 3");
    assert_eq!(Body::read(&body.to_string()).unwrap(), body);
    let wrong = body.set_word(solid, Word::Source, "somewhere").unwrap_err();
    assert!(wrong.contains("names no page"), "{wrong}");
    assert_eq!(body.length(Part::Solid(4), Length::Round), None);
    assert!(body.set_length(Part::Solid(4), Length::Round, 1).is_err());
}

#[test]
fn copies_come_with_a_step_and_go_with_it() {
    let (mut body, cut) = (body(), Part::Cut(0, 0));
    body.set_word(cut, Word::Copies(0), "3").unwrap();
    body.set_word(cut, Word::Copies(1), "2").unwrap();
    body.set_length(cut, Length::Step(1, 1), 3_000_000).unwrap();
    assert!(
        body.to_string().contains("times 3 by 2.54,0,0 times 2 by 0,3,0"),
        "{body}"
    );
    body.set_word(cut, Word::Copies(0), "1").unwrap();
    assert_eq!(body.rows(cut).len(), 1);
    assert_eq!(body.word(cut, Word::Copies(1)).unwrap(), "1");
    for wrong in ["0", "101", "x", "1.5"] {
        assert!(body.set_word(cut, Word::Copies(0), wrong).is_err(), "{wrong}");
    }
}

#[test]
fn solids_are_added_copied_changed_and_removed() {
    let mut body = Body::default();
    let one = body.add_solid(Form::Box, None);
    assert_eq!(body.to_string(), "[1] user\nbox black at 0,0,0 size 5,3,2 [1]\n");
    body.set_material(one, Material::Blue);
    let two = body.copy(one).unwrap();
    body.set_form(two, Form::Outline(vec![]));
    assert_eq!(
        body.word(two, Word::Points).unwrap(),
        "-2.5,-1.5  2.5,-1.5  2.5,1.5  -2.5,1.5"
    );
    body.set_word(two, Word::Points, "0,0 4,0, 0,3").unwrap();
    assert!(body.set_word(two, Word::Points, "0,0 4,0 0").is_err());
    body.set_along(two, Axis::X);
    assert!(
        body.to_string()
            .contains("outline blue along x at 0,0,0 long 2 points 0,0 4,0 0,3 [1]"),
        "{body}"
    );
    body.set_form(two, Form::Cylinder);
    let pins = body.add_pins();
    body.set_kind(pins, PinKind::Gull);
    body.set_length(pins, Length::Span(0), 6_000_000).unwrap();
    body.set_length(pins, Length::Span(1), 0).unwrap();
    body.set_word(pins, Word::Pads, "1-4, 6").unwrap();
    assert!(
        body.to_string().contains("gull size 0.4,0.15 out 0.7 foot 0.6 span 6"),
        "{body}"
    );
    assert!(body.to_string().contains("pads 1-4 6 [1]"), "{body}");
    assert_eq!(Body::read(&body.to_string()).unwrap(), body);
    body.remove(one);
    body.remove(pins);
    body.remove(pins);
    assert_eq!(body.parts(), [Part::Solid(0)]);
}

#[test]
fn the_total_takes_ranges_and_goes_when_it_is_emptied() {
    let mut body = Body::default();
    body.add_solid(Form::Box, None);
    body.set_whole(Whole::Total(0), "9.9-10.1").unwrap();
    body.set_whole(Whole::Total(1), "6").unwrap();
    body.set_whole(Whole::Source, "X datasheet, page 3").unwrap();
    assert!(body.to_string().contains("total 9.9-10.1,6,9.9-10.1 [2]"), "{body}");
    assert!(body.set_whole(Whole::Total(0), "ten").is_err());
    body.set_whole(Whole::Total(2), " ").unwrap();
    assert_eq!((body.total, body.sources.len()), (None, 1));
}

#[test]
fn a_solid_is_put_on_the_body_that_the_footprint_draws() {
    let mut body = Body::default();
    let drawn = Outline {
        min: [-1.0, -10.0],
        max: [3.0, 0.0],
        round: false,
    };
    body.add_solid(Form::Box, Some(&drawn));
    assert_eq!(body.to_string(), "[1] user\nbox black at 1,5,0 size 4,10,2 [1]\n");
}

#[test]
fn sizes_to_begin_with_are_never_said_to_be_from_a_document() {
    let mut body = Body::read(BODY).unwrap();
    let pins = Part::Pins(0);
    body.set_kind(pins, PinKind::Gull);
    assert!(body.to_string().contains("assumed: a size to begin with"), "{body}");
    assert!(!body.word(pins, Word::Source).unwrap().contains("datasheet"));
    body.set_length(pins, Length::Span(0), 6_000_000).unwrap();
    body.set_length(pins, Length::Foot, 900_000).unwrap();
    // Both bent kinds have the same sizes, so what was typed stays.
    body.set_kind(pins, PinKind::J);
    assert!(body.to_string().contains("foot 0.9 span 6"), "{body}");
}
