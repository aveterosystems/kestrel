//! Changing what the board is made of: the sheets of its layer stack.
//!
//! `mod` holds the changes and what each may be, `colours` gives mask and printing theirs, `mirror` which sheets lie opposite each other, `start` makes a stack
//! for a board whose file has none, `layers` works out one with more or fewer copper layers, `standards` has the
//! stackups that board makers sell and `restack` builds a board as one of them. `spans` says which layers vias may run
//! between, and `via_rules` what vias of each kind get and may be.

mod colours;
mod layers;
mod mirror;
mod restack;
mod spans;
mod standards;
mod start;
#[cfg(test)]
mod tests;
mod via_rules;

use std::{ops::RangeInclusive, sync::Arc};

use ecad_model::*;

use super::Error;

pub use layers::{Relayered, add_layers, remove_layers};
pub use mirror::{is_symmetric, opposite};
pub use restack::{Uses, layers_that_go, restack, what_is_on};
pub use spans::spans_in_use;
pub use standards::{Insulation, STANDARDS, StackWish, Standard};

/// A change to the layer stack. Sheets go by their place in [`Board::stackup`].
#[derive(Clone, Debug, PartialEq)]
pub enum StackEdit {
    /// Gives a board without a stack an even one, as thick as the board.
    Start,
    /// Changes one sheet, and with `mirrored` the one opposite it as well, if there is one like it.
    Sheet {
        sheet: usize,
        to: SheetSetting,
        mirrored: bool,
    },
    /// Colours the solder mask or the silkscreen, on one side or on both. By the names that board makers have for
    /// colours, or as `#RRGGBBAA`. `None` leaves it to the maker.
    Colour {
        kind: LayerKind,
        side: Option<Side>,
        colour: Option<Arc<str>>,
    },
    /// Whether vias may run only between the layers of a list. It starts with those that they run between now.
    LimitVias(bool),
    /// Lets vias run between two more layers, and no others than those of the list.
    AddSpan(ViaSpan),
    RemoveSpan(ViaSpan),
    /// What vias of each kind get and may be, all of it at once.
    ViaRules(ViaRules),
}

/// One property of a sheet, and its new value.
#[derive(Clone, Debug, PartialEq)]
pub enum SheetSetting {
    Thickness(Nm),
    /// Relative dielectric constant, of anything but copper.
    Permittivity(f64),
    LossTangent(f64),
    /// The frequency in hertz that the dielectric constant and loss tangent of insulation hold at.
    SpecFrequency(f64),
    /// How those of insulation change with frequency.
    DielectricModel(DielectricModel),
    /// What insulation is made of, with the figures of that material.
    Material {
        name: Arc<str>,
        permittivity: f64,
        loss_tangent: f64,
    },
    /// `true` for prepreg and `false` for core. Counts for the whole layer of insulation, however many sheets it has.
    Prepreg(bool),
    /// What a copper layer is for. The opposite layer keeps its own use.
    Use(CopperUse),
    /// The ten-point roughness Rz of the upper or the lower face of a copper layer. `None` where it isn't known. The
    /// opposite layer gets it on its opposite face.
    Roughness {
        upper: bool,
        rz: Option<Nm>,
    },
}

const THICKNESS: RangeInclusive<Nm> = 1_000..=10_000_000;
const PERMITTIVITY: RangeInclusive<f64> = 1.0..=100.0;
const LOSS: RangeInclusive<f64> = 0.0..=1.0;
/// The band in which KiCad fits the Djordjevic-Sarkar model (`dielectric_djordjevic_sarkar.h`).
const SPEC_FREQUENCY: RangeInclusive<f64> = 1e3..=1e12;
/// Rz of copper foil. IPC-4562 sets no top for standard profile, and makers' rougher foils stay well below this.
const ROUGHNESS: RangeInclusive<Nm> = 0..=30_000;

/// Whether copper can have this Rz, and if not, why.
pub fn roughness_fits(rz: Nm) -> Result<(), &'static str> {
    match ROUGHNESS.contains(&rz) {
        true => Ok(()),
        false => Err("Rz must be 0 to 30 µm."),
    }
}

const NOT_FOR_IT: Error = Error::Unfit("This layer doesn't have that setting.");

pub(super) fn change(board: &mut Board, edit: &StackEdit) -> Result<(), Error> {
    match edit {
        StackEdit::Start => {
            if !board.stackup.is_empty() {
                return Err(Error::Unfit("This board already has a layer stack."));
            }
            board.stackup = Arc::new(start::even(board)?);
        }
        StackEdit::Sheet { sheet, to, mirrored } => {
            check(to)?;
            set(board, *sheet, to)?;
            let other = opposite(&board.stackup, *sheet).filter(|_| *mirrored);
            if let (Some(other), false) = (other, matches!(to, SheetSetting::Use(_))) {
                set(board, other, &mirrored_setting(to))?;
            }
        }
        StackEdit::Colour { kind, side, colour } => return colours::set(board, *kind, *side, colour),
        StackEdit::LimitVias(on) => return spans::limit(board, *on),
        StackEdit::AddSpan(span) => return spans::add(board, *span),
        StackEdit::RemoveSpan(span) => return spans::remove(board, *span),
        StackEdit::ViaRules(rules) => return via_rules::set(board, rules),
    }
    // KiCad keeps the thickness of the whole board beside the stack, and has it as the sum.
    board.thickness = board.stackup.iter().map(|sheet| sheet.thickness).sum();
    Ok(())
}

/// The same setting for the sheet opposite, which is upside down.
fn mirrored_setting(to: &SheetSetting) -> SheetSetting {
    match *to {
        SheetSetting::Roughness { upper, rz } => SheetSetting::Roughness { upper: !upper, rz },
        ref other => other.clone(),
    }
}

fn check(to: &SheetSetting) -> Result<(), Error> {
    let permittivity = |v: &f64| PERMITTIVITY.contains(v);
    let loss = |v: &f64| LOSS.contains(v);
    if let SheetSetting::Roughness { rz: Some(v), .. } = to {
        return roughness_fits(*v).map_err(Error::Unfit);
    }
    let why = match to {
        SheetSetting::Thickness(v) if !THICKNESS.contains(v) => "Layer thickness must be 1 to 10,000 µm.",
        SheetSetting::Permittivity(v) if !permittivity(v) => "The dielectric constant must be 1 to 100.",
        SheetSetting::LossTangent(v) if !loss(v) => "The loss tangent must be 0 to 1.",
        SheetSetting::SpecFrequency(v) if !SPEC_FREQUENCY.contains(v) => "The frequency must be 1 kHz to 1 THz.",
        SheetSetting::Material {
            permittivity: e,
            loss_tangent: t,
            ..
        } if !permittivity(e) || !loss(t) => "This material has invalid values.",
        _ => return Ok(()),
    };
    Err(Error::Unfit(why))
}

fn set(board: &mut Board, sheet: usize, to: &SheetSetting) -> Result<(), Error> {
    let stack = Arc::make_mut(&mut board.stackup);
    let gone = Error::Unfit("That layer no longer exists.");
    let ply = stack.get_mut(sheet).ok_or(gone)?;
    let insulation = matches!(ply.kind, StackKind::Core | StackKind::Prepreg);
    let copper = match ply.kind {
        StackKind::Copper(layer) => Some(layer),
        _ => None,
    };
    match to {
        // Paste and print have no thickness of their own.
        SheetSetting::Thickness(v) if ply.kind != StackKind::Finish || ply.thickness > 0 => ply.thickness = *v,
        SheetSetting::Permittivity(v) if copper.is_none() => ply.permittivity = Some(*v),
        SheetSetting::LossTangent(v) if copper.is_none() => ply.loss_tangent = Some(*v),
        SheetSetting::SpecFrequency(v) if insulation => ply.spec_frequency = Some(*v),
        SheetSetting::DielectricModel(to) if insulation => ply.dielectric_model = *to,
        SheetSetting::Material {
            name,
            permittivity,
            loss_tangent,
        } if insulation => {
            ply.material = Some(name.clone());
            ply.permittivity = Some(*permittivity);
            ply.loss_tangent = Some(*loss_tangent);
        }
        SheetSetting::Prepreg(on) if insulation => {
            let kind = if *on { StackKind::Prepreg } else { StackKind::Core };
            let name = ply.name.clone();
            stack.iter_mut().filter(|s| s.name == name).for_each(|s| s.kind = kind);
        }
        SheetSetting::Roughness { upper, rz } if copper.is_some() => match upper {
            true => ply.roughness.upper = *rz,
            false => ply.roughness.lower = *rz,
        },
        SheetSetting::Use(to) => {
            let layer = copper.ok_or(NOT_FOR_IT)?;
            let layer = Arc::make_mut(&mut board.layers).get_mut(layer.0 as usize);
            layer.ok_or(NOT_FOR_IT)?.kind = LayerKind::Copper(*to);
        }
        _ => return Err(NOT_FOR_IT),
    }
    Ok(())
}
