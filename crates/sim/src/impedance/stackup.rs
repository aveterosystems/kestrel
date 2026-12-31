//! The board's sheets as a field solver needs them: where each starts, and what it is made of.

use std::f64::consts::PI;
use std::sync::Arc;

use ecad_model::{Board, DielectricModel, LayerId, Nm, Roughness, StackKind, StackLayer, to_mm};

use super::laminate::{Laminate, REFERENCE};
use crate::Problem;

/// Solder mask without a figure of its own is taken as this, as KiCad does.
const MASK_PERMITTIVITY: f64 = 3.3;
/// Copper thinner than this, in nanometres, cannot be real, and the solver would lose its footing.
const LEAST_COPPER: Nm = 100;
/// Narrowing on each side as a share of the copper's thickness. Polar's paper on etch taper
/// (Staniforth and Gaudion, IPC Expo 2002) takes 5 to 10 µm on copper of 35 µm.
const USUAL_TAPER: f64 = 0.2;

/// What fills a place: its dielectric constant and how much of the field it turns into heat. Both are at
/// [`REFERENCE`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Medium {
    pub permittivity: f64,
    /// Of insulation that is the same at every frequency.
    pub loss_tangent: f64,
    /// Of a laminate that changes with frequency, whose loss follows from this instead ([`Laminate::slope`]).
    pub slope: f64,
}

impl Medium {
    pub const AIR: Self = Self {
        permittivity: 1.0,
        loss_tangent: 0.0,
        slope: 0.0,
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
    /// Ten-point roughness Rz of the base and of the other faces, in metres. Smooth where it isn't known.
    pub roughness: [f64; 2],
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
    /// The board's own sheets, top first, from which the rest was made.
    pub(super) sheets: Arc<Vec<StackLayer>>,
}

impl Stackup {
    /// Fails with everything that is missing or cannot be real.
    pub fn new(board: &Board) -> Result<Self, Vec<Problem>> {
        Self::of_sheets(board.stackup.clone(), USUAL_TAPER)
    }

    /// The same board with each of its sheets changed, as a board may come out of the press.
    pub(super) fn varied(&self, change: impl Fn(&mut StackLayer)) -> Result<Self, Vec<Problem>> {
        let mut sheets = self.sheets.as_ref().clone();
        sheets.iter_mut().for_each(change);
        Self::of_sheets(Arc::new(sheets), self.taper)
    }

    fn of_sheets(stack: Arc<Vec<StackLayer>>, taper: f64) -> Result<Self, Vec<Problem>> {
        let problems = missing(&stack);
        if !problems.is_empty() {
            return Err(problems);
        }
        let (slabs, copper) = sheets(&stack);
        let mut notes = Vec::new();
        let masks = [true, false].map(|top| mask(&stack, top, &mut notes));
        notes.extend(assumed(&stack));
        Ok(Self {
            taper,
            slabs,
            copper,
            masks,
            notes,
            sheets: stack,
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

fn missing(stack: &[StackLayer]) -> Vec<Problem> {
    if stack.is_empty() {
        return vec![Problem::new(
            "No physical stackup, so impedance can't be calculated. Set it in Board setup.",
        )];
    }
    let mut problems = Vec::new();
    let mut ask = |sheet: &StackLayer, what: &str| {
        problems.push(Problem::new(format!(
            "{} has no {what} in the stackup. Set it in Board setup.",
            sheet.name
        )));
    };
    for sheet in stack.iter().filter(|s| s.kind != StackKind::Finish) {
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
    if !stack.iter().any(|s| matches!(s.kind, StackKind::Copper(_))) {
        problems.push(Problem::new("The stackup has no copper. Add it in Board setup."));
    }
    problems
}

fn metres(sheet: &StackLayer) -> f64 {
    to_mm(sheet.thickness) * 1e-3
}

fn medium(sheet: &StackLayer) -> Medium {
    let permittivity = sheet.permittivity.unwrap_or(1.0);
    let loss_tangent = sheet.loss_tangent.unwrap_or(0.0).max(0.0);
    match wideband(sheet) {
        Some(laminate) => Medium {
            permittivity: laminate.at(REFERENCE).0,
            loss_tangent: 0.0,
            slope: laminate.slope,
        },
        None => Medium {
            permittivity,
            loss_tangent,
            slope: 0.0,
        },
    }
}

/// The laminate of a sheet that says it follows Djordjevic and Sarkar, at the frequency KiCad takes where it says
/// none.
fn wideband(sheet: &StackLayer) -> Option<Laminate> {
    let frequency = sheet.spec_frequency.unwrap_or(REFERENCE);
    let fit = |e: f64| Laminate::fit(e, sheet.loss_tangent.unwrap_or(0.0), frequency);
    (sheet.dielectric_model == DielectricModel::DjordjevicSarkar).then(|| fit(sheet.permittivity?))?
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
            roughness: faces(sheet.roughness, points_up),
        });
        height = below;
    }
    // Copper on the underside sinks into nothing but the mask or the air.
    slabs.reverse();
    (slabs, copper)
}

/// Rz of the base and of the tip of copper in metres, from those of its faces. Smooth where it isn't known.
fn faces(roughness: Roughness, points_up: bool) -> [f64; 2] {
    let (base, tip) = match points_up {
        true => (roughness.lower, roughness.upper),
        false => (roughness.upper, roughness.lower),
    };
    [base, tip].map(|rz| to_mm(rz.unwrap_or(0).max(0)) * 1e-3)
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
            "{} has no dielectric constant in the stackup, using {MASK_PERMITTIVITY}.",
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
        notes.push("Some dielectrics have no loss tangent in the stackup and are treated as lossless.".into());
    }
    let lost = |s: &&StackLayer| {
        s.dielectric_model == DielectricModel::DjordjevicSarkar
            && s.loss_tangent.unwrap_or(0.0) > 0.0
            && wideband(s).is_none()
    };
    if let Some(sheet) = stack.iter().filter(insulation).find(lost) {
        notes.push(format!(
            "{} has a spec frequency outside 1 kHz to 1 THz, so its dielectric constant is taken as the same at every \
             frequency.",
            sheet.name
        ));
    }
    let copper = |s: &&StackLayer| matches!(s.kind, StackKind::Copper(_));
    let unknown = |s: &&StackLayer| s.roughness.upper.is_none() || s.roughness.lower.is_none();
    let smooth: Vec<&str> = stack.iter().filter(copper).filter(unknown).map(|s| &*s.name).collect();
    if !smooth.is_empty() {
        notes.push(format!(
            "Copper roughness isn't set for {}, so that copper is taken as smooth and loss reads low.",
            smooth.join(", ")
        ));
    }
    notes
}
