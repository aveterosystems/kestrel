//! What a drawing promises, on circuits small enough to say it of each pin.

mod again;
mod blocks;
mod diagram;
mod framing;
mod open_pins;
mod parts;
mod sheets;

use std::sync::atomic::{AtomicBool, Ordering};

use ecad_arrange::{Drawing, Error, Join, NewPart, Progress, Request, Watch, arrange};
use ecad_edit::schematic::History;
use ecad_model::{Mirror, Schematic, Symbol};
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
fn every_name_is_on_the_sheet_also_one_that_a_wire_makes_needless() {
    let drawing = draw(&empty(), &amplifier());
    let mut labels: Vec<_> = drawing.schematic.sheets[0].labels.iter().map(|l| &*l.text).collect();
    labels.sort();
    assert_eq!(labels, ["IN", "OUT"]);
    assert!(drawing.unnamed.is_empty() && drawing.figures.overlaps == 0);
    assert_eq!(joined_to(&drawing.schematic, "U1.1"), ["R1.1", "U1.1"]);
}

#[test]
fn a_typed_name_goes_on_its_net_and_joins_no_other() {
    let mut request = amplifier();
    request.nets.iter_mut().for_each(|net| {
        net.name = net.name.take().filter(|name| **name != *"OUT");
    });
    let before = draw(&empty(), &request).schematic;
    let nets = ecad_nets::Nets::build(&before);
    let made_up = nets
        .all()
        .map(|net| nets.name(net))
        .find(|name| name.starts_with("Net-("));
    let made_up = made_up.expect("one has no name");
    let after = ecad_arrange::name_net(&before, made_up, "FEEDBACK").unwrap();
    let after = &after.last().unwrap().schematic;
    assert!(ecad_nets::Nets::build(after).named("/FEEDBACK").is_some());
    assert_eq!(joined_to(&before, "R1.1"), joined_to(after, "R1.1"));
    for (name, why) in [
        ("IN", "Another net is called IN. Choose a different name."),
        ("D[0..3]", "That's the name of a bus."),
    ] {
        assert_eq!(
            ecad_arrange::name_net(&before, made_up, name).unwrap_err().to_string(),
            why
        );
    }
}

/// Two parts in a row leave no room for a name between them.
#[test]
fn a_name_goes_off_to_the_side_where_its_wire_is_short() {
    let part = |name: &str| NewPart::new(resistor(), name);
    let request = Request {
        parts: vec![part("R1"), part("R2")],
        nets: vec![Join::of(Some("A_LONG_NAME_FOR_THE_MIDDLE"), &["R1.2", "R2.1"])],
        ..Request::default()
    };
    let drawing = draw(&empty(), &request);
    assert!(drawing.unnamed.is_empty() && drawing.figures.overlaps == 0);
    assert_eq!(drawing.schematic.sheets[0].labels.len(), 1);
    assert_eq!(joined_to(&drawing.schematic, "R1.2"), ["R1.2", "R2.1"]);
}

#[test]
fn a_net_that_is_there_gets_a_name_and_nothing_moves() {
    let before = draw(&empty(), &amplifier()).schematic;
    let request = Request {
        nets: vec![Join::of(Some("FEEDBACK"), &["U1.2"])],
        ..Request::default()
    };
    let after = draw(&before, &request);
    let places = |s: &Schematic| -> Vec<_> { s.sheets[0].symbols.iter().map(|s| s.place.at).collect() };
    assert_eq!(places(&before), places(&after.schematic));
    assert!(after.unnamed.is_empty() && after.figures.overlaps == 0);
    assert_eq!(joined_to(&after.schematic, "U1.2"), joined_to(&before, "U1.2"));
    let nets = ecad_nets::Nets::build(&after.schematic);
    assert!(nets.named("/FEEDBACK").is_some());
    // And keeps it when its parts are drawn again.
    let again = Request {
        again: vec!["R2".into()],
        ..Request::default()
    };
    let again = draw(&after.schematic, &again).schematic;
    assert!(ecad_nets::Nets::build(&again).named("/FEEDBACK").is_some());
}

#[test]
fn a_name_stays_at_a_connector_even_if_a_pin_says_it() {
    let mut terminal = ecad_model::SymbolDef::clone(&resistor());
    terminal.id = "Connector:Terminal".into();
    let mut driver = terminal.clone();
    driver.units[0].pins[0].name = "A".into();
    let request = Request {
        parts: vec![
            NewPart::new(terminal.into(), "J1"),
            NewPart::new(driver.into(), "D1"),
            NewPart::new(resistor(), "R1"),
        ],
        nets: vec![Join::of(Some("RS485_A"), &["J1.1", "D1.1", "R1.1"])],
        ..Request::default()
    };
    let drawing = draw(&empty(), &request);
    assert!(drawing.unnamed.is_empty());
    assert_eq!(&*drawing.schematic.sheets[0].labels[0].text, "RS485_A");
}

#[test]
fn parts_that_nothing_is_joined_to_stand_together() {
    let names = ["H1", "H2", "H3", "H4"];
    let request = Request {
        parts: names.map(|name| NewPart::new(resistor(), name)).into(),
        ..Request::default()
    };
    let drawn = draw(&empty(), &request).schematic;
    let places: Vec<_> = drawn.sheets[0].symbols.iter().map(|symbol| symbol.place.at).collect();
    let far = places.iter().map(|place| place.distance(places[0])).fold(0.0, f64::max);
    assert!(places.len() == 4 && far < 40e6, "{places:?}");
}

#[test]
fn a_part_goes_beside_the_pin_it_belongs_to() {
    let before = draw(&empty(), &amplifier()).schematic;
    let request = Request {
        parts: vec![NewPart::new(resistor(), "R3")],
        nets: vec![Join::of(None, &["R3.1", "U1.1"])],
        ..Request::default()
    };
    let after = draw(&before, &request).schematic;
    assert_eq!(joined_to(&after, "R3.1"), ["R1.1", "R3.1", "U1.1"]);
    let labels = |schematic: &Schematic| schematic.sheets[0].labels.len();
    assert_eq!(labels(&after), labels(&before));
}

#[test]
fn two_pins_on_the_sheet_are_joined_by_a_wire() {
    let parts = ["R1", "R2"].map(|name| NewPart::new(resistor(), name)).to_vec();
    let before = Request {
        parts,
        ..Request::default()
    };
    let before = draw(&empty(), &before).schematic;
    let request = Request {
        nets: vec![Join::of(None, &["R1.1", "R2.1"])],
        ..Request::default()
    };
    let after = draw(&before, &request).schematic;
    assert_eq!(joined_to(&after, "R1.1"), ["R1.1", "R2.1"]);
    assert!(after.sheets[0].labels.is_empty() && !after.sheets[0].wires.is_empty());
}

/// The amplifier in two groups.
fn in_groups() -> Request {
    let mut request = amplifier();
    let group = |part: &NewPart| {
        if part.reference.starts_with('U') {
            "Amplifier"
        } else {
            "Feedback"
        }
    };
    request
        .parts
        .iter_mut()
        .for_each(|part| part.group = Some(group(part).into()));
    request
}

#[test]
fn a_group_that_is_drawn_again_keeps_its_title() {
    let before = draw(&empty(), &in_groups()).schematic;
    let again = |names: &[&str]| Request {
        again: names.iter().map(|&name| name.into()).collect(),
        ..Request::default()
    };
    let titles = |s: &Schematic| -> Vec<_> { s.sheets[0].texts.iter().map(|t| (t.text.clone(), t.at)).collect() };
    let after = draw(&before, &again(&["U1", "R1", "R2"])).schematic;
    assert_eq!(titles(&after), titles(&before));
    // One part alone goes elsewhere, and the title stays with the others.
    let after = draw(&before, &again(&["R1"])).schematic;
    assert_eq!(titles(&after), titles(&before));
}

#[test]
fn a_flag_added_later_hangs_on_its_net() {
    let before = draw(&empty(), &in_groups()).schematic;
    let flag = NewPart {
        group: Some("Amplifier".into()),
        ..NewPart::new(power_flag(), "#FLG1")
    };
    let request = Request {
        parts: vec![flag],
        nets: vec![Join::of(Some("GND"), &["#FLG1.1"])],
        ..Request::default()
    };
    let after = draw(&before, &request).schematic;
    let titles = |s: &Schematic| -> Vec<_> { s.sheets[0].texts.iter().map(|t| t.text.clone()).collect() };
    assert_eq!(titles(&after), titles(&before));
    let supplies = |s: &Schematic| {
        let symbols = s.sheets[0].symbols.iter();
        let is_supply = |id: &str| id.starts_with("power:") && id != "power:PWR_FLAG";
        symbols.filter(|symbol| is_supply(&symbol.id)).count() + s.sheets[0].labels.len()
    };
    assert_eq!(supplies(&after), supplies(&before), "the flag has a name of its own");
}

#[test]
fn a_part_added_to_a_group_later_stands_near_it_without_another_title() {
    let before = draw(&empty(), &in_groups()).schematic;
    let part = NewPart {
        group: Some("Feedback".into()),
        ..NewPart::new(resistor(), "R9")
    };
    let request = Request {
        parts: vec![part],
        nets: vec![Join::of(Some("OTHER"), &["R9.1"]), Join::of(Some("GND"), &["R9.2"])],
        ..Request::default()
    };
    let after = draw(&before, &request).schematic;
    assert_eq!(after.sheets[0].texts, before.sheets[0].texts);
    let symbols = &after.sheets[0].symbols;
    let far = |of: &str| {
        let place = |name: &str| {
            symbols
                .iter()
                .find(|s| &*s.instances[0].reference == name)
                .unwrap()
                .place
                .at
        };
        place("R9").distance(place(of))
    };
    assert!(far("R1").min(far("R2")) < 40e6, "{} mm", far("R1").min(far("R2")) / 1e6);
}

#[test]
fn what_feeds_stands_left_with_titles_in_line() {
    let part = |reference: &str, group: &str| NewPart {
        group: Some(group.into()),
        ..NewPart::new(amplifiers(), reference)
    };
    let request = Request {
        parts: vec![part("U1", "Output"), part("U2", "Input")],
        nets: vec![
            Join::of(Some("SENSE"), &["U2.3"]),
            Join::of(Some("GAINED"), &["U2.1", "U1.3"]),
            Join::of(Some("DRIVE"), &["U1.1"]),
        ],
        ..Request::default()
    };
    let drawing = draw(&empty(), &request);
    let texts = &drawing.schematic.sheets[0].texts;
    let title = |name: &str| texts.iter().find(|text| &*text.text == name).unwrap().at;
    assert!(title("Input").x < title("Output").x);
    assert_eq!(title("Input").y, title("Output").y);
}

#[test]
fn signs_and_capacitors_hang_on_the_wire_of_their_pin() {
    let mut request = amplifier();
    request.parts.push(NewPart::new(capacitor(), "C1"));
    request.parts.push(NewPart::new(power_flag(), "#FLG1"));
    request.nets.push(Join::of(Some("VCC"), &["U1.8", "C1.1", "#FLG1.1"]));
    request.nets.push(Join::of(Some("GND"), &["C1.2"]));
    let drawing = draw(&empty(), &request);
    assert_eq!(joined_to(&drawing.schematic, "U1.8"), ["C1.1", "U1.8"]);
    let symbols = drawing.schematic.sheets[0].symbols.iter();
    assert_eq!(symbols.filter(|symbol| &*symbol.id == "power:VCC").count(), 1);
    assert!(
        drawing.schematic.sheets[0]
            .labels
            .iter()
            .all(|label| &*label.text != "VCC")
    );
}

#[test]
fn an_amplifier_with_two_supplies_stands_upright() {
    let mut request = amplifier();
    request.nets[5] = Join::of(Some("GND"), &["R2.2", "U1.5"]);
    request.nets.push(Join::of(Some("-12V"), &["U1.4"]));
    request.power.push(supply("-12V", true));
    let drawing = draw(&empty(), &request);
    let symbols = drawing.schematic.sheets[0].symbols.iter();
    let is_upright = |symbol: &Symbol| symbol.place.angle == 0.0 && symbol.mirror == Mirror::None;
    let mut supplies = symbols.filter(|symbol| symbol.unit == 3 || &*symbol.id == "power:-12V");
    assert!(supplies.all(is_upright));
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
