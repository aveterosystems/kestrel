//! More or fewer copper layers. Everything on a board says which layer it is on, so this only works out what the board
//! is to be made of, and [`crate::History::replace`] takes the board over once all that is on it has followed.

use std::{collections::HashSet, sync::Arc};

use ecad_model::*;

use super::Error;
use crate::command::add_net;

/// The most copper layers that KiCad's files can hold.
const MOST: usize = 32;

/// The copper layers and the stack that a board is to have.
#[derive(Clone, Debug, PartialEq)]
pub struct Relayered {
    /// From the top down, each with the layer it is now. `None` for a new one.
    pub copper: Vec<(Layer, Option<LayerId>)>,
    /// From the top down, each with its place in [`Board::stackup`] now. `None` for a new one.
    pub sheets: Sheets,
}

impl Relayered {
    /// Whether a board has these layers and this stack already.
    pub fn is_of(&self, board: &Board) -> bool {
        let is_same = |(at, (layer, was)): (usize, &(Layer, Option<LayerId>))| {
            was.is_some_and(|was| usize::from(was.0) == at) && board.layers.get(at) == Some(layer)
        };
        self.copper.len() == board.copper().count()
            && self.copper.iter().enumerate().all(is_same)
            && self.sheets.iter().map(|sheet| &sheet.0).eq(board.stackup.iter())
    }

    /// The spans of a board, by the numbers that its layers have then.
    pub fn spans(&self, board: &Board) -> Vec<ViaSpan> {
        let now = |layer: LayerId| {
            let at = self.copper.iter().position(|(_, was)| *was == Some(layer))?;
            Some(LayerId(at as u8))
        };
        let moved = |span: &ViaSpan| {
            Some(ViaSpan {
                layers: (now(span.layers.0)?, now(span.layers.1)?),
                ..*span
            })
        };
        board.spans.iter().filter_map(moved).collect()
    }

    /// The board as it was read again with these layers, with what isn't in its file: `before` has it.
    pub fn completed(&self, before: &Board, read: Board) -> Board {
        let mut board = Board {
            net_settings: before.net_settings.clone(),
            limits: before.limits.clone(),
            spans: self.spans(before).into(),
            signal_checks: before.signal_checks.clone(),
            test_points: before.test_points.clone(),
            via_rules: before.via_rules.clone(),
            net_routing: before.net_routing.clone(),
            layout_needs: before.layout_needs.clone(),
            loads: before.loads.clone(),
            custom_rules: before.custom_rules.clone(),
            ..read
        };
        board.settle_classes();
        // A net that nothing is on yet isn't in the file either.
        let known: HashSet<Arc<str>> = board.nets.iter().map(|net| net.name.clone()).collect();
        for net in before.nets.iter().filter(|net| !known.contains(&net.name)) {
            if let Some(class) = before.classes.get(net.class as usize) {
                add_net(&mut board, &net.name, class);
            }
        }
        board
    }
}

pub(super) type Sheets = Vec<(StackLayer, Option<usize>)>;

/// Two more copper layers: one right above or below `beside`, and one as far from the other side of the board. They
/// come in pairs, or the board would bow, and KiCad has no other boards either. Each brings a sheet of prepreg.
pub fn add_layers(board: &Board, beside: LayerId, is_below: bool) -> Result<Relayered, Error> {
    let count = known_copper(board)?;
    let at = place(beside, count)?;
    if at == 0 && !is_below || at + 1 == count && is_below {
        return Err(Error::Unfit("Copper layers can only be added inside the board."));
    }
    if count + 2 > MOST {
        return Err(Error::Unfit("A board can have at most 32 copper layers."));
    }
    let (copper, prepreg) = (new_copper(board), new_prepreg(board));
    let mut sheets = numbered(board);
    let mut both = [(at, is_below), (count - 1 - at, !is_below)];
    // The lower one goes first, so that the upper one is still where it was.
    both.sort_unstable();
    for (n, is_below) in both.into_iter().rev() {
        let beside = sheet_of(&sheets, n);
        let (to, pair) = if is_below {
            (beside + 1, [&prepreg, &copper])
        } else {
            (beside, [&copper, &prepreg])
        };
        sheets.splice(to..to, pair.map(|sheet| (sheet.clone(), None)));
    }
    Ok(relayered(board, sheets))
}

/// The board without a copper layer and the [opposite](Board::opposite) one. A layer of insulation goes with each: prepreg rather than core,
/// and else the one on the outside.
pub fn remove_layers(board: &Board, layer: LayerId) -> Result<Relayered, Error> {
    let count = known_copper(board)?;
    let at = place(layer, count)?;
    if at == 0 || at + 1 == count {
        return Err(Error::Unfit("The outer copper layers can't be removed."));
    }
    let gone = [layer, board.opposite(layer)];
    if board
        .vias
        .iter()
        .any(|v| gone.contains(&v.span.0) || gone.contains(&v.span.1))
    {
        return Err(Error::Unfit(
            "Some vias start or end on this layer or the opposite one. Change or delete them first.",
        ));
    }
    let ends = |span: &ViaSpan| gone.contains(&span.layers.0) || gone.contains(&span.layers.1);
    if board.spans.iter().any(ends) {
        return Err(Error::Unfit(
            "A via span uses this layer or the opposite one. Remove it first.",
        ));
    }
    let mut sheets = numbered(board);
    let mut both = gone.map(|l| usize::from(l.0));
    both.sort_unstable();
    for n in both.into_iter().rev() {
        let at = sheet_of(&sheets, n);
        let (above, below) = (insulation(&sheets, at, false), insulation(&sheets, at, true));
        let is_prepreg = |n: Option<usize>| n.is_some_and(|n| sheets[n].0.kind == StackKind::Prepreg);
        let is_upper = n < count / 2;
        let takes_above = match (is_prepreg(above), is_prepreg(below)) {
            (true, false) => true,
            (false, true) => false,
            _ => is_upper,
        };
        let name = if takes_above { above } else { below }.map(|n| sheets[n].0.name.clone());
        sheets.remove(at);
        sheets.retain(|(sheet, _)| !is_insulation(sheet) || Some(&sheet.name) != name.as_ref());
    }
    Ok(relayered(board, sheets))
}

/// How many copper layers there are, if the stack has the same ones in the same order.
fn known_copper(board: &Board) -> Result<usize, Error> {
    let on_board: Vec<LayerId> = board.copper().collect();
    let in_stack = board.stackup.iter().filter_map(copper_of);
    if !in_stack.eq(on_board.iter().copied()) || !on_board.len().is_multiple_of(2) || on_board.is_empty() {
        return Err(Error::Unfit("The layer stack doesn't match the board's copper layers."));
    }
    Ok(on_board.len())
}

fn place(layer: LayerId, count: usize) -> Result<usize, Error> {
    let at = usize::from(layer.0);
    let gone = Error::Unfit("That copper layer no longer exists.");
    (at < count).then_some(at).ok_or(gone)
}

fn numbered(board: &Board) -> Sheets {
    board.stackup.iter().cloned().zip((0..).map(Some)).collect()
}

pub(super) fn copper_of(sheet: &StackLayer) -> Option<LayerId> {
    match sheet.kind {
        StackKind::Copper(layer) => Some(layer),
        _ => None,
    }
}

pub(super) fn is_insulation(sheet: &StackLayer) -> bool {
    matches!(sheet.kind, StackKind::Core | StackKind::Prepreg)
}

/// Where in the stack the copper layer is that is the `n`th from the top.
fn sheet_of(sheets: &Sheets, n: usize) -> usize {
    let mut copper = (0..).zip(sheets).filter(|(_, (sheet, _))| copper_of(sheet).is_some());
    copper.nth(n).map_or(0, |(at, _)| at)
}

/// The sheet of insulation that touches the copper at this place, on one side of it.
fn insulation(sheets: &Sheets, at: usize, is_below: bool) -> Option<usize> {
    let n = if is_below { at + 1 } else { at.checked_sub(1)? };
    sheets.get(n).filter(|(sheet, _)| is_insulation(sheet)).map(|_| n)
}

/// Copper like that inside the board, or like that on the outside if there is none.
fn new_copper(board: &Board) -> StackLayer {
    let mut copper = board.stackup.iter().filter(|s| copper_of(s).is_some());
    let outer = copper.next();
    let like = copper.next().filter(|_| board.copper().count() > 2).or(outer);
    let thickness = like.map_or(35_000, |sheet| sheet.thickness);
    blank(StackKind::Copper(LayerId(0)), thickness)
}

/// Prepreg like that in the board, or a common one if it has none.
fn new_prepreg(board: &Board) -> StackLayer {
    let like = board.stackup.iter().find(|s| s.kind == StackKind::Prepreg);
    let common = || StackLayer {
        material: Some("FR4".into()),
        permittivity: Some(4.5),
        loss_tangent: Some(0.02),
        ..blank(StackKind::Prepreg, 100_000)
    };
    StackLayer {
        name: "".into(),
        ..like.cloned().unwrap_or_else(common)
    }
}

pub(super) fn blank(kind: StackKind, thickness: Nm) -> StackLayer {
    StackLayer {
        name: "".into(),
        kind,
        thickness,
        material: None,
        colour: None,
        permittivity: None,
        loss_tangent: None,
        roughness: Default::default(),
        spec_frequency: None,
        dielectric_model: Default::default(),
    }
}

/// The same layers and sheets by the names and numbers that go with their new places.
fn relayered(board: &Board, sheets: Sheets) -> Relayered {
    let kept = |(sheet, was): &(StackLayer, Option<usize>)| Some(was.and(Some(copper_of(sheet)?)));
    let kept: Vec<Option<LayerId>> = sheets.iter().filter_map(kept).collect();
    named(board, sheets, &kept)
}

/// Gives copper and insulation their names and numbers. `kept` has the layer that each of the copper is now.
pub(super) fn named(board: &Board, mut sheets: Sheets, kept: &[Option<LayerId>]) -> Relayered {
    let count = kept.len();
    let mut copper: Vec<(Layer, Option<LayerId>)> = Vec::with_capacity(count);
    let (mut gaps, mut last) = (0, None);
    for (sheet, _) in &mut sheets {
        if copper_of(sheet).is_some() {
            let was = kept[copper.len()];
            let new = copper_layer(board, was, copper.len(), count);
            (sheet.kind, sheet.name) = (StackKind::Copper(LayerId(copper.len() as u8)), new.name.clone());
            copper.push((new, was));
            last = None;
        } else if is_insulation(sheet) {
            // Several sheets of one name are one layer of insulation.
            if last.as_ref() != Some(&sheet.name) {
                gaps += 1;
                last = Some(sheet.name.clone());
            }
            sheet.name = format!("dielectric {gaps}").into();
        }
    }
    Relayered { copper, sheets }
}

fn copper_layer(board: &Board, was: Option<LayerId>, at: usize, count: usize) -> Layer {
    let (name, side) = match at {
        0 => ("F.Cu".into(), Side::Top),
        n if n + 1 == count => ("B.Cu".into(), Side::Bottom),
        n => (Arc::from(format!("In{n}.Cu")), Side::Inner),
    };
    let old = was.and_then(|layer| board.layers.get(usize::from(layer.0)));
    Layer {
        title: old.and_then(|l| l.title.clone()).filter(|title| *title != name),
        kind: old.map_or(LayerKind::Copper(CopperUse::Signal), |l| l.kind),
        name,
        side,
    }
}
