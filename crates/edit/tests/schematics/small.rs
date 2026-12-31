//! Sheets that are small enough to draw on squared paper. Places are in steps of 1.27 mm.

use std::collections::BTreeSet;
use std::sync::Arc;

use ecad_edit::schematic::{Corners, *};
use ecad_model::*;
use ecad_nets::{Item, Nets};

pub const STEP: Nm = 1_270_000;

pub fn at(x: Nm, y: Nm) -> Point {
    Point::new(x * STEP, y * STEP)
}

/// A part with these pins, by their places from its middle.
pub fn def(id: &str, pins: &[(&str, Nm, Nm)]) -> SymbolDef {
    let pin = |(number, x, y): &(&str, Nm, Nm)| PinDef {
        kind: PinKind::Passive,
        shape: PinShape::Line,
        at: at(*x, *y),
        angle: 0.0,
        length: 0,
        name: "~".into(),
        number: (*number).into(),
        name_size: STEP,
        number_size: STEP,
        visible: true,
    };
    let letters = id.rsplit(':').next().unwrap()[..1].to_owned();
    SymbolDef {
        id: id.into(),
        in_bom: true,
        on_board: true,
        properties: vec![
            field("Reference", &letters),
            field("Value", id.rsplit(':').next().unwrap()),
        ],
        units: vec![UnitDef {
            unit: 1,
            body: 1,
            pins: pins.iter().map(pin).collect(),
            ..UnitDef::default()
        }],
        written: Some(Written {
            text: format!("(symbol \"{id}\")").into(),
            version: 20251024,
        }),
        ..SymbolDef::default()
    }
}

/// Two pins, two steps to the left and right of its middle.
pub fn resistor() -> SymbolDef {
    def("Device:R", &[("1", -2, 0), ("2", 2, 0)])
}

pub fn field(name: &str, value: &str) -> SchProperty {
    SchProperty {
        name: name.into(),
        text: text(value, Point::ZERO),
    }
}

pub fn style() -> TextStyle {
    TextStyle {
        size: (STEP, STEP),
        thickness: None,
        bold: false,
        italic: false,
        mirrored: false,
        h: HAlign::Left,
        v: VAlign::Middle,
        face: None,
    }
}

pub fn text(value: &str, at: Point) -> SchText {
    SchText {
        text: value.into(),
        at,
        angle: 0.0,
        style: style(),
        visible: true,
        boxed: None,
        src: None,
    }
}

pub fn wire(kind: WireKind, start: Point, end: Point) -> Wire {
    Wire {
        kind,
        start,
        end,
        width: 0,
        style: LineStyle::Solid,
        colour: None,
        src: None,
    }
}

pub fn label(name: &str, x: Nm, y: Nm) -> Label {
    Label {
        kind: LabelKind::Local,
        text: name.into(),
        at: at(x, y),
        angle: 0.0,
        style: style(),
        properties: vec![],
        src: None,
    }
}

/// A sheet that is filled one thing at a time.
#[derive(Default)]
pub struct Small(pub Sheet);

impl Small {
    pub fn wires(mut self, ends: &[[Nm; 4]]) -> Self {
        let new = ends
            .iter()
            .map(|&[a, b, c, d]| wire(WireKind::Wire, at(a, b), at(c, d)));
        Arc::make_mut(&mut self.0.wires).extend(new);
        self
    }

    pub fn buses(mut self, ends: &[[Nm; 4]]) -> Self {
        let new = ends.iter().map(|&[a, b, c, d]| wire(WireKind::Bus, at(a, b), at(c, d)));
        Arc::make_mut(&mut self.0.wires).extend(new);
        self
    }

    pub fn dots(mut self, places: &[(Nm, Nm)]) -> Self {
        let new = places.iter().map(|&(x, y)| Junction {
            at: at(x, y),
            diameter: 0,
            src: None,
        });
        Arc::make_mut(&mut self.0.junctions).extend(new);
        self
    }

    pub fn label(mut self, name: &str, x: Nm, y: Nm) -> Self {
        Arc::make_mut(&mut self.0.labels).push(label(name, x, y));
        self
    }

    pub fn entry(mut self, from: (Nm, Nm), to: (Nm, Nm)) -> Self {
        Arc::make_mut(&mut self.0.bus_entries).push((at(from.0, from.1), at(to.0, to.1)));
        self
    }

    pub fn part(mut self, def: SymbolDef, reference: &str, x: Nm, y: Nm) -> Self {
        let library = Arc::make_mut(&mut self.0.library);
        let known = library.iter().position(|d| **d == def);
        let id = def.id.clone();
        let place = known.unwrap_or(library.len());
        if known.is_none() {
            library.push(Arc::new(def));
        }
        let mut properties = vec![
            field("Reference", reference),
            field("Value", id.rsplit(':').next().unwrap()),
        ];
        properties.iter_mut().for_each(|p| p.text.at = at(x, y));
        let symbols = Arc::make_mut(&mut self.0.symbols);
        symbols.push(Symbol {
            uuid: format!("part-{}", symbols.len()).into(),
            def: Some(place),
            id,
            place: Placement {
                at: at(x, y),
                angle: 0.0,
            },
            mirror: Mirror::None,
            unit: 1,
            body: 1,
            in_bom: true,
            on_board: true,
            in_positions: true,
            in_simulation: true,
            do_not_fit: false,
            properties,
            instances: vec![SymbolInstance {
                path: "/top".into(),
                reference: reference.into(),
                unit: 1,
                variants: Vec::new(),
            }],
            src: None,
        });
        self
    }

    pub fn open(mut self) -> History {
        self.0.uuid = "top".into();
        self.0.file = "top.kicad_sch".into();
        let top = SheetInstance {
            sheet: 0,
            parent: None,
            name: "top".into(),
            path: "/top".into(),
            page: "1".into(),
        };
        History::new(Schematic {
            sheets: Arc::new(vec![Arc::new(self.0)]),
            instances: Arc::new(vec![top]),
            ..Default::default()
        })
    }
}

pub fn on(item: Item) -> SheetItem {
    SheetItem { sheet: 0, item }
}

/// The ends of all wires, each from the end that is first, in order.
pub fn wires(history: &History) -> Vec<[Nm; 4]> {
    let steps = |p: Point| {
        assert_eq!((p.x % STEP, p.y % STEP), (0, 0), "off the grid");
        (p.x / STEP, p.y / STEP)
    };
    let sheet = &history.schematic().sheets[0];
    let ends = sheet.wires.iter().map(|w| {
        let ((a, b), (c, d)) = (steps(w.start.min(w.end)), steps(w.start.max(w.end)));
        [a, b, c, d]
    });
    ends.collect::<BTreeSet<_>>().into_iter().collect()
}

pub fn dots(history: &History) -> Vec<(Nm, Nm)> {
    let dots = history.schematic().sheets[0].junctions.iter();
    dots.map(|j| (j.at.x / STEP, j.at.y / STEP))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// The pins that are joined, as `R1.1`, one list for each net with more than one.
pub fn joined(schematic: &Schematic) -> Vec<Vec<String>> {
    let nets = Nets::build(schematic);
    let mut all = Vec::new();
    for net in nets.all() {
        let pins = nets.items(net).iter().filter_map(|&(use_of, item)| {
            let Item::Pin(s, p) = item else { return None };
            let page = ecad_nets::Page::new(schematic, use_of as usize)?;
            let symbol = &page.sheet().symbols[s as usize];
            let pin = ecad_nets::pins(page.sheet(), symbol, page.unit(symbol)).nth(p as usize)?;
            Some(format!("{}.{}", page.reference(symbol), pin.number))
        });
        let mut pins: Vec<String> = pins.collect();
        pins.sort();
        if pins.len() > 1 {
            all.push(pins);
        }
    }
    all.sort();
    all
}

pub fn drag(items: &[Item], x: Nm, y: Nm) -> Command {
    Command::Move {
        items: items.iter().map(|&i| on(i)).collect(),
        by: at(x, y),
        wires: Wires::Follow(Corners::Right),
    }
}
