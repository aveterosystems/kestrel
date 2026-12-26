//! The board's sheets as a field solver needs them: where each starts, and what it is made of.

use std::f64::consts::PI;

use ecad_model::{Board, LayerId, Nm, StackKind, StackLayer, to_mm};

use crate::Problem;

/// Solder mask without a figure of its own is taken as this, as KiCad does.
const MASK_PERMITTIVITY: f64 = 3.3;
/// Copper thinner than this, in nanometres, cannot be real, and the solver would lose its footing.
const LEAST_COPPER: Nm = 100;
/// Narrowing on each side as a share of the copper's thickness. Polar's paper on etch taper
/// (Staniforth and Gaudion, IPC Expo 2002) takes 5 to 10 µm on copper of 35 µm.
const USUAL_TAPER: f64 = 0.2;

/// What fills a place: its dielectric constant and how much of the field it turns into heat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Medium {
    pub permittivity: f64,
    pub loss_tangent: f64,
}

impl Medium {
    pub const AIR: Self = Self {
        permittivity: 1.0,
        loss_tangent: 0.0,
    };
}

/// One sheet of insulation. Heights are in metres and grow upwards.
#[derive(Clone, Copy, Debug)]
pub(super) struct Slab {
    pub bottom: f64,
    pub top: f64,
    pub medium: Medium,
}

/// A copper layer and the way it was etched.
#[derive(Clone, Debug)]
pub(super) struct Copper {
    pub id: LayerId,
    /// The face that is bonded to the sheet it was etched on, where tracks are widest.
    pub base: f64,
    /// The other face.
    pub tip: f64,
    /// RMS, in metres.
    pub roughness: f64,
}

impl Copper {
    pub fn thickness(&self) -> f64 {
        (self.tip - self.base).abs()
    }

    pub fn bottom(&self) -> f64 {
        self.base.min(self.tip)
    }

    pub fn top(&self) -> f64 {
        self.base.max(self.tip)
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Mask {
    pub thickness: f64,
    pub medium: Medium,
}

/// The board's cross-section with everything a field solver asks for. Make it once for each board.
#[derive(Clone, Debug)]
pub struct Stackup {
    /// How much narrower a track is at its top than at its base, on each side, as a share of its
    /// thickness. Widths are those of the base.
    pub taper: f64,
    /// Bottom first.
    pub(super) slabs: Vec<Slab>,
    /// Top first, as on the board.
    pub(super) copper: Vec<Copper>,
    /// Over the top and the bottom copper.
    pub(super) masks: [Option<Mask>; 2],
    /// What had to be assumed, in words for the user.
    pub(super) notes: Vec<String>,
}

impl Stackup {
    /// Fails with everything that is missing or cannot be real.
    pub fn new(board: &Board) -> Result<Self, Vec<Problem>> {
        let problems = missing(board);
        if !problems.is_empty() {
            return Err(problems);
        }
        let (slabs, copper) = sheets(&board.stackup);
        let mut notes = Vec::new();
        let masks = [true, false].map(|top| mask(&board.stackup, top, &mut notes));
        notes.extend(assumed(&board.stackup));
        Ok(Self {
            taper: USUAL_TAPER,
            slabs,
            copper,
            masks,
            notes,
        })
    }

    /// The copper layers next to this one, above and below.
    pub fn beside(&self, layer: LayerId) -> [Option<LayerId>; 2] {
        let Some(i) = self.place(layer) else { return [None; 2] };
        let id = |i: usize| self.copper.get(i).map(|c| c.id);
        [i.checked_sub(1).and_then(id), id(i + 1)]
    }

    /// The clear height between two copper layers in metres, and the dielectric constant that a field
    /// straight across it sees. `None` if they are not one above the other.
    pub(crate) fn between(&self, upper: LayerId, lower: LayerId) -> Option<(f64, f64)> {
        let top = self.copper[self.place(upper)?].bottom();
        let bottom = self.copper[self.place(lower)?].top();
        let shares = self.slabs.iter().map(|slab| {
            let within = slab.top.min(top) - slab.bottom.max(bottom);
            within.max(0.0) / slab.medium.permittivity
        });
        let height = top - bottom;
        (height > 0.0).then(|| (height, height / shares.sum::<f64>()))
    }

    /// Where a layer is in `copper`.
    pub(super) fn place(&self, layer: LayerId) -> Option<usize> {
        self.copper.iter().position(|c| c.id == layer)
    }
}

/// Resistance of a square of thick copper to a current that keeps to its skin, in ohms.
pub(super) fn skin_resistance(hertz: f64) -> f64 {
    (PI * hertz * super::MAGNETIC * super::RESISTIVITY).sqrt()
}

fn missing(board: &Board) -> Vec<Problem> {
    if board.stackup.is_empty() {
        return vec![Problem::new(
            "This board has no physical stackup, so impedance is not known. Set it in the board setup, then run again.",
        )];
    }
    let mut problems = Vec::new();
    let mut ask = |sheet: &StackLayer, what: &str| {
        problems.push(Problem::new(format!(
            "{} in the stackup has no {what}. Set it in the board setup.",
            sheet.name
        )));
    };
    for sheet in board.stackup.iter().filter(|s| s.kind != StackKind::Finish) {
        let least = if matches!(sheet.kind, StackKind::Copper(_)) {
            LEAST_COPPER
        } else {
            1
        };
        if sheet.thickness < least {
            ask(sheet, "usable thickness");
        }
        let insulation = matches!(sheet.kind, StackKind::Core | StackKind::Prepreg);
        if insulation && !sheet.permittivity.is_some_and(|e| (1.0..=100.0).contains(&e)) {
            ask(sheet, "usable dielectric constant");
        }
    }
    if !board.stackup.iter().any(|s| matches!(s.kind, StackKind::Copper(_))) {
        problems.push(Problem::new("The stackup has no copper. Add it in the board setup."));
    }
    problems
}

fn metres(sheet: &StackLayer) -> f64 {
    to_mm(sheet.thickness) * 1e-3
}

fn medium(sheet: &StackLayer) -> Medium {
    Medium {
        permittivity: sheet.permittivity.unwrap_or(1.0),
        loss_tangent: sheet.loss_tangent.unwrap_or(0.0).max(0.0),
    }
}

/// Insulation, bottom first, and copper, top first. Inner copper lies in the resin that was pressed
/// around it, so the sheet it sinks into also fills the space beside its tracks.
fn sheets(stack: &[StackLayer]) -> (Vec<Slab>, Vec<Copper>) {
    let stack: Vec<_> = stack.iter().filter(|s| s.kind != StackKind::Finish).collect();
    let (mut slabs, mut copper) = (Vec::<Slab>::new(), Vec::new());
    let mut height = 0.0;
    let mut sunk = 0.0;
    for (i, sheet) in stack.iter().enumerate() {
        let below = height - metres(sheet);
        let StackKind::Copper(id) = sheet.kind else {
            slabs.push(Slab {
                bottom: below,
                top: height + sunk,
                medium: medium(sheet),
            });
            (height, sunk) = (below, 0.0);
            continue;
        };
        let over = i.checked_sub(1).map(|i| stack[i].kind);
        let under = stack.get(i + 1).map(|s| s.kind);
        let points_up = match (over, under) {
            (None, _) => true,
            (_, None) => false,
            (a, b) => a == Some(StackKind::Prepreg) || b != Some(StackKind::Prepreg),
        };
        if !points_up {
            sunk = metres(sheet);
        } else if let Some(slab) = slabs.last_mut() {
            slab.bottom = below;
        }
        let (base, tip) = if points_up { (below, height) } else { (height, below) };
        copper.push(Copper {
            id,
            base,
            tip,
            roughness: to_mm(sheet.roughness.unwrap_or(0).max(0)) * 1e-3,
        });
        height = below;
    }
    // Copper on the underside sinks into nothing but the mask or the air.
    slabs.reverse();
    (slabs, copper)
}

/// The solder mask on one side. Paste and print carry no thickness that matters.
fn mask(stack: &[StackLayer], top: bool, notes: &mut Vec<String>) -> Option<Mask> {
    let outer = |s: &&StackLayer| s.kind == StackKind::Finish && s.name.ends_with(".Mask") && s.thickness > 0;
    let is_copper = |s: &StackLayer| matches!(s.kind, StackKind::Copper(_));
    let sheet = if top {
        stack.iter().take_while(|s| !is_copper(s)).find(outer)
    } else {
        stack.iter().rev().take_while(|s| !is_copper(s)).find(outer)
    }?;
    if sheet.permittivity.is_none() {
        notes.push(format!(
            "{} has no dielectric constant in the stackup, so it is taken as {MASK_PERMITTIVITY}.",
            sheet.name
        ));
    }
    Some(Mask {
        thickness: metres(sheet),
        medium: Medium {
            permittivity: sheet.permittivity.unwrap_or(MASK_PERMITTIVITY).max(1.0),
            ..medium(sheet)
        },
    })
}

fn assumed(stack: &[StackLayer]) -> Vec<String> {
    let mut notes = Vec::new();
    let insulation = |s: &&StackLayer| matches!(s.kind, StackKind::Core | StackKind::Prepreg);
    if stack
        .iter()
        .filter(insulation)
        .any(|s| s.loss_tangent.unwrap_or(0.0) <= 0.0)
    {
        notes.push("Some insulation has no loss tangent in the stackup and is taken as lossless.".into());
    }
    let copper = |s: &&StackLayer| matches!(s.kind, StackKind::Copper(_));
    if stack.iter().filter(copper).any(|s| s.roughness.is_none()) {
        notes.push("Some copper has no roughness in the stackup and is taken as smooth, so its loss reads low.".into());
    }
    notes
}
