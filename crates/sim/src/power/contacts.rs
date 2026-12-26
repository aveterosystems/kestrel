//! Finding the pads and places where current enters or leaves.

use std::sync::Arc;

use ecad_model::{Board, Footprint, NetId, Pad, PadKind, Point};
use i_overlay::core::fill_rule::FillRule;

use super::Spot;
use crate::Problem;
use crate::copper::{self, Outlines};
use crate::setup::Pins;
use crate::stack::Stack;

/// A pad, or a probe, with a value of its own.
#[derive(Clone, Debug)]
pub(super) struct Contact {
    pub at: Point,
    /// The place of its value.
    pub node: usize,
    pub outlines: Outlines,
    /// Places in [`Stack::copper`].
    pub layers: Vec<usize>,
    pub net: NetId,
    /// The part and the number of the pad.
    pub pin: Option<(String, String)>,
    /// Whether it is soldered into a plated hole, and which, once the holes are known.
    pub through: bool,
    pub hole: Option<usize>,
}

/// Finds the pads or the place of a spot, before any mesh exists.
pub(super) fn contacts(board: &Board, stack: &Stack, spot: &Spot) -> Result<Vec<Contact>, Vec<Problem>> {
    match spot {
        Spot::Probe {
            net,
            layer,
            at,
            diameter,
        } => probe(board, stack, net, layer, *at, *diameter)
            .map(|c| vec![c])
            .map_err(|p| vec![p]),
        Spot::Pins(pins) => pads(board, stack, pins),
    }
}

fn probe(board: &Board, stack: &Stack, net: &str, layer: &str, at: Point, diameter: i64) -> Result<Contact, Problem> {
    let net = find_net(board, net)?;
    let layer = stack.copper.iter().position(|c| c.name == layer).ok_or_else(|| {
        Problem::new(format!(
            "This board has no copper layer called {layer}. Pick another one."
        ))
    })?;
    Ok(Contact {
        at,
        node: 0,
        outlines: vec![copper::circle(at, diameter.max(1) as f64 / 2.0)],
        layers: vec![layer],
        net,
        pin: None,
        through: false,
        hole: None,
    })
}

fn pads(board: &Board, stack: &Stack, pins: &Pins) -> Result<Vec<Contact>, Vec<Problem>> {
    let net = find_net(board, &pins.net).map_err(|p| vec![p])?;
    let part = &pins.part;
    let fp = find_part(board, part).ok_or_else(|| {
        vec![Problem::new(format!(
            "This board has no part called {part}. Pick another one in the setup."
        ))]
    })?;
    let mut problems = wrong_pads(fp, pins, net);
    let wanted = |p: &&Pad| pins.pads.is_empty() || pins.pads.iter().any(|n| **n == *p.number);
    let found: Vec<Contact> = fp
        .pads
        .iter()
        .filter(|p| p.net == net && p.kind != PadKind::Unplated)
        .filter(wanted)
        .filter_map(|p| pad_contact(fp, p, stack))
        .collect();
    if found.is_empty() && problems.is_empty() {
        problems.push(Problem::new(format!(
            "{part} has no pad on {}. Pick another part or net in the setup.",
            pins.net
        )));
    }
    if problems.is_empty() { Ok(found) } else { Err(problems) }
}

/// The pads asked for that the part does not have, or not on this net.
fn wrong_pads(fp: &Footprint, pins: &Pins, net: NetId) -> Vec<Problem> {
    let part = &pins.part;
    let mut problems = Vec::new();
    for want in &pins.pads {
        let mut same = fp.pads.iter().filter(|p| *p.number == **want).peekable();
        if same.peek().is_none() {
            problems.push(Problem::new(format!(
                "{part} has no pad {want}. Pick another one in the setup."
            )));
        } else if !same.any(|p| p.net == net) {
            problems.push(Problem::new(format!(
                "Pad {want} of {part} is not on {}. Pick another pad or net in the setup.",
                pins.net
            )));
        }
    }
    problems
}

/// `None` for a pad that is on no copper layer.
fn pad_contact(fp: &Footprint, p: &Pad, stack: &Stack) -> Option<Contact> {
    let layers: Vec<usize> = (0..stack.copper.len())
        .filter(|&l| p.layers.contains(stack.copper[l].id))
        .collect();
    if layers.is_empty() {
        return None;
    }
    let mut outlines = vec![];
    copper::pad(fp, p, &mut outlines);
    Some(Contact {
        at: copper::pad_centre(fp, p),
        node: 0,
        outlines: copper::join(&outlines, FillRule::default()),
        layers,
        net: p.net,
        pin: Some((fp.reference().to_owned(), p.number.to_string())),
        through: p.kind == PadKind::Through,
        hole: None,
    })
}

pub(crate) fn find_part<'a>(board: &'a Board, name: &str) -> Option<&'a Arc<Footprint>> {
    board.footprints.iter().find(|f| f.reference() == name)
}

fn find_net(board: &Board, name: &str) -> Result<NetId, Problem> {
    let found = board.net(name).filter(|&n| n != NetId::NONE);
    found.ok_or_else(|| {
        Problem::new(format!(
            "This board has no net called {name}. Pick another one in the setup."
        ))
    })
}
