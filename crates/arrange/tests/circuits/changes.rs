//! Changes to a circuit that is drawn already.

use std::collections::BTreeSet;

use ecad_arrange::{Drawing, Join, NewPart, Pin, Request, Watch, arrange};
use ecad_kicad::{LoadedSchematic, load_schematic};

use crate::common::Folder;
use crate::made::CIRCUITS;
use crate::read_back::{Joined, draw, ours, picture, save, theirs};
use crate::words::{request, symbol};

/// A circuit that was drawn, saved and opened again.
struct Drawn {
    _folder: Folder,
    loaded: LoadedSchematic,
    name: String,
}

impl Drawn {
    fn of(name: &str, step: &str) -> Self {
        let text = CIRCUITS.iter().find(|c| c.0 == name).unwrap().1;
        let folder = Folder::new(name);
        let (loaded, drawing) = draw(&folder, &request(text)).unwrap();
        let path = save(&loaded, &drawing);
        Self {
            _folder: folder,
            loaded: load_schematic(&path).unwrap(),
            name: format!("{name}-{step}"),
        }
    }

    /// Draws a change, and compares the nets with those from before as they should have become.
    fn change(&self, request: &Request, change: impl Fn(&mut Vec<BTreeSet<String>>)) -> Drawing {
        let drawing = arrange(&self.loaded.schematic, request, Watch::default()).unwrap();
        let mut wanted: Vec<BTreeSet<String>> = ours(&self.loaded.schematic).into_iter().collect();
        change(&mut wanted);
        let wanted: Joined = wanted.into_iter().filter(|set| set.len() > 1).collect();
        assert_eq!(ours(&drawing.schematic), wanted, "{}", self.name);
        let path = save(&self.loaded, &drawing);
        picture(&self.name, &path);
        let theirs: Joined = theirs(&path).into_values().filter(|set| set.len() > 1).collect();
        assert_eq!(theirs, wanted, "{} in KiCad", self.name);
        drawing
    }
}

fn set_of<'a>(sets: &'a mut [BTreeSet<String>], pin: &str) -> &'a mut BTreeSet<String> {
    sets.iter_mut().find(|set| set.contains(pin)).unwrap()
}

#[test]
#[ignore = "needs KiCad and its libraries"]
fn a_part_goes_from_one_net_to_another() {
    let drawn = Drawn::of("sensor", "cut");
    let request = Request {
        again: vec!["R1".into()],
        cut: vec![Pin::read("R1.2")],
        nets: vec![Join::of(Some("SCL"), &["R1.2"])],
        ..Request::default()
    };
    let drawing = drawn.change(&request, |sets| {
        set_of(sets, "U1.3").remove("R1.2");
        set_of(sets, "U1.4").insert("R1.2".into());
    });
    assert!(drawing.moved.is_empty());
}

#[test]
#[ignore = "needs KiCad and its libraries"]
fn a_pin_is_cut_where_it_is() {
    let drawn = Drawn::of("ldo", "loose");
    let request = Request {
        cut: vec![Pin::read("C3.1")],
        ..Request::default()
    };
    drawn.change(&request, |sets| {
        set_of(sets, "U1.2").remove("C3.1");
    });
}

#[test]
#[ignore = "needs KiCad and its libraries"]
fn pins_that_are_there_are_joined() {
    let drawn = Drawn::of("sensor", "join");
    let request = Request {
        nets: vec![Join::of(None, &["U1.5", "R1.2"])],
        cut: vec![Pin::read("U1.5")],
        ..Request::default()
    };
    drawn.change(&request, |sets| {
        set_of(sets, "U1.5").remove("U1.5");
        set_of(sets, "R1.2").insert("U1.5".into());
    });
}

#[test]
#[ignore = "needs KiCad and its libraries"]
fn a_part_is_added_to_nets_that_are_there() {
    let drawn = Drawn::of("sensor", "add");
    let request = Request {
        parts: vec![
            NewPart::new(symbol("Device:C"), "C?"),
            NewPart::new(symbol("Device:R"), "R?"),
        ],
        nets: vec![
            Join::of(Some("SDA"), &["C?.1", "R?.1"]),
            Join::of(Some("GND"), &["C?.2"]),
            Join::of(Some("PROBE"), &["R?.2"]),
        ],
        ..Request::default()
    };
    let drawing = drawn.change(&request, |sets| {
        set_of(sets, "U1.3").extend(["C3.1".into(), "R3.1".into()]);
        set_of(sets, "U1.1").insert("C3.2".into());
    });
    let references: Vec<&str> = drawing.references.iter().map(|r| &*r.1).collect();
    assert_eq!(references, ["C3", "R3"]);
}

#[test]
#[ignore = "needs KiCad and its libraries"]
fn a_whole_circuit_is_drawn_again() {
    for (name, text) in CIRCUITS {
        let drawn = Drawn::of(name, "again");
        let parts = request(text).parts;
        let request = Request {
            again: parts.iter().map(|part| part.reference.clone()).collect(),
            ..Request::default()
        };
        let drawing = drawn.change(&request, |_| {});
        let sheet = &drawing.schematic.sheets[0];
        let named = |s: &ecad_model::Symbol| {
            parts
                .iter()
                .any(|p| ecad_nets::property(&s.properties, "Reference") == Some(&p.reference))
        };
        let units: usize = drawn.loaded.schematic.sheets[0]
            .symbols
            .iter()
            .filter(|s| named(s))
            .count();
        assert_eq!(sheet.symbols.iter().filter(|s| named(s)).count(), units, "{name}");
    }
}

#[test]
#[ignore = "needs KiCad and its libraries"]
fn nets_with_names_of_their_own_are_not_joined() {
    let drawn = Drawn::of("sensor", "short");
    let short = Request {
        nets: vec![Join::of(Some("+3V3"), &["U1.1"])],
        ..Request::default()
    };
    let error = arrange(&drawn.loaded.schematic, &short, Watch::default()).unwrap_err();
    assert_eq!(
        error.to_string(),
        "That would join GND and +3V3. Cut the pins from one of them first."
    );
}
