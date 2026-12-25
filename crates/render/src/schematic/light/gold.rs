//! Everything that turns gold, with when the light gets there.

use std::collections::BTreeMap;

use ecad_model::*;
use ecad_nets::{Item, Page};

use super::found::{Found, Travel};
use crate::{
    flat::prims::{Class, Ink, LINE, Prim, bits},
    geometry::Solid,
    mesh::local,
    schematic::{
        draw,
        letters::Lettering,
        painter::{Level, Painter, Shade, WIRE},
        steps::{Drawing, Step},
    },
};

/// Half the least a lit wire is wide, and the radius of the dot at the end of a lit pin.
const THIN: Nm = 125_000;
const DOT: f64 = 350_000.0;

impl Found<'_> {
    /// Wires and pins as lines that know when the light gets to each of their ends.
    pub fn glow(&self, travel: &Travel, origin: Point) -> Vec<Prim> {
        let line = |a: Point, b: Point, r: Nm, class: Class| Prim {
            a: local(a, origin),
            b: local(b, origin),
            r: r as f32,
            bits: bits(LINE, class, 0),
            mask: travel.arrival(a) | travel.arrival(b) << 16,
            e: 0.0,
        };
        let wires = travel
            .pieces
            .iter()
            .map(|&(a, b, width)| line(a, b, (width / 2).max(THIN), Class::Track));
        let pins = self.pins.iter().filter(|p| p.visible);
        wires.chain(pins.map(|p| line(p.at, p.end, THIN, Class::Pad))).collect()
    }

    /// What turns gold, and the symbols around it in their own colours.
    pub fn gold(
        &self,
        page: &Page,
        travel: &Travel,
        glow: &[Prim],
        (origin, lettering): (Point, Lettering),
    ) -> (Drawing, Drawing) {
        let new = || Painter::new(origin, lettering);
        let (mut gold, mut around) = (new(), new());
        gold.lit = true;
        self.dots(&mut gold, travel);
        self.names(&mut gold, page, travel);
        self.symbols(&mut gold, &mut around, page, travel);
        let mut gold = gold.finish().0;
        let first = gold.inks.len() as u32;
        gold.inks.extend(glow.iter().map(|&prim| Ink {
            prim,
            colour: Shade::Gold as u32,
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
        (gold, around.finish().0)
    }

    fn dots(&self, gold: &mut Painter, travel: &Travel) {
        let pins = self.pins.iter().filter(|p| p.visible);
        let ends = pins.map(|p| (p.at, Solid::disc(p.at, DOT)));
        for (at, dot) in ends.chain(self.dots.iter().map(|j| (j.at, draw::dot(j)))) {
            gold.far = travel.arrival(at);
            gold.add(Level::Dot, WIRE, Shade::Gold as u32, 0, &[dot]);
        }
    }

    fn names(&self, gold: &mut Painter, page: &Page, travel: &Travel) {
        for &(item, at) in &self.names {
            gold.far = travel.arrival(at);
            match item {
                Item::Label(i) => draw::label(gold, page, i as usize),
                Item::SheetPin(i, k) => draw::sheet_pin(gold, page, i as usize, k as usize),
                _ => {}
            }
        }
    }

    /// A symbol shows once the light gets to the first of its pins.
    fn symbols(&self, gold: &mut Painter, around: &mut Painter, page: &Page, travel: &Travel) {
        let mut touched: BTreeMap<u32, u32> = BTreeMap::new();
        for p in &self.pins {
            let near = travel.arrival(p.at);
            let first = touched.entry(p.symbol).or_insert(near);
            *first = near.min(*first);
        }
        let sheet = page.sheet();
        for (i, far) in touched {
            let def = sheet.symbols[i as usize].def.and_then(|d| sheet.library.get(d));
            // A power symbol names the net, so it lights like a label.
            let out = if def.is_some_and(|d| d.power) {
                &mut *gold
            } else {
                &mut *around
            };
            out.far = far;
            draw::symbol(out, page, i as usize);
        }
    }
}
