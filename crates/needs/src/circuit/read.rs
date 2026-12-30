//! Reading a circuit from a board and its schematic.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ecad_model::{Board, Footprint, NetId, PinKind, Rect, Schematic, ShapeKind, Sheet};
use ecad_nets::{Page, is_ground, net_short, pins, property, stacked, volts};
use ecad_text::{Value, plain};

use super::{Circuit, DrawnAt, Net, Part, Pin, sort::Sort};

/// What the schematic says of one part.
#[derive(Default)]
struct Drawn {
    symbol: String,
    description: String,
    pins: HashMap<String, DrawnPin>,
}

struct DrawnPin {
    name: Arc<str>,
    kind: PinKind,
    at: DrawnAt,
}

impl<'a> Circuit<'a> {
    /// Reads the parts of the board, and what the schematic says of each. A schematic without sheets is fine: the
    /// board has the names of the pins as well.
    pub fn read(board: &'a Board, schematic: &Schematic) -> Self {
        let (drawn, power_names) = drawn(schematic);
        let none = Drawn::default();
        let mut seen = HashSet::new();
        let one = |footprint: &Arc<Footprint>| {
            // Of two parts with one name, the schematic means the first.
            let is_first = seen.insert(footprint.reference().to_owned());
            let drawn = drawn.get(footprint.reference()).filter(|_| is_first);
            part(footprint, drawn.unwrap_or(&none))
        };
        let parts: Vec<Part> = board.footprints.iter().map(one).collect();
        let mut nets: Vec<Net> = board.nets.iter().map(|net| named(&net.name)).collect();
        for (at, part) in parts.iter().enumerate() {
            for (k, pin) in part.pins.iter().enumerate() {
                if let Some(net) = nets.get_mut(pin.net.0 as usize) {
                    net.pins.push((at, k));
                }
            }
        }
        let mut circuit = Self {
            board,
            parts,
            nets,
            power_names,
        };
        circuit.guess_kinds();
        circuit
    }
}

fn named(name: &str) -> Net {
    Net {
        short: net_short(name),
        is_ground: is_ground(name),
        volts: volts(name),
        pins: vec![],
    }
}

fn part(footprint: &Footprint, drawn: &Drawn) -> Part {
    let mut pins: Vec<Pin> = vec![];
    for of in footprint.pads.iter() {
        let is_known = pins.iter().any(|p| p.number == of.number && p.net == of.net);
        if of.net == NetId::NONE || is_known {
            continue;
        }
        let known = drawn.pins.get(&*of.number);
        let name = known.map(|p| &p.name).or(of.function.as_ref());
        pins.push(Pin {
            number: of.number.clone(),
            name: pin_name(name.map_or("", |n| n), &of.number),
            kind: known.map_or_else(|| kind(&of.pin_type), |p| p.kind),
            net: of.net,
            drawn: known.map(|p| p.at),
        });
    }
    let reference = footprint.reference().to_owned();
    let about = format!("{} {} {}", drawn.symbol, footprint.library, footprint.value()).to_lowercase();
    let sort = Sort::of(&reference, &about, &pins);
    Part {
        amount: amount(footprint.value(), sort),
        description: format!(
            "{} {}",
            drawn.description,
            footprint.description.as_deref().unwrap_or("")
        )
        .to_lowercase(),
        reference,
        sort,
        about,
        pins,
    }
}

/// A name that says something, and nothing for one that is only the number again.
fn pin_name(name: &str, number: &str) -> String {
    let name = plain(name).to_uppercase();
    let is_number = name == number.to_uppercase() || name == format!("{number}_{number}").to_uppercase();
    if is_number || name == "~" || name.starts_with("PAD") {
        String::new()
    } else {
        name
    }
}

/// The value in ohms, farads or henries.
fn amount(value: &str, sort: Sort) -> Option<f64> {
    let (letters, unit) = match sort {
        Sort::Resistor => ("R", 1),
        Sort::Capacitor => ("C", 2),
        Sort::Coil => ("L", 3),
        _ => return None,
    };
    Value::read(value, letters)
        .size()
        .filter(|size| size.0 == unit)
        .map(|size| size.1)
}

/// What a pad says its pin is, for boards whose schematic is not there.
fn kind(text: &str) -> PinKind {
    match text.split('+').next().unwrap_or("") {
        "power_in" => PinKind::PowerIn,
        "power_out" => PinKind::PowerOut,
        "input" => PinKind::Input,
        "output" => PinKind::Output,
        "bidirectional" => PinKind::Bidirectional,
        "tri_state" => PinKind::TriState,
        "open_collector" => PinKind::OpenCollector,
        "open_emitter" => PinKind::OpenEmitter,
        "passive" => PinKind::Passive,
        _ => PinKind::Unspecified,
    }
}

/// What the schematic says of each part, and what its power symbols are called.
fn drawn(schematic: &Schematic) -> (HashMap<&str, Drawn>, HashSet<String>) {
    let mut parts: HashMap<&str, Drawn> = HashMap::new();
    let mut power = HashSet::new();
    for page in (0..schematic.instances.len()).filter_map(|i| Page::new(schematic, i)) {
        let sheet = page.sheet();
        let frames = frames(sheet);
        for symbol in sheet.symbols.iter() {
            let def = symbol.def.and_then(|d| sheet.library.get(d));
            if def.is_some_and(|d| d.power) {
                power.extend(property(&symbol.properties, "Value").map(net_short));
            }
            let reference = page.reference(symbol);
            if reference.starts_with('#') {
                continue;
            }
            let drawn = parts.entry(reference).or_default();
            drawn.symbol = symbol.id.to_string();
            drawn.description = property(&symbol.properties, "Description").unwrap_or("").to_owned();
            // Of a frame in a frame it is in the smaller one.
            let is_in = |frame: &usize| frames[*frame].contains(symbol.place.at);
            let frame = (0..frames.len()).find(is_in);
            for pin in pins(sheet, symbol, page.unit(symbol)) {
                let numbers = stacked(&pin.number).unwrap_or_else(|| vec![pin.number.to_string()]);
                let at = DrawnAt {
                    page: page.instance,
                    frame,
                    at: symbol.apply(pin.at),
                };
                drawn.pins.extend(numbers.into_iter().map(|number| {
                    let (name, kind) = (pin.name.clone(), pin.kind);
                    (number, DrawnPin { name, kind, at })
                }));
            }
        }
    }
    (parts, power)
}

/// The rectangles on a sheet, the smallest first.
fn frames(sheet: &Sheet) -> Vec<Rect> {
    let rects = sheet.shapes.iter().filter_map(|shape| match shape.kind {
        ShapeKind::Rect { a, b, .. } => Some(Rect::around([a, b])),
        _ => None,
    });
    let mut frames: Vec<Rect> = rects.collect();
    frames.sort_by_key(|r| (r.max.x - r.min.x) + (r.max.y - r.min.y));
    frames
}
