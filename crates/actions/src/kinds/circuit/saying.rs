//! What is said of a circuit that was drawn.

use ecad_arrange::{Drawing, Join, Pin, Request};
use ecad_model::Schematic;

use super::Circuit;
use crate::{
    names,
    words::{counted, listed},
};

/// Says that a sheet got larger paper, and what to do when that is more than most people print.
pub(super) fn larger_paper(circuit: &Circuit, before: &Schematic, drawing: &Drawing) -> Option<String> {
    let of = |schematic: &Schematic| schematic.sheets[circuit.request.sheet as usize].title.paper.clone();
    let now = of(&drawing.schematic);
    let (width, _) = ecad_nets::paper(&now);
    let advice = match width > ecad_nets::paper("A3").0.max(ecad_nets::paper("USLedger").0) {
        true => " Draw what has a function of its own on a new_sheet.",
        false => "",
    };
    (now != of(before)).then(|| format!("The sheet is {now} now, as the blocks had no room.{advice}"))
}

/// Names that had no room on the sheet, each with a pin to go by, as asking for such a name again would make another net.
pub(super) fn without_names(request: &Request, drawing: &Drawing) -> Option<String> {
    let is_left_out = |net: &&Join| net.name.as_ref().is_some_and(|name| drawing.unnamed.contains(name));
    // Flags have no number to be called by.
    let pin = |net: &Join| net.pins.iter().find(|pin| !pin.part.starts_with('#')).cloned();
    let nets = request.nets.iter().filter(is_left_out);
    let all: Vec<String> = nets
        .filter_map(|net| Some(format!("{} at {}", net.name.as_ref()?, pin(net)?)))
        .collect();
    let what = "No room for these names. Give them again with a part beside them in redraw";
    (!all.is_empty()).then(|| format!("{what}: {}", listed(all, 30)))
}

/// A sentence with the pins it's about, if there are any.
pub(super) fn named_pins<'a>(what: &str, pins: impl IntoIterator<Item = &'a Pin>) -> Option<String> {
    let mut pins: Vec<String> = pins.into_iter().map(Pin::to_string).collect();
    pins.sort_by(|a, b| names::by_name(a, b));
    (!pins.is_empty()).then(|| format!("{what}: {}", listed(pins, 30)))
}

/// Such as "Added U1 and C1 to C3 on Supply, and joined 9 pins in 3 nets."
pub(super) fn said(circuit: &Circuit, drawing: &Drawing, before: &Schematic) -> String {
    let request = &circuit.request;
    let mut did = Vec::new();
    // Flags and supplies are no parts to anyone but the program.
    let mut new: Vec<&str> = drawing.references.iter().map(|(_, name)| &**name).collect();
    new.retain(|name| !name.starts_with('#'));
    new.sort_by(|a, b| names::by_name(a, b));
    if !new.is_empty() {
        did.push(format!("added {}", listed(new, 12)));
    }
    if !request.cut.is_empty() {
        did.push(format!(
            "took off {}",
            listed(request.cut.iter().map(Pin::to_string), 6)
        ));
    }
    // A name with one pin joins nothing by itself.
    let is_name = |net: &&Join| net.name.is_some() && net.pins.len() == 1;
    let (names, joins): (Vec<&Join>, Vec<&Join>) = request.nets.iter().partition(is_name);
    let pins: usize = joins.iter().map(|net| net.pins.len()).sum();
    if pins > 0 {
        let nets = counted(joins.len(), "net");
        did.push(format!("joined {} in {nets}", counted(pins, "pin")));
    }
    if !names.is_empty() {
        did.push(format!(
            "named {}",
            listed(names.iter().filter_map(|net| net.name.as_ref()), 12)
        ));
    }
    if !drawing.marked.is_empty() {
        did.push(format!("marked {} as open", counted(drawing.marked.len(), "pin")));
    }
    if !request.notes.is_empty() {
        did.push(format!("wrote {}", counted(request.notes.len(), "note")));
    }
    if !request.title.is_empty() {
        did.push("filled in the title block".into());
    }
    if !request.again.is_empty() {
        did.push(format!("redrew {}", listed(&request.again, 6)));
    }
    if did.is_empty() {
        return "Nothing to do.".into();
    }
    let place = match before.instances.len() {
        1 => String::new(),
        _ => format!(" on {}", circuit.sheet),
    };
    let mut words = format!("{}{place}.", listed(did, 7));
    if let Some(first) = words.get(..1).map(str::to_uppercase) {
        words.replace_range(..1, &first);
    }
    words
}

#[cfg(test)]
mod tests {
    use ecad_arrange::Figures;

    use super::*;

    #[test]
    fn a_name_without_room_is_told_with_a_pin_of_its_part() {
        let request = Request {
            nets: vec![
                Join::of(Some("BUCK_BST"), &["#FLG01.1", "U1.1", "C4.1"]),
                Join::of(Some("BUCK_SW"), &["U1.2"]),
            ],
            ..Request::default()
        };
        let mut drawing = Drawing {
            commands: Vec::new(),
            outcomes: Vec::new(),
            schematic: Schematic::default(),
            references: Vec::new(),
            moved: Vec::new(),
            unnamed: vec!["BUCK_BST".into()],
            marked: Vec::new(),
            figures: Figures::default(),
        };
        let told = without_names(&request, &drawing).unwrap();
        assert!(
            told.starts_with("No room for these names.") && told.ends_with(": BUCK_BST at U1.1"),
            "{told}"
        );
        drawing.unnamed.clear();
        assert_eq!(without_names(&request, &drawing), None);
    }
}
