//! How far light travels along a net's wires from the place that was clicked.

use std::{
    cmp::Reverse,
    collections::{BTreeMap, BinaryHeap, HashMap},
};

use ecad_model::*;
use ecad_nets::{Item, Net};

use super::{
    SheetScene,
    draw::{self, Drawing, Level, Painter, Shade, Step, WIRE},
};
use crate::{
    geometry::{self, Solid},
    mesh::local,
    scene::{Class, Ink, LINE, Prim, bits},
};

/// Lit nets, ready to draw. Make one with [`SheetScene::light`] away from the drawing thread.
#[derive(Debug, Default)]
pub struct SheetLight {
    pub nets: Vec<Net>,
    /// The furthest the light goes, in nanometres.
    pub reach: f64,
    /// Symbols on the net in their own colours, over the dimmed sheet.
    pub(crate) around: Drawing,
    /// Wires for the glow, with how far the light is at each end.
    pub(crate) glow: Vec<Prim>,
    /// Everything that turns gold.
    pub(crate) gold: Drawing,
}

/// The places light goes through and the ways between them.
#[derive(Default)]
struct Paths {
    at: HashMap<Point, usize>,
    places: Vec<Point>,
    next: Vec<Vec<(usize, u64)>>,
}

impl Paths {
    fn place(&mut self, p: Point) -> usize {
        *self.at.entry(p).or_insert_with(|| {
            self.places.push(p);
            self.next.push(vec![]);
            self.places.len() - 1
        })
    }

    fn join(&mut self, a: usize, b: usize) {
        let d = self.places[a].distance(self.places[b]) as u64;
        self.next[a].push((b, d));
        self.next[b].push((a, d));
    }

    fn far(&self, start: usize) -> Vec<Option<u64>> {
        let mut far = vec![None; self.places.len()];
        let mut todo = BinaryHeap::from([Reverse((0, start))]);
        while let Some(Reverse((d, i))) = todo.pop() {
            if far[i].is_some() {
                continue;
            }
            far[i] = Some(d);
            todo.extend(self.next[i].iter().map(|&(to, step)| Reverse((d + step, to))));
        }
        far
    }
}

impl SheetScene {
    /// Lights nets from the place that was clicked, or from any pin when there was none.
    /// It covers this sheet: make one for the scene of each other sheet the net is on.
    pub fn light(&self, nets: &[Net], from: Option<Point>) -> SheetLight {
        let page = self.paper();
        let sheet = page.sheet();
        let mut items: Vec<Item> = nets
            .iter()
            .flat_map(|&n| self.nets.items(n))
            .filter(|i| i.0 as usize == self.instance)
            .map(|i| i.1)
            .collect();
        items.sort_unstable();
        items.dedup();

        let mut lines = vec![];
        let mut pins = vec![];
        let mut dots = vec![];
        for &item in &items {
            match item {
                Item::Wire(i) => {
                    let w = &sheet.wires[i as usize];
                    lines.push((w.start, w.end, draw::wire_width(w)));
                }
                Item::BusEntry(i) => {
                    let (a, b) = sheet.bus_entries[i as usize];
                    lines.push((a, b, 0));
                }
                Item::Pin(i, k) => {
                    let s = &sheet.symbols[i as usize];
                    if let Some(pin) = ecad_nets::pins(sheet, s, page.unit(s)).nth(k as usize) {
                        let (a, b) = draw::pin_ends(s, pin);
                        pins.push((i, a, b, pin.visible));
                    }
                }
                Item::Junction(i) => dots.push(&sheet.junctions[i as usize]),
                _ => {}
            }
        }

        // The light starts on the nearest wire or pin, even if the click was a little off.
        let ends = |l: &(Point, Point, Nm)| (l.0, l.1);
        let start = from.map(|at| {
            let all = lines.iter().map(ends).chain(pins.iter().map(|p| (p.1, p.2)));
            let near = |&(a, b): &(Point, Point)| geometry::line_distance(at, a, b);
            let line = all.min_by(|x, y| near(x).total_cmp(&near(y)));
            line.map_or(at, |(a, b)| {
                let (t, d) = (geometry::along(at, a, b), b - a);
                a + Point::new((d.x as f64 * t).round() as Nm, (d.y as f64 * t).round() as Nm)
            })
        });
        let start = start.or(pins.first().map(|p| p.1)).or(lines.first().map(|l| l.0));
        let start = start.unwrap_or(self.origin);

        let mut paths = Paths::default();
        let first = paths.place(start);
        lines.iter().for_each(|&(a, b, _)| {
            paths.place(a);
            paths.place(b);
        });
        for &(_, a, b, _) in &pins {
            let (a, b) = (paths.place(a), paths.place(b));
            paths.join(a, b);
        }
        // Labels may stand in the middle of a wire, and get the light as it goes past.
        let mut texts = vec![];
        for &item in &items {
            let at = match item {
                Item::Label(i) => sheet.labels[i as usize].at,
                Item::SheetPin(i, k) => sheet.children[i as usize].pins[k as usize].at,
                _ => continue,
            };
            texts.push((item, paths.place(at)));
        }
        dots.iter().for_each(|j| {
            paths.place(j.at);
        });
        // By x, so that only places beside a line are looked at.
        let mut order: Vec<(Point, usize)> = paths.places.iter().copied().zip(0..).collect();
        order.sort_unstable_by_key(|o| (o.0.x, o.0.y));
        let mut parts = vec![];
        for &(a, b, width) in &lines {
            let from = order.partition_point(|o| o.0.x < a.x.min(b.x) - 1);
            let beside = order[from..].iter().take_while(|o| o.0.x <= a.x.max(b.x) + 1);
            let mut on: Vec<_> = beside
                .filter(|o| geometry::line_distance(o.0, a, b) <= 1.0)
                .map(|o| (a.distance(o.0), o.1))
                .collect();
            on.sort_by(|x, y| x.0.total_cmp(&y.0));
            for pair in on.windows(2) {
                paths.join(pair[0].1, pair[1].1);
                parts.push((pair[0].1, pair[1].1, width));
            }
        }

        let far = paths.far(first);
        let whole = far.iter().flatten().max().copied().unwrap_or(0).max(1) as f64;
        // What no wire on this sheet leads to lights as if the light flew there.
        let share = |i: usize| {
            let d = far[i].map_or_else(|| start.distance(paths.places[i]), |d| d as f64);
            ((d / whole).min(1.0) * 65535.0) as u32
        };

        let mut gold = Painter::new(self.origin);
        gold.lit = true;
        let mut glow = vec![];
        for (a, b, width) in parts {
            glow.push(Prim {
                a: local(paths.places[a], self.origin),
                b: local(paths.places[b], self.origin),
                r: (width / 2).max(125_000) as f32,
                bits: bits(LINE, Class::Track, 0),
                mask: share(a) | share(b) << 16,
                e: 0.0,
            });
        }
        let mut touched: BTreeMap<u32, u32> = BTreeMap::new();
        let shade = Shade::Gold as u32;
        for &(i, a, b, visible) in &pins {
            let (near, end) = (share(paths.at[&a]), share(paths.at[&b]));
            let first = touched.entry(i).or_insert(near);
            *first = near.min(*first);
            if !visible {
                continue;
            }
            gold.far = near;
            glow.push(Prim {
                a: local(a, self.origin),
                b: local(b, self.origin),
                r: 125_000.0,
                bits: bits(LINE, Class::Pad, 0),
                mask: near | end << 16,
                e: 0.0,
            });
            gold.add(Level::Dot, WIRE, shade, 0, &[Solid::disc(a, 350_000.0)]);
        }
        for j in dots {
            gold.far = share(paths.at[&j.at]);
            gold.add(Level::Dot, WIRE, shade, 0, &[draw::junction(j)]);
        }
        for (item, place) in texts {
            gold.far = share(place);
            match item {
                Item::Label(i) => draw::label(&mut gold, &page, i as usize),
                Item::SheetPin(i, k) => draw::sheet_pin(&mut gold, &page, i as usize, k as usize),
                _ => {}
            }
        }
        let mut around = Painter::new(self.origin);
        for (i, far) in touched {
            let def = sheet.symbols[i as usize].def.and_then(|d| sheet.library.get(d));
            // A power symbol names the net, so it lights like a label.
            let out = if def.is_some_and(|d| d.power) {
                &mut gold
            } else {
                &mut around
            };
            out.far = far;
            draw::symbol(out, &page, i as usize);
        }
        let mut gold = gold.finish().0;
        let first = gold.inks.len() as u32;
        gold.inks.extend(glow.iter().map(|&prim| Ink {
            prim,
            colour: shade,
            grow: 0.6,
            ..Default::default()
        }));
        gold.steps.push(Step {
            indices: 0..0,
            inks: first..gold.inks.len() as u32,
            min: [i32::MIN; 2],
            max: [i32::MAX; 2],
            size: 0.0,
            far: 0,
        });
        SheetLight {
            nets: nets.to_vec(),
            reach: whole,
            around: around.finish().0,
            glow,
            gold,
        }
    }
}
