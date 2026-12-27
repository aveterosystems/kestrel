//! What a drawing promises, on circuits small enough to say it of each pin.

mod parts;

use std::sync::atomic::{AtomicBool, Ordering};

use ecad_arrange::{Drawing, Error, Join, NewPart, Pin, Progress, Request, Watch, arrange};
use ecad_edit::schematic::History;
use ecad_model::Schematic;
use parts::*;

fn draw(schematic: &Schematic, request: &Request) -> Drawing {
    arrange(schematic, request, Watch::default()).unwrap()
}

fn refusal(schematic: &Schematic, request: &Request) -> String {
    arrange(schematic, request, Watch::default()).unwrap_err().to_string()
}

#[test]
fn pins_are_joined_as_asked_and_undone_in_one_step() {
    let drawing = draw(&empty(), &amplifier());
    assert_eq!(joined_to(&drawing.schematic, "R1.2"), ["R1.2", "R2.1", "U1.2"]);
    assert_eq!(joined_to(&drawing.schematic, "U1.1"), ["R1.1", "U1.1"]);
    assert_eq!(joined_to(&drawing.schematic, "U1.4"), ["R2.2", "U1.4", "U1.5"]);
    assert_eq!(joined_to(&drawing.schematic, "U1.6"), ["U1.6", "U1.7"]);
    assert_eq!(drawing.figures.overlaps, 0);

    let mut history = History::new(empty());
    history.apply_as_one(&drawing.outcomes, "Draw circuit");
    assert_eq!(joined_to(history.schematic(), "R1.2").len(), 3);
    history.undo();
    assert!(history.schematic().sheets[0].symbols.is_empty());
}

#[test]
fn the_same_request_gives_the_same_drawing() {
    let first = look(&draw(&empty(), &amplifier()));
    assert!((0..3).all(|_| look(&draw(&empty(), &amplifier())) == first));
}

#[test]
fn supplies_point_up_and_grounds_down_with_only_their_names() {
    let drawing = draw(&empty(), &amplifier());
    let symbols = drawing.schematic.sheets[0].symbols.iter();
    let supplies: Vec<_> = symbols.filter(|s| s.id.starts_with("power:")).collect();
    assert!(!supplies.is_empty());
    for supply in supplies {
        let shown: Vec<_> = supply.properties.iter().filter(|p| p.text.visible).collect();
        assert!(matches!(shown[..], [name] if &*name.name == "Value"));
        let is_below = shown[0].text.at.y > supply.place.at.y;
        assert_eq!(is_below, &*supply.id == "power:GND");
    }
}

#[test]
fn a_pin_is_cut_and_joined_to_another_net() {
    let before = draw(&empty(), &amplifier()).schematic;
    let request = Request {
        nets: vec![Join::of(None, &["R1.2", "U1.3"])],
        ..cut("R1", &["R1.2"])
    };
    let after = draw(&before, &request).schematic;
    assert_eq!(joined_to(&after, "U1.3"), ["R1.2", "U1.3"]);
    assert_eq!(joined_to(&after, "U1.2"), ["R2.1", "U1.2"]);
    assert_eq!(joined_to(&after, "U1.1"), ["R1.1", "U1.1"]);
}

#[test]
fn what_nobody_asked_about_stays_where_it_is() {
    let before = draw(&empty(), &amplifier()).schematic;
    let after = draw(&before, &cut("R2", &["R2.1"])).schematic;
    let place = |s: &Schematic, id: &str| -> Vec<_> {
        let symbols = s.sheets[0].symbols.iter();
        symbols.filter(|s| &*s.id == id).map(|s| s.place.at).collect()
    };
    assert_eq!(place(&before, "Amplifier:Two"), place(&after, "Amplifier:Two"));
    assert_eq!(joined_to(&after, "U1.2"), ["R1.2", "U1.2"]);
    assert_eq!(joined_to(&after, "R2.2"), ["R2.2", "U1.4", "U1.5"]);
}

#[test]
fn a_new_part_gets_the_next_number_and_joins_what_is_there() {
    let before = draw(&empty(), &amplifier()).schematic;
    let request = Request {
        parts: vec![NewPart::new(resistor(), "R?")],
        nets: vec![Join::of(None, &["R?.1", "U1.2"]), Join::of(None, &["R?.2", "U1.1"])],
        ..Request::default()
    };
    let after = draw(&before, &request);
    assert_eq!(after.references, [("R?".into(), "R3".into())]);
    assert_eq!(joined_to(&after.schematic, "R3.1"), ["R1.2", "R2.1", "R3.1", "U1.2"]);
    assert_eq!(joined_to(&after.schematic, "R3.2"), ["R1.1", "R3.2", "U1.1"]);
}

#[test]
fn a_name_that_tells_nothing_is_left_out_and_reported() {
    let drawing = draw(&empty(), &amplifier());
    let labels: Vec<_> = drawing.schematic.sheets[0].labels.iter().map(|l| &*l.text).collect();
    assert_eq!(drawing.unnamed.iter().map(|n| &**n).collect::<Vec<_>>(), ["OUT"]);
    assert_eq!(labels, ["IN"]);
}

#[test]
fn unused_pins_are_marked() {
    let request = Request {
        parts: vec![NewPart::new(resistor(), "R1")],
        unused: vec![Pin::read("R1.2")],
        ..Request::default()
    };
    assert_eq!(draw(&empty(), &request).schematic.sheets[0].no_connects.len(), 1);
}

#[test]
fn what_cannot_be_done_is_said() {
    let before = draw(&empty(), &amplifier()).schematic;
    let nets = |nets| Request {
        nets,
        ..Request::default()
    };
    let short = nets(vec![Join::of(Some("VCC"), &["R2.2"])]);
    assert_eq!(
        refusal(&before, &short),
        "That would join GND and VCC. Cut the pins from one of them first."
    );
    assert!(refusal(&before, &nets(vec![Join::of(None, &["R9.1", "R1.1"])])).contains("R9"));
    assert!(refusal(&before, &nets(vec![Join::of(None, &["R2.7", "R1.1"])])).contains('7'));
    let many = Request {
        parts: (1..400).map(|n| NewPart::new(resistor(), &format!("R{n}"))).collect(),
        ..Request::default()
    };
    assert!(refusal(&empty(), &many).starts_with("No room on this sheet. It needs "));
}

#[test]
fn it_stops_and_says_how_far_it_is() {
    let stop = AtomicBool::new(true);
    let watch = Watch {
        stop: Some(&stop),
        ..Watch::default()
    };
    assert_eq!(arrange(&empty(), &amplifier(), watch).unwrap_err(), Error::Stopped);
    let is_done = AtomicBool::new(false);
    let note = |now: Progress| is_done.store(now.done == now.of, Ordering::Relaxed);
    let watch = Watch {
        progress: Some(&note),
        ..Watch::default()
    };
    arrange(&empty(), &amplifier(), watch).unwrap();
    assert!(is_done.load(Ordering::Relaxed));
}
