//! What every cell of every table says.

use ecad_model::{LayerId, LayerSet, NetId, Severity, StackKind};
use ecad_text::plain;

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

/// How a cell is coloured.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Tone {
    #[default]
    Plain,
    Muted,
    /// Wrong, and the text says how.
    Bad,
}

/// What one cell of a table shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Cell {
    pub text: String,
    /// The same with KiCad's marks, if it has any.
    pub marked: Option<String>,
    /// Sorts by this where there is one, else by the text.
    pub number: Option<f64>,
    pub swatches: Vec<LayerId>,
    /// A mark for how bad it is goes before the text.
    pub mark: Option<Severity>,
    pub tone: Tone,
}

impl Cell {
    /// What is drawn, for `widgets::marked`.
    pub(super) fn shown(&self) -> &str {
        self.marked.as_ref().unwrap_or(&self.text)
    }
}

impl Table<'_> {
    pub(crate) fn cell(&self, row: usize, column: usize) -> Cell {
        self.find(row, column).unwrap_or_default()
    }

    fn find(&self, row: usize, column: usize) -> Option<Cell> {
        match self.tab {
            TableTab::Nets => self.net_cell(row, column),
            TableTab::Parts if self.grouped => self.bom_cell(row, column),
            TableTab::Parts => self.part_cell(row, column),
            TableTab::Tracks => self.track_cell(row, column),
            TableTab::Stack => self.stack_cell(row, column),
            TableTab::Vias => self.via_cell(row, column),
            TableTab::Drc | TableTab::Erc => self.finding_cell(row, column),
            TableTab::Rules => None,
        }
    }

    fn net_cell(&self, row: usize, column: usize) -> Option<Cell> {
        let (design, unit) = (self.design, self.unit);
        let id = *design.facts.net_list.get(row)?;
        let net = design.net(id);
        Some(match column {
            0 => net_name(design, id),
            1 => text(design.class_name(id)),
            2 => number(net.pins.len() as f64, net.pins.len().to_string()),
            3 => number(net.vias as f64, net.vias.to_string()),
            4 => {
                let on = design.facts.copper.iter().zip(&net.by_layer).filter(|(_, b)| b.1 > 0);
                let swatches: Vec<_> = on.map(|(l, _)| *l).collect();
                Cell {
                    number: Some(swatches.len() as f64),
                    swatches,
                    ..Default::default()
                }
            }
            5 => self.connections.map_or_else(unknown, |c| {
                let long = c.length_of(id).total() as f64;
                number(long, unit.show(long, 2))
            }),
            6 if net.tracks == 0 => number(0., ""),
            6 => number(net.width.0 as f64, widths(net.width, unit)),
            7 => net.amps.map_or(number(0., ""), |a| number(a, format!("{a:.2} A"))),
            8 => self.connections.map_or_else(unknown, |c| {
                let missing = c.missing_on(id);
                Cell {
                    tone: if missing > 0 { Tone::Bad } else { Tone::Muted },
                    ..number(missing as f64, missing.to_string())
                }
            }),
            _ => self.found.map_or_else(unknown, |found| {
                let wrong = found.findings.on_net(id);
                Cell {
                    tone: if wrong > 0 { Tone::Bad } else { Tone::Muted },
                    ..number(wrong as f64, wrong.to_string())
                }
            }),
        })
    }

    fn bom_cell(&self, row: usize, column: usize) -> Option<Cell> {
        let design = self.design;
        let line = design.facts.bom.get(row)?;
        Some(match column {
            0 => number(line.parts.len() as f64, line.parts.len().to_string()),
            1 => text(&line.refs),
            2 => text(&line.value),
            3 => text(&line.footprint),
            _ => text(&line.about),
        })
    }

    fn part_cell(&self, row: usize, column: usize) -> Option<Cell> {
        let design = self.design;
        let footprint = design.board.footprints.get(*design.facts.part_list.get(row)?)?;
        Some(match column {
            0 => text(footprint.reference()),
            1 => text(footprint.value()),
            2 => text(footprint_name(&footprint.library)),
            3 => text(
                design
                    .sheet_of(footprint.reference())
                    .map_or("", |s| design.sheet_name(s)),
            ),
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
        })
    }

    fn track_cell(&self, row: usize, column: usize) -> Option<Cell> {
        let (design, unit) = (self.design, self.unit);
        let track = design.board.tracks.get(row)?;
        let long = length(track);
        Some(match column {
            0 => net_name(design, track.net),
            1 => Cell {
                text: design.layer_name(track.layer).to_owned(),
                number: design.copper_at(track.layer).map(|i| i as f64),
                swatches: vec![track.layer],
                ..Default::default()
            },
            2 => number(track.width as f64, unit.show(track.width as f64, 3)),
            3 => number(long, unit.show(long, 2)),
            4 => {
                let r = ohms(long, track.width, design.foil(track.layer));
                number(r, format!("{:.1} mΩ", r * 1000.))
            }
            _ => number(design.amps(track), format!("{:.2} A", design.amps(track))),
        })
    }

    fn stack_cell(&self, row: usize, column: usize) -> Option<Cell> {
        let (design, unit) = (self.design, self.unit);
        let ply = design.board.stackup.get(row)?;
        let layer = if let StackKind::Copper(l) = ply.kind {
            Some(l)
        } else {
            None
        };
        Some(match column {
            0 => Cell {
                text: stack_name(ply).to_owned(),
                swatches: layer.into_iter().collect(),
                ..Default::default()
            },
            1 => text(ply.material.as_deref().unwrap_or(match ply.kind {
                StackKind::Copper(_) => "Copper",
                StackKind::Finish => "Mask",
                _ => "",
            })),
            2 => number(ply.thickness as f64, format!("{:.0}", ply.thickness as f64 / 1e3)),
            3 => ply.permittivity.map_or(number(0., ""), |e| number(e, e.to_string())),
            _ => match layer {
                Some(l) if !design.outer(l) => Cell {
                    text: "Inner".into(),
                    number: Some(0.),
                    tone: Tone::Muted,
                    ..Default::default()
                },
                Some(l) => design
                    .width_for(if column == 4 { 50. } else { 45. }, l)
                    .map_or_else(unknown, |w| number(w as f64, unit.full(w as f64, 3))),
                None => number(0., ""),
            },
        })
    }

    fn via_cell(&self, row: usize, column: usize) -> Option<Cell> {
        let (design, unit) = (self.design, self.unit);
        let via = design.board.vias.get(row)?;
        Some(match column {
            0 => net_name(design, via.net),
            1 => number(via.size as f64, unit.show(via.size as f64, 3)),
            2 if via.drill <= 0 => Cell {
                text: "Not set".into(),
                number: Some(0.),
                tone: Tone::Bad,
                ..Default::default()
            },
            2 => number(via.drill as f64, unit.show(via.drill as f64, 3)),
            _ => {
                let (x, y) = (via.at.x as f64, via.at.y as f64);
                number(x, format!("{}, {}", unit.show(x, 2), unit.show(y, 2)))
            }
        })
    }
}

fn text(t: impl Into<String>) -> Cell {
    Cell {
        text: t.into(),
        ..Default::default()
    }
}

fn net_name(design: &Design, net: NetId) -> Cell {
    with_marks(design.net_marked(net))
}

/// Text that may hold KiCad's marks.
pub(super) fn with_marks(marked: String) -> Cell {
    let name = plain(&marked);
    Cell {
        marked: (marked != name).then_some(marked),
        ..text(name)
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

pub(crate) fn widths((lo, hi): (i64, i64), unit: Unit) -> String {
    if lo == hi {
        unit.show(lo as f64, 3)
    } else {
        format!("{} to {}", unit.show(lo as f64, 2), unit.show(hi as f64, 2))
    }
}

pub(crate) fn stack_name(s: &ecad_model::StackLayer) -> &str {
    match s.kind {
        StackKind::Core => "Core",
        StackKind::Prepreg => "Prepreg",
        _ => &s.name,
    }
}

/// Copper areas a net fills, by layer.
pub(crate) fn areas(design: &Design, net: NetId) -> LayerSet {
    let mine = design
        .board
        .zones
        .iter()
        .filter(|z| z.net == net && z.keepout.is_none() && !z.teardrop);
    mine.flat_map(|z| z.layers.iter()).collect()
}
