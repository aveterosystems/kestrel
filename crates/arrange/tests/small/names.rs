//! Names for nets that a wire joins already.

use ecad_arrange::{Join, NewPart, Request, name_net};
use ecad_model::Schematic;

use crate::{draw, parts::*};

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
    let after = name_net(&before, made_up, "FEEDBACK").unwrap();
    let after = &after.last().unwrap().schematic;
    assert!(ecad_nets::Nets::build(after).named("/FEEDBACK").is_some());
    assert_eq!(joined_to(&before, "R1.1"), joined_to(after, "R1.1"));
    for (name, why) in [
        ("IN", "Another net is called IN. Choose a different name."),
        ("D[0..3]", "That's the name of a bus."),
    ] {
        assert_eq!(name_net(&before, made_up, name).unwrap_err().to_string(), why);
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

/// Blocks share the sheet anew whenever something is drawn in them, but not for a name.
#[test]
fn blocks_stay_where_they_are_when_a_net_gets_a_name() {
    let mut grouped = amplifier();
    for part in &mut grouped.parts {
        part.group = Some("Amplifier".into());
    }
    let before = draw(&empty(), &grouped).schematic;
    let request = Request {
        nets: vec![Join::of(Some("FEEDBACK"), &["U1.2"])],
        ..Request::default()
    };
    let drawing = draw(&before, &request);
    let (old, new) = (&before.sheets[0], &drawing.schematic.sheets[0]);
    assert_eq!(
        format!("{:?}{:?}", old.shapes, old.title.paper),
        format!("{:?}{:?}", new.shapes, new.title.paper)
    );
    assert_eq!(format!("{:?}", old.symbols), format!("{:?}", new.symbols));
    assert_eq!(drawing.commands.len(), 1);
}
