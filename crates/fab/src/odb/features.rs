//! The features file of a layer: lines, arcs, pads and surfaces, from the same marks the Gerber files are drawn with,
//! the holes of a pass of the drill, and the board's profile.

use std::collections::HashMap;
use std::fmt::Write;

use ecad_model::{Arc3, Nm, Point, to_mm};

use crate::drill::Pass;
use crate::image::{Ink, Mark, Standard};

/// The features of one layer being written. Each knows its place, which the nets refer to.
#[derive(Default)]
pub(super) struct Features {
    symbols: Vec<String>,
    symbol_ids: HashMap<String, usize>,
    records: String,
    count: usize,
    origin: Point,
}

impl Features {
    pub(super) fn new(origin: Point) -> Self {
        Self {
            origin,
            ..Self::default()
        }
    }

    /// Adds a mark, and gives the place of its first feature.
    pub(super) fn mark(&mut self, mark: &Mark) -> usize {
        let first = self.count;
        let polarity = if mark.clear { 'N' } else { 'P' };
        match &mark.ink {
            Ink::Line { start, end, width } => {
                let symbol = self.symbol(round(*width));
                let [s, e] = [*start, *end].map(|p| self.at(p));
                self.record(format!("L {s} {e} {symbol} {polarity} 0"));
            }
            Ink::Arc { arc, width } => self.arc(arc, *width, polarity),
            Ink::Flash { aperture, at } => match aperture.standard() {
                Some(standard) => {
                    let symbol = self.symbol(name_of(&standard));
                    let at = self.at(*at);
                    self.record(format!("P {at} {symbol} {polarity} 0 8 0"));
                }
                None => {
                    let moved = aperture.outline().into_iter().map(|area| {
                        area.into_iter()
                            .map(|ring| ring.into_iter().map(|p| p + *at).collect())
                            .collect()
                    });
                    for area in moved.collect::<Vec<Vec<Vec<Point>>>>() {
                        self.surface(&area, polarity);
                    }
                }
            },
            Ink::Region(rings) => self.surface(rings, polarity),
        }
        first
    }

    /// Adds the holes of a pass, and gives the place of the first.
    pub(super) fn holes(&mut self, pass: &Pass) {
        for tool in &pass.tools {
            let symbol = self.symbol(round(tool.width));
            for hole in &tool.holes {
                let [s, e] = [hole.start, hole.end].map(|p| self.at(p));
                if hole.is_slot() {
                    self.record(format!("L {s} {e} {symbol} P 0"));
                } else {
                    self.record(format!("P {s} {symbol} P 0 8 0"));
                }
            }
        }
    }

    /// Adds closed rings as one surface: the first an island, the rest holes in it.
    pub(super) fn surface(&mut self, rings: &[Vec<Point>], polarity: char) {
        let rings: Vec<&Vec<Point>> = rings.iter().filter(|r| r.len() > 2).collect();
        if rings.is_empty() {
            return;
        }
        let mut text = format!("S {polarity} 0\n");
        for (i, ring) in rings.into_iter().enumerate() {
            let kind = if i == 0 { 'I' } else { 'H' };
            let _ = writeln!(text, "OB {} {kind}", self.at(ring[0]));
            for &point in ring[1..].iter().chain([&ring[0]]) {
                let _ = writeln!(text, "OS {}", self.at(point));
            }
            text.push_str("OE\n");
        }
        text.push_str("SE");
        self.record(text);
    }

    /// The whole file.
    pub(super) fn text(&self) -> String {
        let mut out = format!(
            "UNITS=MM\n#\n#Num Features\n#\nF {}\n\n#\n#Feature symbol names\n#\n",
            self.count
        );
        for (i, symbol) in self.symbols.iter().enumerate() {
            let _ = writeln!(out, "${i} {symbol}");
        }
        out.push_str("\n#\n#Layer features\n#\n");
        out.push_str(&self.records);
        out
    }

    fn arc(&mut self, arc: &Arc3, width: Nm, polarity: char) {
        let symbol = self.symbol(round(width));
        let [s, e] = [arc.start, arc.end].map(|p| self.at(p));
        let Some(sweep) = arc.sweep() else {
            return self.record(format!("L {s} {e} {symbol} {polarity} 0"));
        };
        let centre = self.at(Point::new(sweep.cx.round() as Nm, sweep.cy.round() as Nm));
        // Clockwise on screen, where y goes down, is clockwise on the board as well.
        let clockwise = if sweep.by > 0.0 { 'Y' } else { 'N' };
        self.record(format!("A {s} {e} {centre} {symbol} {polarity} 0 {clockwise}"));
    }

    fn record(&mut self, text: String) {
        self.records.push_str(&text);
        self.records.push('\n');
        self.count += 1;
    }

    fn symbol(&mut self, name: String) -> usize {
        let next = self.symbols.len();
        let id = *self.symbol_ids.entry(name.clone()).or_insert(next);
        if id == next {
            self.symbols.push(name);
        }
        id
    }

    /// A place in millimetres, with y going up.
    fn at(&self, point: Point) -> String {
        format!("{} {}", mm(point.x - self.origin.x), mm(self.origin.y - point.y))
    }
}

/// A length in millimetres.
pub(super) fn mm(length: Nm) -> String {
    let text = format!("{:.6}", to_mm(length));
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" || text.is_empty() {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}

/// Symbols are measured in thousandths of a millimetre.
fn microns(length: Nm) -> String {
    let text = format!("{:.3}", length as f64 / 1000.0);
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn round(width: Nm) -> String {
    format!("r{}", microns(width))
}

fn name_of(standard: &Standard) -> String {
    match *standard {
        Standard::Circle(width) => round(width),
        Standard::Rect(w, h) => format!("rect{}x{}", microns(w), microns(h)),
        Standard::Oval(w, h) => format!("oval{}x{}", microns(w), microns(h)),
        Standard::Rounded(w, h, radius) => format!("rect{}x{}xr{}", microns(w), microns(h), microns(radius)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbols_are_named_in_thousandths_of_a_millimetre() {
        assert_eq!(name_of(&Standard::Circle(304_800)), "r304.8");
        assert_eq!(
            name_of(&Standard::Rounded(2_400_000, 1_600_000, 250_000)),
            "rect2400x1600xr250"
        );
        assert_eq!(name_of(&Standard::Oval(1_600_000, 2_800_000)), "oval1600x2800");
    }

    #[test]
    fn each_feature_is_counted_and_each_symbol_named_once() {
        let mut features = Features::new(Point::ZERO);
        let line = |width| Mark {
            ink: Ink::Line {
                start: Point::ZERO,
                end: Point::new(1_000_000, 0),
                width,
            },
            clear: false,
            function: None,
            owner: Default::default(),
        };
        assert_eq!(features.mark(&line(100_000)), 0);
        assert_eq!(features.mark(&line(100_000)), 1);
        features.surface(&[vec![Point::ZERO, Point::new(1, 0), Point::new(1, 1)]], 'P');
        let text = features.text();
        assert!(
            text.contains("F 3\n") && text.contains("$0 r100\n") && !text.contains("$1"),
            "{text}"
        );
        assert!(text.contains("L 0 0 1 0 0 P 0\n"), "{text}");
    }
}
