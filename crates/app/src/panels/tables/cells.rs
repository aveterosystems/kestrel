//! What every cell of every table says.

use ecad_model::{LayerId, LayerSet, NetId, StackKind, Track};

use crate::{
    design::{
        Design,
        electrical::ohms,
        names::{footprint_name, length},
    },
    layout::TableTab,
    panels::tables::columns::Table,
    settings::Unit,
};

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

impl Table<'_> {
    pub fn cell(&self, row: usize, column: usize) -> Cell {
        self.find(row, column).unwrap_or_default()
    }

    fn find(&self, row: usize, column: usize) -> Option<Cell> {
        let (d, u) = (self.design, self.unit);
        Some(match self.dock {
            TableTab::Nets => {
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
            TableTab::Parts if self.grouped => {
                let line = d.facts.bom.get(row)?;
                match column {
                    0 => number(line.parts.len() as f64, line.parts.len().to_string()),
                    1 => text(&line.refs),
                    2 => text(&line.value),
                    3 => text(&line.footprint),
                    _ => text(&line.about),
                }
            }
            TableTab::Parts => {
                let footprint = d.board.footprints.get(*d.facts.part_list.get(row)?)?;
                match column {
                    0 => text(footprint.reference()),
                    1 => text(footprint.value()),
                    2 => text(footprint_name(&footprint.library)),
                    3 => text(d.sheet_of(footprint.reference()).map_or("", |s| d.sheet_name(s))),
                    _ => {
                        let mut names: Vec<&str> = footprint
                            .pads
                            .iter()
                            .map(|p| &*p.number)
                            .filter(|n| !n.is_empty())
                            .collect();
                        names.sort_unstable();
                        names.dedup();
                        number(names.len() as f64, names.len().to_string())
                    }
                }
            }
            TableTab::Tracks => {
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
            TableTab::Stack => {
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
            TableTab::Vias => {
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
            TableTab::Drc | TableTab::Erc | TableTab::Rules => return None,
        })
    }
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

pub fn widths((lo, hi): (i64, i64), unit: Unit) -> String {
    if lo == hi {
        unit.show(lo as f64, 3)
    } else {
        format!("{} to {}", unit.show(lo as f64, 2), unit.show(hi as f64, 2))
    }
}

pub fn stack_name(s: &ecad_model::StackLayer) -> &str {
    match s.kind {
        StackKind::Core => "Core",
        StackKind::Prepreg => "Prepreg",
        _ => &s.name,
    }
}

/// Copper areas a net fills, by layer.
pub fn areas(design: &Design, net: NetId) -> LayerSet {
    let mine = design
        .board
        .zones
        .iter()
        .filter(|z| z.net == net && z.keepout.is_none() && !z.teardrop);
    mine.flat_map(|z| z.layers.iter()).collect()
}
