//! What on a sheet is on the lit nets.

use std::collections::HashMap;

use ecad_model::*;
use ecad_nets::{Item, Net, Page};

use super::paths::Paths;
use crate::{
    geometry,
    schematic::{draw, hops},
};

/// What some nets have on one page.
pub struct Found<'a> {
    /// The ends and the width of each straight piece of wire.
    pub wires: Vec<(Point, Point, Nm)>,
    pub pins: Vec<LitPin>,
    pub dots: Vec<&'a Junction>,
    /// Labels and pins of child sheets, with where they stand.
    pub names: Vec<(Item, Point)>,
}

/// A pin on a lit net.
pub struct LitPin {
    /// Its symbol's place on the sheet.
    pub symbol: u32,
    /// Where wires join it, and where it meets the body.
    pub at: Point,
    pub end: Point,
    pub visible: bool,
}

/// When the light gets where.
pub struct Travel {
    /// Pieces of wire between places, with their widths.
    pub pieces: Vec<(Point, Point, Nm)>,
    arrivals: HashMap<Point, u32>,
    /// The longest way, in nanometres.
    pub reach: f64,
}

impl Travel {
    /// From 0 for the start to 65535 for the furthest place.
    pub fn arrival(&self, at: Point) -> u32 {
        self.arrivals.get(&at).copied().unwrap_or(0)
    }
}

impl<'a> Found<'a> {
    /// What some nets have on one page.
    pub fn on(page: &Page<'a>, nets: &[Net]) -> Self {
        let all = nets
            .iter()
            .flat_map(|&n| page.nets.into_iter().flat_map(move |all| all.items(n)));
        let mut items: Vec<Item> = all.filter(|i| i.0 as usize == page.instance).map(|i| i.1).collect();
        items.sort_unstable();
        items.dedup();
        let mut out = Self {
            wires: vec![],
            pins: vec![],
            dots: vec![],
            names: vec![],
        };
        items.into_iter().for_each(|item| out.add(page, item));
        out
    }

    fn add(&mut self, page: &Page<'a>, item: Item) {
        let sheet = page.sheet();
        match item {
            Item::Wire(i) => {
                let w = &sheet.wires[i as usize];
                let path = hops::path(sheet, page.schematic.wire_hops, w);
                let pieces = path.iter().flat_map(straight);
                self.wires.extend(pieces.map(|(a, b)| (a, b, draw::wire_width(w))));
            }
            Item::BusEntry(i) => {
                let (a, b) = sheet.bus_entries[i as usize];
                self.wires.push((a, b, 0));
            }
            Item::Pin(symbol, k) => {
                let s = &sheet.symbols[symbol as usize];
                if let Some(pin) = ecad_nets::pins(sheet, s, page.unit(s)).nth(k as usize) {
                    let (at, end) = draw::pin_ends(s, pin);
                    self.pins.push(LitPin {
                        symbol,
                        at,
                        end,
                        visible: pin.visible,
                    });
                }
            }
            Item::Junction(i) => self.dots.push(&sheet.junctions[i as usize]),
            Item::Label(i) => self.names.push((item, sheet.labels[i as usize].at)),
            Item::SheetPin(i, k) => {
                let pin = &sheet.children[i as usize].pins[k as usize];
                self.names.push((item, pin.at));
            }
            _ => {}
        }
    }

    /// The light starts on the nearest wire or pin, even if the click was a little off.
    pub fn start(&self, clicked: Option<Point>) -> Option<Point> {
        let nearest = |at: Point| {
            let wires = self.wires.iter().map(|w| (w.0, w.1));
            let all = wires.chain(self.pins.iter().map(|p| (p.at, p.end)));
            let near = |&(a, b): &(Point, Point)| geometry::line_distance(at, a, b);
            let line = all.min_by(|x, y| near(x).total_cmp(&near(y)));
            line.map_or(at, |(a, b)| {
                let (t, d) = (geometry::along(at, a, b), b - a);
                a + Point::new((d.x as f64 * t).round() as Nm, (d.y as f64 * t).round() as Nm)
            })
        };
        let first = self.pins.first().map(|p| p.at).or(self.wires.first().map(|w| w.0));
        clicked.map(nearest).or(first)
    }

    /// How far everything is from a place, along the wires.
    pub fn travel(&self, start: Point) -> Travel {
        let mut paths = Paths::default();
        paths.place(start);
        for &(a, b, _) in &self.wires {
            paths.place(a);
            paths.place(b);
        }
        for pin in &self.pins {
            let (at, end) = (paths.place(pin.at), paths.place(pin.end));
            paths.join(at, end);
        }
        // Labels may stand in the middle of a wire, and get the light as it goes past.
        let beside = self.names.iter().map(|n| n.1).chain(self.dots.iter().map(|d| d.at));
        beside.for_each(|at| {
            paths.place(at);
        });
        let lines: Vec<_> = self.wires.iter().map(|w| (w.0, w.1)).collect();
        let pieces = paths.join_along(&lines);
        let (arrivals, reach) = paths.arrivals(start);
        Travel {
            pieces: pieces.into_iter().map(|(i, a, b)| (a, b, self.wires[i].2)).collect(),
            arrivals,
            reach,
        }
    }
}

/// A piece of wire as lines, along which the light goes over an arc too.
fn straight(piece: &ShapeKind) -> Vec<(Point, Point)> {
    match piece {
        ShapeKind::Line { start, end } => vec![(*start, *end)],
        ShapeKind::Arc(arc) => {
            let along = arc.flatten(geometry::TOLERANCE);
            along.windows(2).map(|two| (two[0], two[1])).collect()
        }
        _ => vec![],
    }
}
