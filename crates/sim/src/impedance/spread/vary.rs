//! A board as it may come out of the press: its sheets and tracks off what was drawn by given shares.

use ecad_model::{Nm, StackKind, StackLayer};

use super::Input;
use crate::Problem;
use crate::impedance::section::Section;
use crate::impedance::stackup::Stackup;

/// The stackup and the cut with every input off by its share, in the order of [`Input::ALL`].
pub(in crate::impedance) fn as_made(
    stack: &Stackup,
    section: &Section,
    shares: &[f64; 5],
) -> Result<(Stackup, Section), Problem> {
    let by = |input: Input| 1.0 + shares[input.index()];
    let scaled = |length: Nm, input: Input| (length as f64 * by(input)).round() as Nm;
    let change = |sheet: &mut StackLayer| match sheet.kind {
        StackKind::Core | StackKind::Prepreg => {
            sheet.thickness = scaled(sheet.thickness, Input::Height);
            sheet.permittivity = sheet.permittivity.map(|e| e * by(Input::Permittivity));
        }
        StackKind::Copper(_) => sheet.thickness = scaled(sheet.thickness, Input::Copper),
        StackKind::Finish if sheet.name.ends_with(".Mask") => sheet.thickness = scaled(sheet.thickness, Input::Mask),
        StackKind::Finish => {}
    };
    let first = |problems: Vec<Problem>| {
        let none = || Problem::new("Couldn't vary the stackup.");
        problems.into_iter().next().unwrap_or_else(none)
    };
    let stack = stack.varied(change).map_err(first)?;
    Ok((stack, etched(section, shares[Input::Width.index()])))
}

/// Each track wider by a share. Etching takes the same off every edge of copper on a layer, so the copper beside
/// the tracks grows alike, and the pitch of a pair stays as it was (as Polar's solvers vary width).
fn etched(section: &Section, share: f64) -> Section {
    let widest = section.tracks.iter().map(|t| t.right - t.left).max().unwrap_or(0);
    let side = (widest as f64 * share / 2.0).round() as Nm;
    let mut out = section.clone();
    let layers: Vec<_> = section.tracks.iter().map(|t| t.layer).collect();
    let on_layers = out.returns.iter_mut().filter(|r| layers.contains(&r.layer));
    for strip in out.tracks.iter_mut().chain(on_layers) {
        (strip.left, strip.right) = (strip.left - side, strip.right + side);
    }
    out
}
