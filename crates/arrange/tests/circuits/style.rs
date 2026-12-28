//! How well a sheet keeps to docs/SCHEMATIC_STYLE.md, in figures that need to know which parts are one block.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;

use ecad_arrange::{Figures, Request, figures};
use ecad_model::*;
use ecad_nets::{Item, Nets, Page, pins, touches};

/// The name of the block of each part, by its reference.
pub type Blocks = BTreeMap<String, String>;

/// Which block each part of some requests is in.
pub fn blocks_of(steps: &[Request]) -> Blocks {
    let parts = steps.iter().flat_map(|step| &step.parts);
    let named = parts.filter_map(|part| Some((part.reference.to_string(), part.group.as_ref()?.to_string())));
    named.collect()
}

pub struct Style {
    pub figures: Figures,
    /// Labels too many in blocks: a net that has two in one block is one that a wire could have joined.
    pub labels_within: usize,
    /// Labels in the place of the symbol of a supply or a ground.
    pub boxed_supplies: usize,
    /// Blocks in line with another one at their left or their upper edge, of all of them.
    pub in_line: (usize, usize),
    /// The largest empty rectangle, as a part of what the frame of the sheet holds beside its title block.
    pub largest_gap: f64,
    /// Nets from an output that lead to a block further left, of all that lead to another block.
    pub backwards: (usize, usize),
}

impl fmt::Display for Style {
    /// A row of the table: overlaps, crossings, bends, wire, labels within, boxed supplies, in line, gap, backwards.
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let one = &self.figures;
        write!(
            f,
            "{} | {} | {} | {:.0} mm",
            one.overlaps,
            one.crossings,
            one.bends,
            to_mm(one.wire_length)
        )?;
        write!(f, " | {} | {}", self.labels_within, self.boxed_supplies)?;
        write!(f, " | {} of {}", self.in_line.0, self.in_line.1)?;
        write!(f, " | {:.0} %", 100.0 * self.largest_gap)?;
        write!(f, " | {} of {}", self.backwards.0, self.backwards.1)
    }
}

/// Measures the first sheet of a schematic.
pub fn style(schematic: &Schematic, blocks: &Blocks) -> Style {
    let nets = Nets::build(schematic);
    let page = Page::new(schematic, 0).unwrap();
    let pins = pins_of(&page, blocks);
    Style {
        figures: figures(schematic, &nets, 0),
        labels_within: labels_within(&page, &pins),
        boxed_supplies: boxed_supplies(page.sheet()),
        in_line: in_line(page.sheet(), blocks),
        largest_gap: largest_gap(page.sheet(), &pins),
        backwards: backwards(&nets, &pins),
    }
}

/// A pin of a part on the sheet.
struct PartPin<'a> {
    item: Item,
    at: Point,
    kind: PinKind,
    block: Option<&'a str>,
}

fn is_supply(sheet: &Sheet, symbol: &Symbol) -> bool {
    symbol
        .def
        .and_then(|def| sheet.library.get(def))
        .is_some_and(|def| def.power)
}

fn pins_of<'a>(page: &Page, blocks: &'a Blocks) -> Vec<PartPin<'a>> {
    let sheet = page.sheet();
    let parts = sheet
        .symbols
        .iter()
        .enumerate()
        .filter(|(_, symbol)| !is_supply(sheet, symbol));
    let pins = parts.flat_map(|(n, symbol)| {
        let block = blocks.get(page.reference(symbol)).map(String::as_str);
        let pins = pins(sheet, symbol, page.unit(symbol)).enumerate();
        pins.map(move |(k, pin)| PartPin {
            item: Item::Pin(n as u32, k as u32),
            at: symbol.apply(pin.at),
            kind: pin.kind,
            block,
        })
    });
    pins.collect()
}

/// Which places on the sheet wires join, as the number of the piece that each is on.
fn pieces(sheet: &Sheet, places: impl Iterator<Item = Point>) -> HashMap<Point, usize> {
    let ends = sheet.wires.iter().flat_map(|wire| [wire.start, wire.end]);
    let places: BTreeSet<Point> = places.chain(ends).collect();
    let mut of: HashMap<Point, usize> = places.iter().enumerate().map(|(n, at)| (*at, n)).collect();
    for wire in sheet.wires.iter() {
        let on: Vec<Point> = places
            .iter()
            .copied()
            .filter(|&at| touches(wire.start, wire.end, at, 0))
            .collect();
        let numbers: Vec<usize> = on.iter().map(|at| of[at]).collect();
        let first = numbers.iter().copied().min().unwrap();
        of.values_mut().filter(|n| numbers.contains(n)).for_each(|n| *n = first);
    }
    of
}

fn labels_within(page: &Page, pins: &[PartPin]) -> usize {
    let sheet = page.sheet();
    let named = |label: &&Label| label.kind != LabelKind::Directive;
    let labels: Vec<&Label> = sheet.labels.iter().filter(named).collect();
    let pieces = pieces(
        sheet,
        pins.iter().map(|pin| pin.at).chain(labels.iter().map(|label| label.at)),
    );
    // In which places of each block a name stands.
    let mut places: BTreeMap<(&str, &str), BTreeSet<usize>> = BTreeMap::new();
    for label in labels.iter().filter(|label| !supplies(sheet).contains(&*label.text)) {
        let piece = pieces[&label.at];
        for pin in pins.iter().filter(|pin| pieces[&pin.at] == piece) {
            places
                .entry((pin.block.unwrap_or(""), &label.text))
                .or_default()
                .insert(piece);
        }
    }
    places.values().map(|places| places.len() - 1).sum()
}

fn supplies(sheet: &Sheet) -> BTreeSet<String> {
    let symbols = sheet.symbols.iter().filter(|symbol| is_supply(sheet, symbol));
    let names = symbols.filter_map(|symbol| ecad_nets::property(&symbol.properties, "Value"));
    names.filter(|name| *name != "PWR_FLAG").map(str::to_owned).collect()
}

fn boxed_supplies(sheet: &Sheet) -> usize {
    let supplies = supplies(sheet);
    sheet
        .labels
        .iter()
        .filter(|label| supplies.contains(&*label.text))
        .count()
}

/// The titles of the blocks say where those begin, in every drawing of ours.
fn in_line(sheet: &Sheet, blocks: &Blocks) -> (usize, usize) {
    let names: BTreeSet<&str> = blocks.values().map(String::as_str).collect();
    let titles: Vec<Point> = sheet
        .texts
        .iter()
        .filter(|t| names.contains(&*t.text))
        .map(|t| t.at)
        .collect();
    let is_near = |a: Nm, b: Nm| (a - b).abs() < mm(0.1);
    let is_in_line = |n: &usize| {
        let mut others = titles.iter().enumerate().filter(|(other, _)| other != n);
        others.any(|(_, at)| is_near(at.x, titles[*n].x) || is_near(at.y, titles[*n].y))
    };
    ((0..titles.len()).filter(is_in_line).count(), titles.len())
}

/// Goes by squares of 5 mm with a pin, a wire, a label or a text in or right beside them.
fn largest_gap(sheet: &Sheet, pins: &[PartPin]) -> f64 {
    let side = mm(5.0);
    let (wide, high) = ecad_nets::paper(&sheet.title.paper);
    let (columns, rows) = (((wide - mm(24.0)) / side) as usize, ((high - mm(24.0)) / side) as usize);
    let mut full = vec![vec![false; columns]; rows];
    let mut take = |room: Rect| {
        let square = |v: Nm, most: usize| (((v - mm(12.0)) / side).max(0) as usize).min(most);
        for row in &mut full[square(room.min.y, rows)..square(room.max.y, rows - 1) + 1] {
            row[square(room.min.x, columns)..square(room.max.x, columns - 1) + 1].fill(true);
        }
    };
    let near = |at: Point| Rect::around([at]).grown(mm(2.5));
    pins.iter().for_each(|pin| take(near(pin.at)));
    sheet
        .wires
        .iter()
        .for_each(|wire| take(Rect::around([wire.start, wire.end]).grown(mm(2.5))));
    sheet.labels.iter().for_each(|label| take(near(label.at)));
    for text in sheet.texts.iter().filter(|text| text.visible) {
        let long = text.text.chars().count() as Nm * text.style.size.0;
        let right = if text.style.h == HAlign::Left { long } else { 0 };
        take(Rect::around([text.at, text.at + Point::new(right, 0)]).grown(mm(2.5)));
    }
    take(Rect {
        min: Point::new(wide - mm(120.0), high - mm(44.0)),
        max: Point::new(wide, high),
    });
    let free = full.iter().flatten().filter(|full| !**full).count();
    let most = largest_rectangle(&full);
    if free == 0 {
        0.0
    } else {
        most as f64 / (columns * rows - (24 * 8)) as f64
    }
}

fn largest_rectangle(full: &[Vec<bool>]) -> usize {
    let columns = full[0].len();
    let mut heights = vec![0usize; columns];
    let mut most = 0;
    for row in full {
        for (height, full) in std::iter::zip(&mut heights, row) {
            *height = if *full { 0 } else { *height + 1 };
        }
        for from in 0..columns {
            let mut low = usize::MAX;
            for (n, &height) in heights[from..].iter().enumerate() {
                low = low.min(height);
                most = most.max(low * (n + 1));
            }
        }
    }
    most
}

fn backwards(nets: &Nets, pins: &[PartPin]) -> (usize, usize) {
    let mut rooms: BTreeMap<&str, Rect> = BTreeMap::new();
    for pin in pins {
        if let Some(block) = pin.block {
            rooms.entry(block).or_insert(Rect::EMPTY).add(pin.at);
        }
    }
    let mut on: BTreeMap<ecad_nets::Net, Vec<&PartPin>> = BTreeMap::new();
    for pin in pins {
        if let Some(net) = nets.net(0, pin.item) {
            on.entry(net).or_default().push(pin);
        }
    }
    let (mut back, mut all) = (0, 0);
    for pins in on.values() {
        let drives = |pin: &&&PartPin| matches!(pin.kind, PinKind::Output | PinKind::PowerOut);
        let Some(from) = pins.iter().find(drives).and_then(|pin| pin.block) else {
            continue;
        };
        let others: BTreeSet<&str> = pins.iter().filter_map(|pin| pin.block).filter(|b| *b != from).collect();
        all += others.len();
        back += others
            .iter()
            .filter(|other| rooms[*other].max.x < rooms[from].min.x)
            .count();
    }
    (back, all)
}
