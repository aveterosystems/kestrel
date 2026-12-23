//! What the tables hold. A cell is worked out only when it is drawn, sorted by or searched, so a
//! table of any length costs the same to scroll.

use ecad_model::{LayerId, LayerSet, NetId, StackKind, Track};

use crate::{
    design::{Design, by_name, footprint_name, length, ohms},
    layout::Dock,
    settings::Unit,
};

pub struct Column {
    pub title: &'static str,
    /// Share of the width in per cent. The rest is split between those without one.
    pub width: Option<f32>,
    pub right: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Plain,
    Muted,
    /// Wrong, and the text says how.
    Bad,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cell {
    pub text: String,
    /// Sorts by this where there is one, else by the text.
    pub number: Option<f64>,
    pub swatches: Vec<LayerId>,
    pub tone: Tone,
}

fn text(t: impl Into<String>) -> Cell {
    Cell {
        text: t.into(),
        ..Default::default()
    }
}

fn number(n: f64, t: impl Into<String>) -> Cell {
    Cell {
        text: t.into(),
        number: Some(n),
        ..Default::default()
    }
}

/// Not known yet, which is not the same as none.
fn unknown() -> Cell {
    Cell {
        text: "–".into(),
        number: Some(-1.),
        tone: Tone::Muted,
        ..Default::default()
    }
}

/// One table over one design.
#[derive(Clone, Copy)]
pub struct Table<'a> {
    pub design: &'a Design,
    pub dock: Dock,
    /// Parts with one row for each value and footprint.
    pub grouped: bool,
    pub unit: Unit,
}

pub const TABS: [(Dock, &str); 8] = [
    (Dock::Drc, "Board checks"),
    (Dock::Erc, "Schematic checks"),
    (Dock::Nets, "Nets"),
    (Dock::Rules, "Rules"),
    (Dock::Parts, "Parts"),
    (Dock::Tracks, "Tracks"),
    (Dock::Stack, "Layer stack"),
    (Dock::Vias, "Vias"),
];

const fn col(title: &'static str, width: f32) -> Column {
    Column {
        title,
        width: if width > 0. { Some(width) } else { None },
        right: false,
    }
}

const fn num(title: &'static str, width: f32) -> Column {
    Column {
        right: true,
        ..col(title, width)
    }
}

impl Table<'_> {
    pub fn columns(&self) -> &'static [Column] {
        match self.dock {
            Dock::Nets => {
                &const {
                    [
                        col("Net", 0.),
                        col("Class", 10.),
                        num("Pins", 7.),
                        num("Vias", 7.),
                        col("Layers", 10.),
                        num("Length", 9.),
                        num("Width", 12.),
                        num("Carries", 9.),
                        num("To route", 9.),
                        num("Checks", 9.),
                    ]
                }
            }
            Dock::Parts if self.grouped => {
                &const {
                    [
                        num("Qty", 7.),
                        col("Parts", 24.),
                        col("Value", 18.),
                        col("Footprint", 22.),
                        col("Description", 0.),
                    ]
                }
            }
            Dock::Parts => {
                &const {
                    [
                        col("Part", 10.),
                        col("Value", 22.),
                        col("Footprint", 0.),
                        col("Sheet", 14.),
                        num("Pads", 9.),
                    ]
                }
            }
            Dock::Tracks => {
                &const {
                    [
                        col("Net", 0.),
                        col("Layer", 14.),
                        num("Width", 13.),
                        num("Length", 13.),
                        num("Resistance", 16.),
                        num("Max current", 16.),
                    ]
                }
            }
            Dock::Stack => {
                &const {
                    [
                        col("Layer", 20.),
                        col("Material", 0.),
                        num("Thickness, µm", 15.),
                        num("εr", 12.),
                        num("50 Ω width", 14.),
                        num("45 Ω width", 14.),
                    ]
                }
            }
            Dock::Vias => {
                &const {
                    [
                        col("Net", 0.),
                        num("Diameter", 18.),
                        num("Hole", 18.),
                        num("Position", 24.),
                    ]
                }
            }
            Dock::Drc | Dock::Erc | Dock::Rules => &[],
        }
    }

    pub fn len(&self) -> usize {
        let d = self.design;
        match self.dock {
            Dock::Nets => d.facts.net_list.len(),
            Dock::Parts if self.grouped => d.facts.bom.len(),
            Dock::Parts => d.facts.part_list.len(),
            Dock::Tracks => d.board.tracks.len(),
            Dock::Stack => d.board.stackup.len(),
            Dock::Vias => d.board.vias.len(),
            Dock::Drc | Dock::Erc | Dock::Rules => 0,
        }
    }

    pub fn cell(&self, row: usize, column: usize) -> Cell {
        self.find(row, column).unwrap_or_default()
    }

    fn find(&self, row: usize, column: usize) -> Option<Cell> {
        let (d, u) = (self.design, self.unit);
        Some(match self.dock {
            Dock::Nets => {
                let id = *d.facts.net_list.get(row)?;
                let n = d.net(id);
                match column {
                    0 => text(d.net_name(id)),
                    1 => text(d.class_name(id)),
                    2 => number(n.pins.len() as f64, n.pins.len().to_string()),
                    3 => number(n.vias as f64, n.vias.to_string()),
                    4 => {
                        let on = d.facts.copper.iter().zip(&n.by).filter(|(_, b)| b.1 > 0);
                        let swatches: Vec<_> = on.map(|(l, _)| *l).collect();
                        Cell {
                            number: Some(swatches.len() as f64),
                            swatches,
                            ..Default::default()
                        }
                    }
                    5 => number(n.length, u.show(n.length, 2)),
                    6 if n.tracks == 0 => number(0., ""),
                    6 => number(n.width.0 as f64, widths(n.width, u)),
                    7 => n.amps.map_or(number(0., ""), |a| number(a, format!("{a:.2} A"))),
                    _ => unknown(),
                }
            }
            Dock::Parts if self.grouped => {
                let g = d.facts.bom.get(row)?;
                match column {
                    0 => number(g.parts.len() as f64, g.parts.len().to_string()),
                    1 => text(&g.refs),
                    2 => text(&g.value),
                    3 => text(&g.footprint),
                    _ => text(&g.about),
                }
            }
            Dock::Parts => {
                let f = d.board.footprints.get(*d.facts.part_list.get(row)?)?;
                match column {
                    0 => text(f.reference()),
                    1 => text(f.value()),
                    2 => text(footprint_name(&f.library)),
                    3 => text(d.facts.sheet_of.get(f.reference()).map_or("", |s| d.sheet_name(*s))),
                    _ => {
                        let mut names: Vec<&str> =
                            f.pads.iter().map(|p| &*p.number).filter(|n| !n.is_empty()).collect();
                        names.sort_unstable();
                        names.dedup();
                        number(names.len() as f64, names.len().to_string())
                    }
                }
            }
            Dock::Tracks => {
                let t: &Track = d.board.tracks.get(row)?;
                let long = length(t);
                match column {
                    0 => text(d.net_name(t.net)),
                    1 => Cell {
                        text: d.layer_name(t.layer).to_owned(),
                        number: d.copper_at(t.layer).map(|i| i as f64),
                        swatches: vec![t.layer],
                        ..Default::default()
                    },
                    2 => number(t.width as f64, u.show(t.width as f64, 3)),
                    3 => number(long, u.show(long, 2)),
                    4 => {
                        let r = ohms(long, t.width, d.foil(t.layer));
                        number(r, format!("{:.1} mΩ", r * 1000.))
                    }
                    _ => number(d.amps(t), format!("{:.2} A", d.amps(t))),
                }
            }
            Dock::Stack => {
                let s = d.board.stackup.get(row)?;
                let layer = if let StackKind::Copper(l) = s.kind {
                    Some(l)
                } else {
                    None
                };
                match column {
                    0 => Cell {
                        text: stack_name(s).to_owned(),
                        swatches: layer.into_iter().collect(),
                        ..Default::default()
                    },
                    1 => text(s.material.as_deref().unwrap_or(match s.kind {
                        StackKind::Copper(_) => "Copper",
                        StackKind::Finish => "Mask",
                        _ => "",
                    })),
                    2 => number(s.thickness as f64, format!("{:.0}", s.thickness as f64 / 1e3)),
                    3 => s.permittivity.map_or(number(0., ""), |e| number(e, e.to_string())),
                    _ => match layer {
                        Some(l) if !d.outer(l) => Cell {
                            text: "Inner".into(),
                            number: Some(0.),
                            tone: Tone::Muted,
                            ..Default::default()
                        },
                        Some(l) => d
                            .width_for(if column == 4 { 50. } else { 45. }, l)
                            .map_or_else(unknown, |w| number(w as f64, u.full(w as f64, 3))),
                        None => number(0., ""),
                    },
                }
            }
            Dock::Vias => {
                let v = d.board.vias.get(row)?;
                match column {
                    0 => text(d.net_name(v.net)),
                    1 => number(v.size as f64, u.show(v.size as f64, 3)),
                    2 if v.drill <= 0 => Cell {
                        text: "Not set".into(),
                        number: Some(0.),
                        tone: Tone::Bad,
                        ..Default::default()
                    },
                    2 => number(v.drill as f64, u.show(v.drill as f64, 3)),
                    _ => {
                        let (x, y) = (v.at.x as f64, v.at.y as f64);
                        number(x, format!("{}, {}", u.show(x, 2), u.show(y, 2)))
                    }
                }
            }
            Dock::Drc | Dock::Erc | Dock::Rules => return None,
        })
    }

    /// The rows to show, in order: those with the asked-for text in any column, sorted.
    pub fn order(&self, sort: Option<(usize, bool)>, ask: &str) -> Vec<u32> {
        let ask = ask.trim().to_lowercase();
        let columns = self.columns().len();
        let has = |row: &u32| {
            ask.is_empty() || (0..columns).any(|c| self.cell(*row as usize, c).text.to_lowercase().contains(&ask))
        };
        let rows: Vec<u32> = (0..self.len() as u32).filter(has).collect();
        let Some((column, down)) = sort else { return rows };
        let mut keyed: Vec<(Cell, u32)> = rows.into_iter().map(|r| (self.cell(r as usize, column), r)).collect();
        keyed.sort_by(|(a, i), (b, j)| {
            let order = match (a.number, b.number) {
                (Some(x), Some(y)) => x.total_cmp(&y),
                _ => by_name(&a.text, &b.text),
            };
            // Equal rows keep their own order either way up.
            (if down { order.reverse() } else { order }).then(i.cmp(j))
        });
        keyed.into_iter().map(|(_, r)| r).collect()
    }

    pub fn csv(&self, rows: &[u32]) -> String {
        let cell = |v: &str| {
            if v.contains(['"', ',', '\n', '\r']) {
                format!("\"{}\"", v.replace('"', "\"\""))
            } else {
                v.to_owned()
            }
        };
        let columns = self.columns();
        let mut out = columns.iter().map(|c| cell(c.title)).collect::<Vec<_>>().join(",") + "\r\n";
        for &r in rows {
            let line = (0..columns.len()).map(|c| {
                let v = self.cell(r as usize, c);
                // The coloured squares have no text of their own, so their names go in.
                if v.text.is_empty() && !v.swatches.is_empty() {
                    cell(
                        &v.swatches
                            .iter()
                            .map(|l| self.design.layer_name(*l))
                            .collect::<Vec<_>>()
                            .join(" "),
                    )
                } else {
                    cell(&v.text)
                }
            });
            out += &(line.collect::<Vec<_>>().join(",") + "\r\n");
        }
        out
    }
}

pub fn widths((lo, hi): (i64, i64), u: Unit) -> String {
    if lo == hi {
        u.show(lo as f64, 3)
    } else {
        format!("{} to {}", u.show(lo as f64, 2), u.show(hi as f64, 2))
    }
}

pub fn stack_name(s: &ecad_model::StackLayer) -> &str {
    match s.kind {
        StackKind::Core => "Core",
        StackKind::Prepreg => "Prepreg",
        _ => &s.name,
    }
}

/// The net behind a row, for selecting it.
pub fn net_at(d: &Design, dock: Dock, row: usize) -> Option<NetId> {
    match dock {
        Dock::Nets => d.facts.net_list.get(row).copied(),
        Dock::Tracks => d.board.tracks.get(row).map(|t| t.net),
        Dock::Vias => d.board.vias.get(row).map(|v| v.net),
        _ => None,
    }
}

/// Copper areas a net fills, by layer.
pub fn areas(d: &Design, net: NetId) -> LayerSet {
    let mine = d.board.zones.iter().filter(|z| z.net == net && z.keepout.is_none());
    mine.flat_map(|z| z.layers.iter()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::example;

    fn table(design: &Design, dock: Dock) -> Table<'_> {
        Table {
            design,
            dock,
            grouped: false,
            unit: Unit::Mm,
        }
    }

    #[test]
    fn sorting_is_by_value_and_turns_round() {
        let d = example::design();
        let t = table(&d, Dock::Tracks);
        let up = t.order(Some((3, false)), "");
        let long = |r: &u32| length(&d.board.tracks[*r as usize]);
        assert_eq!(up.len(), d.board.tracks.len());
        assert!(up.windows(2).all(|w| long(&w[0]) <= long(&w[1])));
        let down = t.order(Some((3, true)), "");
        assert!(down.windows(2).all(|w| long(&w[0]) >= long(&w[1])));
        let parts = table(&d, Dock::Parts);
        let names: Vec<_> = parts
            .order(Some((0, false)), "c1")
            .iter()
            .map(|r| parts.cell(*r as usize, 0).text)
            .collect();
        assert_eq!(names[..3], ["C1", "C10", "C11"]);
    }

    #[test]
    fn a_filter_looks_in_every_column() {
        let d = example::design();
        let t = table(&d, Dock::Parts);
        assert!(!t.order(None, "  QFN-48 ").is_empty());
        assert_eq!(t.order(None, "usb-c").len(), 1);
        assert!(t.order(None, "nothing like it").is_empty());
        assert_eq!(t.order(None, "").len(), t.len());
    }

    #[test]
    fn every_cell_of_every_table_can_be_asked_for() {
        let d = example::design();
        for (dock, _) in TABS {
            for grouped in [false, true] {
                for unit in [Unit::Mm, Unit::Mil] {
                    let t = Table {
                        design: &d,
                        dock,
                        grouped,
                        unit,
                    };
                    for r in 0..t.len() + 1 {
                        for c in 0..t.columns().len() + 1 {
                            t.cell(r, c);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_saved_table_quotes_what_needs_it() {
        let d = example::design();
        let t = Table {
            grouped: true,
            ..table(&d, Dock::Parts)
        };
        let csv = t.csv(&t.order(None, "resistor"));
        assert!(csv.starts_with("Qty,Parts,Value,Footprint,Description\r\n"));
        assert!(csv.contains("\"Resistor, 1%\"\r\n"), "{csv}");
    }

    #[test]
    #[ignore = "a timing, run with --release --nocapture"]
    fn twenty_thousand_rows() {
        let d = example::big(20_000);
        for dock in [Dock::Nets, Dock::Tracks] {
            let t = table(&d, dock);
            for (what, sort, ask) in [("sort", Some((0, false)), ""), ("filter", None, "lane12")] {
                let start = std::time::Instant::now();
                let n = t.order(sort, ask).len();
                println!("{dock:?} {what}: {n} of {} rows in {:.1?}", t.len(), start.elapsed());
            }
        }
    }
}
