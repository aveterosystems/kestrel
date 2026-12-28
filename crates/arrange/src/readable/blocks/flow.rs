//! Which way round a part reads best.
//!
//! IEC 61082-1, clause 7.1.1, lets signals flow from left to right and from top to bottom, and in circuit diagrams
//! higher supplies stand above lower ones. The standard itself was not at hand; this is how its published summaries
//! and the symbols of IEC 60617 have it. How much it costs to lie the other way is our own choice.

use ecad_model::PinKind;

use super::{Block, Variant};
use crate::circuit::{Circuit, NetKind, Piece};
use crate::squares::Way;

/// What a part costs that lies where it should stand, between a signal and a supply.
const LYING: i32 = 5;
/// What a part costs that stands in the way of a supply that runs through it. It outweighs the corner that this
/// saves at the symbol of the supply.
const STANDING: i32 = 12;
/// What a part costs whose supply is below it or whose ground is above.
const UPSIDE_DOWN: i32 = 12;
/// What a part costs that signals run through from right to left.
const BACKWARDS: i32 = 10;

/// Adds what it costs to stand the wrong way round to every way of drawing a part.
pub(super) fn weigh(circuit: &Circuit, blocks: &mut [Block]) {
    let flow = Flow::of(circuit, blocks);
    for block in blocks.iter_mut().filter(|block| block.pieces.len() == 1) {
        for variant in block
            .variants
            .iter_mut()
            .filter(|variant| is_upside_down(circuit, variant))
        {
            variant.cost += UPSIDE_DOWN;
        }
        let nets: Vec<usize> = block.nets.iter().copied().collect();
        if is_connector(circuit, block) {
            let is_input = circuit.origins.inputs.contains(&block.pieces[0]);
            let wrong = if is_input {
                Some(Way::Left)
            } else {
                let at_the_end = ends_its_group(circuit, block.pieces[0]).then_some(Way::Right);
                flow.wrong_side(&nets).or(at_the_end)
            };
            // A reader looks for what comes in at the left first, so the other way isn't even tried.
            let is_right = |variant: &Variant| !ways(variant).any(|way| Some(way.1) == wrong);
            if block.variants.iter().any(is_right) {
                block.variants.retain(is_right);
            }
        } else if let [_, _] = nets[..] {
            let lies = lies(circuit, circuit.pieces[block.pieces[0]].letters(), &nets);
            for variant in &mut block.variants {
                let is_level = ways(variant).any(|way| way.1.is_level());
                variant.cost += match lies {
                    Some(true) if !is_level => STANDING,
                    Some(false) if is_level => LYING,
                    _ => 0,
                };

                variant.cost += if flow.runs_back(variant) { BACKWARDS } else { 0 };
            }
        }
    }
}

fn ways(variant: &Variant) -> impl Iterator<Item = (usize, Way)> {
    variant.joints.iter().map(|joint| (joint.net, joint.places[0].1))
}

fn is_connector(circuit: &Circuit, block: &Block) -> bool {
    circuit.pieces[block.pieces[0]].is_connector()
}

/// Whether signals come into the group of a connector from others and none leaves by it, so that it is where they go
/// out of the board.
fn ends_its_group(circuit: &Circuit, connector: usize) -> bool {
    let own = &circuit.pieces[connector];
    let leads_out = |piece: &Piece| {
        let nets = piece.pins.iter().filter_map(|pin| pin.net);
        let mut signals = nets.filter(|&net| circuit.nets[net].kind == NetKind::Signal);
        signals.any(|net| {
            let mut others = circuit.pieces.iter().filter(|other| !other.is_with(own));
            let is_there = |other: &Piece| other.pins.iter().any(|pin| pin.net == Some(net));
            !circuit.nets[net].islands.is_empty() || others.any(is_there)
        })
    };
    !leads_out(own)
        && circuit
            .pieces
            .iter()
            .any(|piece| piece.is_with(own) && leads_out(piece))
}

fn is_upside_down(circuit: &Circuit, variant: &Variant) -> bool {
    ways(variant).any(|(net, way)| match circuit.nets[net].kind {
        NetKind::Supply if is_low(&circuit.nets[net].name) => way == Way::Up,
        NetKind::Supply => way == Way::Down,
        NetKind::Ground => way == Way::Up,
        NetKind::Signal => false,
    })
}

/// Whether a supply is below ground, as the negative one of an amplifier is.
fn is_low(name: &str) -> bool {
    name.starts_with('-') || name.to_uppercase().starts_with("VEE")
}

/// Whether a part with two ends should lie: what a supply runs through does, and what hangs between a signal and a
/// supply does not. Without either it is as it comes.
fn lies(circuit: &Circuit, letters: &str, nets: &[usize]) -> Option<bool> {
    let kinds: Vec<NetKind> = nets.iter().map(|&net| circuit.nets[net].kind).collect();
    let signals = kinds.iter().filter(|kind| **kind == NetKind::Signal).count();
    let has_ground = kinds.contains(&NetKind::Ground);
    match signals {
        _ if has_ground => Some(false),
        2 => None,
        1 if matches!(letters, "L" | "F" | "FB") => Some(true),
        1 => Some(false),
        _ => Some(true),
    }
}

/// Where signals come from, as far as the pins say it.
struct Flow {
    /// The nets at the two ends of parts that signals run through both ways.
    through: Vec<(usize, usize)>,
    /// How many parts it is from the nearest input of the circuit to each net.
    depths: Vec<Option<usize>>,
    /// Nets that an input reads, and nets that an output drives.
    read: Vec<usize>,
    driven: Vec<usize>,
}

impl Flow {
    fn of(circuit: &Circuit, blocks: &[Block]) -> Self {
        let is_signal = |net: &usize| circuit.nets[*net].kind == NetKind::Signal;
        let through = blocks
            .iter()
            .filter(|block| !is_connector(circuit, block) && block.pieces.len() == 1);
        let through = through.filter_map(|block| match block.nets.iter().copied().collect::<Vec<_>>()[..] {
            [a, b] if is_signal(&a) && is_signal(&b) => Some((a, b)),
            _ => None,
        });
        let mut flow = Self {
            through: through.collect(),
            depths: Vec::new(),
            read: nets_at(circuit, &[PinKind::Input]),
            driven: nets_at(circuit, &[PinKind::Output, PinKind::PowerOut]),
        };
        let is_input = |block: &Block| circuit.origins.inputs.contains(&block.pieces[0]);
        let connectors = blocks.iter().filter(|block| is_connector(circuit, block));
        let nets = connectors.map(|block| (is_input(block), block.nets.iter().copied().filter(is_signal)));
        let nets = nets.map(|(is_input, nets)| (is_input, nets.collect::<Vec<_>>()));
        let sources: Vec<usize> = nets
            .filter(|(is_input, nets)| *is_input || flow.wrong_side(nets) == Some(Way::Left))
            .flat_map(|(_, nets)| nets)
            .collect();
        flow.depths = flow.spread(circuit.nets.len(), &sources, &crossed(circuit));
        flow
    }

    /// How many parts away each net is. `on` are more ways from net to net, that go one way only.
    fn spread(&self, count: usize, from: &[usize], on: &[(usize, usize)]) -> Vec<Option<usize>> {
        let mut depths = vec![None; count];
        from.iter().for_each(|&net| depths[net] = Some(0));
        let both = self.through.iter().flat_map(|&(a, b)| [(a, b), (b, a)]);
        let ways: Vec<(usize, usize)> = both.chain(on.iter().copied()).collect();
        for depth in 0..count {
            for &(a, b) in ways
                .iter()
                .filter(|way| depths[way.0] == Some(depth))
                .collect::<Vec<_>>()
            {
                depths[b] = depths[b].or((a != b).then_some(depth + 1));
            }
        }
        depths
    }

    /// The side that the pins of a connector should not be on. What comes in stands on the left with its pins on
    /// the right, and what goes out the other way round.
    fn wrong_side(&self, nets: &[usize]) -> Option<Way> {
        let count = nets
            .iter()
            .chain(&self.read)
            .chain(&self.driven)
            .max()
            .map_or(0, |&net| net + 1);
        let count = self
            .through
            .iter()
            .map(|way| way.0.max(way.1) + 1)
            .max()
            .unwrap_or(0)
            .max(count);
        let depths = self.spread(count, nets, &[]);
        let nearest = |to: &[usize]| to.iter().filter_map(|&net| depths[net]).min();
        match (nearest(&self.read), nearest(&self.driven)) {
            // An input right beside it may be on any side of its part.
            (Some(0), _) | (None, None) => None,
            (Some(read), driven) if driven.is_none_or(|driven| read <= driven) => Some(Way::Left),
            _ => Some(Way::Right),
        }
    }

    fn runs_back(&self, variant: &Variant) -> bool {
        let depth = |way: Way| ways(variant).find(|w| w.1 == way).and_then(|w| self.depths[w.0]);
        depth(Way::Left)
            .zip(depth(Way::Right))
            .is_some_and(|(left, right)| left > right)
    }
}

fn nets_at(circuit: &Circuit, kinds: &[PinKind]) -> Vec<usize> {
    let pins = circuit
        .pieces
        .iter()
        .flat_map(|piece| std::iter::zip(&piece.pins, piece.pin_defs()));
    let pins = pins.filter(|(_, def)| kinds.contains(&def.kind));
    let nets = pins.filter_map(|(pin, _)| pin.net);
    nets.filter(|&net| circuit.nets[net].kind == NetKind::Signal).collect()
}

/// From each input of a part to each of its outputs.
fn crossed(circuit: &Circuit) -> Vec<(usize, usize)> {
    let mut ways = Vec::new();
    for piece in &circuit.pieces {
        let at = |kind: PinKind| {
            let pins = std::iter::zip(&piece.pins, piece.pin_defs()).filter(move |(_, def)| def.kind == kind);
            pins.filter_map(|(pin, _)| pin.net).collect::<Vec<_>>()
        };
        let outputs = at(PinKind::Output);
        ways.extend(
            at(PinKind::Input)
                .iter()
                .flat_map(|&a| outputs.iter().map(move |&b| (a, b))),
        );
    }
    ways
}
