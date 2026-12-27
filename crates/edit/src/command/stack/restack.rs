//! A board built as one of the [`STANDARDS`](super::standards::STANDARDS), with as many copper layers as that has.
//!
//! The copper layers a board has stay on the side they are on: those above the middle keep their place from the top,
//! and those below it from the bottom. So layers come and go in the middle.

use std::ops::RangeInclusive;

use ecad_model::*;

use super::{
    Error, Relayered,
    layers::{Sheets, blank, copper_of, is_insulation, named},
    standards::{Insulation, LOSS_TANGENT, StackWish, Standard},
    start,
};

/// What each inner layer of a board is for, from the top down. `None` leaves it as it is, and a new one gets its
/// [usual use](usual_uses).
pub type Uses = Option<Vec<CopperUse>>;

/// How thick the core of a board of two layers may be. Makers offer it in many steps.
const CORE: RangeInclusive<Nm> = 100_000..=6_000_000;

/// The layers and the stack of a board that is to be built as `standard`. Copper that `wish` asks for otherwise is as
/// it says, and so is the core of a board of two layers.
pub fn restack(board: &Board, standard: &Standard, wish: &StackWish, uses: &Uses) -> Result<Relayered, Error> {
    let kept = kept(board, standard.copper_layers())?;
    let gone = layers_that_go(board, standard.copper_layers());
    let ends = |ends: (LayerId, LayerId)| gone.contains(&ends.0) || gone.contains(&ends.1);
    if board.vias.iter().any(|via| ends(via.span)) || board.spans.iter().any(|span| ends(span.layers)) {
        return Err(Error::Unfit(
            "Some vias or via spans end on an inner layer that would go. Change or delete them first.",
        ));
    }
    let (top, bottom) = finishes(board);
    let mut sheets: Sheets = top;
    let count = kept.len();
    let insulation = standard.insulation().map(Some).chain([None]);
    for (n, below) in insulation.enumerate() {
        let is_outer = n == 0 || n + 1 == count;
        let thickness = match is_outer {
            true => wish.copper.0.unwrap_or(standard.copper.0),
            false => wish.copper.1.unwrap_or(standard.copper.1),
        };
        sheets.push((blank(StackKind::Copper(LayerId::default()), thickness), None));
        sheets.extend(below.map(|below| (sheet(below), None)));
    }
    sheets.extend(bottom);
    if count == 2 && wish.thickness != standard.thickness {
        fit_core(&mut sheets, wish.thickness)?;
    }
    let mut plan = named(board, sheets, &kept);
    name_uses(&mut plan, uses);
    Ok(plan)
}

/// The copper layers that a board loses when it has only so many.
pub fn layers_that_go(board: &Board, count: usize) -> Vec<LayerId> {
    let copper: Vec<LayerId> = board.copper().collect();
    let half = count / 2;
    let last = copper.len().saturating_sub(half);
    copper.get(half..last).unwrap_or_default().to_vec()
}

/// What inner layers are for on boards with so many copper layers, from the top down. Each signal layer is beside a
/// plane, and the outer ones beside ground: ST AN4488 (rev 7, figures 21 and 22) has the first two so, and TI SPRAAR7J
/// (table 3-1) the third.
fn usual_uses(count: usize) -> &'static [CopperUse] {
    use CopperUse::{Power as Plane, Signal};
    match count {
        4 => &[Plane, Plane],
        6 => &[Plane, Plane, Signal, Plane],
        8 => &[Plane, Signal, Signal, Plane, Signal, Plane],
        _ => &[],
    }
}

/// For each copper layer of the new board the one it is now.
fn kept(board: &Board, count: usize) -> Result<Vec<Option<LayerId>>, Error> {
    let copper: Vec<LayerId> = board.copper().collect();
    if copper.len() < 2 || !copper.len().is_multiple_of(2) {
        return Err(Error::Unfit(
            "Standard stackups are for boards with an even number of copper layers.",
        ));
    }
    let half = copper.len().min(count) / 2;
    let one = |n: usize| {
        let from_bottom = count - n;
        let stays = (n < half).then_some(n);
        let stays = stays.or((from_bottom <= half).then(|| copper.len() - from_bottom));
        stays.map(|at| copper[at])
    };
    Ok((0..count).map(one).collect())
}

/// Solder mask, paste and print of both sides, as they are now or as KiCad starts with.
fn finishes(board: &Board) -> (Sheets, Sheets) {
    let is_inside = |sheet: &StackLayer| copper_of(sheet).is_some() || is_insulation(sheet);
    let (first, last) = (
        board.stackup.iter().position(is_inside),
        board.stackup.iter().rposition(is_inside),
    );
    let (Some(first), Some(last)) = (first, last) else {
        let (top, bottom) = start::finishes(board);
        let new = |sheets: Vec<StackLayer>| sheets.into_iter().map(|sheet| (sheet, None)).collect();
        return (new(top), new(bottom));
    };
    let mut all: Sheets = board.stackup.iter().cloned().zip((0..).map(Some)).collect();
    let bottom = all.split_off(last + 1);
    all.truncate(first);
    (all, bottom)
}

fn sheet(of: &Insulation) -> StackLayer {
    let kind = if of.is_prepreg {
        StackKind::Prepreg
    } else {
        StackKind::Core
    };
    StackLayer {
        material: Some(of.material.into()),
        permittivity: Some(of.permittivity),
        loss_tangent: Some(LOSS_TANGENT),
        ..blank(kind, of.thickness)
    }
}

/// Makes the core of a board of two layers as thick as it has to be.
fn fit_core(sheets: &mut Sheets, thickness: Nm) -> Result<(), Error> {
    let others = sheets.iter().filter(|(sheet, _)| !is_insulation(sheet));
    let core = thickness - others.map(|(sheet, _)| sheet.thickness).sum::<Nm>();
    if !CORE.contains(&core) {
        return Err(Error::Unfit("A board of two layers can't be that thick or thin."));
    }
    let sheets = sheets.iter_mut().filter(|(sheet, _)| is_insulation(sheet));
    sheets.for_each(|(sheet, _)| sheet.thickness = core);
    Ok(())
}

fn name_uses(plan: &mut Relayered, uses: &Uses) {
    let count = plan.copper.len();
    for (n, (layer, was)) in plan.copper.iter_mut().enumerate().skip(1).take(count - 2) {
        let asked = uses.as_ref().and_then(|uses| uses.get(n - 1));
        let usual = || usual_uses(count).get(n - 1).filter(|_| was.is_none());
        if let Some(to) = asked.or_else(usual) {
            layer.kind = LayerKind::Copper(*to);
        }
    }
}

/// What is on copper layers, in words for a list: tracks, areas, drawings and texts.
pub fn what_is_on(board: &Board, layers: &[LayerId]) -> Vec<String> {
    let is_on = |layer: LayerId| layers.contains(&layer);
    let areas = board.zones.iter().filter(|zone| zone.keepout.is_none());
    let areas = areas.filter(|zone| layers.iter().any(|layer| zone.layers.contains(*layer)));
    let all = [
        (
            board.tracks.iter().filter(|track| is_on(track.layer)).count(),
            "track",
            "",
        ),
        (areas.count(), "area", "the copper of "),
        (
            board.shapes.iter().filter(|shape| is_on(shape.layer)).count(),
            "drawing",
            "",
        ),
        (board.texts.iter().filter(|text| is_on(text.layer)).count(), "text", ""),
    ];
    let some = all.into_iter().filter(|(count, ..)| *count > 0);
    let words = some.map(|(count, what, of)| format!("{of}{count} {what}{}", if count == 1 { "" } else { "s" }));
    words.collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    #[test]
    fn layers_come_and_go_in_the_middle() {
        let board = |count: u8| {
            let layer = |n: u8| Layer {
                name: format!("L{n}").into(),
                title: None,
                kind: LayerKind::Copper(CopperUse::Signal),
                side: Side::Inner,
            };
            Board {
                layers: Arc::new((0..count).map(layer).collect()),
                ..Board::default()
            }
        };
        let numbers = |has, count| -> Vec<Option<u8>> {
            let kept = kept(&board(has), count).unwrap();
            kept.into_iter().map(|layer| layer.map(|layer| layer.0)).collect()
        };
        assert_eq!(numbers(2, 4), [Some(0), None, None, Some(1)]);
        assert_eq!(numbers(4, 6), [Some(0), Some(1), None, None, Some(2), Some(3)]);
        assert_eq!(numbers(6, 4), [Some(0), Some(1), Some(4), Some(5)]);
        assert_eq!(numbers(4, 4), [Some(0), Some(1), Some(2), Some(3)]);
        assert!(kept(&board(3), 4).is_err() && kept(&board(1), 2).is_err());
        assert_eq!(layers_that_go(&board(6), 4), [LayerId(2), LayerId(3)]);
        assert_eq!(layers_that_go(&board(4), 6), []);
        assert_eq!(layers_that_go(&board(4), 4), []);
    }
}
