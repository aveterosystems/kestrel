//! The framed blocks of the schematic, so that each circuit gets a place of its own on the board.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ecad_arrange::Block as Framed;
use ecad_edit::{Block, Item};
use ecad_model::{Board, Footprint, Schematic};
use ecad_place::{Need, Thing, Wish};

/// How much a millimetre counts that a block is wider or taller than it need be, in millimetres of wire.
const TOGETHER: f64 = 12.0;

/// A wish for each block to stand by itself, and for those that are the same to look the same.
pub(super) fn blocks(board: &Board, schematic: &Schematic, wishes: &[Wish]) -> Vec<Wish> {
    of(board, &ecad_arrange::blocks(schematic), wishes)
}

fn of(board: &Board, framed: &[Framed], wishes: &[Wish]) -> Vec<Wish> {
    let parts: HashMap<&str, u32> = board.footprints.iter().map(|f| f.reference()).zip(0..).collect();
    let mut block_of: HashMap<u32, usize> = HashMap::new();
    for (n, block) in framed.iter().enumerate() {
        let parts = block.parts.iter().filter_map(|part| parts.get(&**part));
        block_of.extend(parts.map(|&part| (part, n)));
    }
    let is_small = |part: u32| board.footprints[part as usize].pads.len() <= 2;
    let served: HashSet<usize> = block_of
        .iter()
        .filter(|(part, _)| !is_small(**part))
        .map(|(_, &n)| n)
        .collect();
    // Capacitors are often drawn in a block of their own, but each belongs at a pin of the chip that it serves.
    for wish in wishes {
        if let Need::Near {
            thing: Thing::Pad(from),
            to,
            ..
        } = &wish.need
            && is_small(from.part)
            && block_of.get(&from.part).is_none_or(|own| !served.contains(own))
            && let Some(&block) = block_of.get(&to.part)
        {
            block_of.insert(from.part, block);
        }
    }
    let mut blocks = vec![Vec::new(); framed.len()];
    for (part, block) in block_of {
        blocks[block].push(part);
    }
    blocks.iter_mut().for_each(|parts| parts.sort_unstable());
    blocks.retain(|parts| parts.len() > 1);
    let wish = |parts| Wish {
        need: Need::Block(parts),
        weight: TOGETHER,
    };
    let alike = alike(board, &blocks, wishes);
    blocks.into_iter().map(wish).chain(alike).collect()
}

/// The blocks that are there several times, joined in the same way each time. A part that belongs at the edge isn't
/// one of what has to look the same, as each edge has it another way round.
fn alike(board: &Board, blocks: &[Vec<u32>], wishes: &[Wish]) -> Vec<Wish> {
    let edges = wishes.iter().filter_map(|wish| match wish.need {
        Need::Edge { part, .. } => Some(part),
        _ => None,
    });
    let edges: HashSet<u32> = edges.collect();
    let inner = |block: &Vec<u32>| block.iter().filter(|part| !edges.contains(part)).copied().collect();
    let mut left: Vec<Vec<u32>> = blocks
        .iter()
        .map(inner)
        .filter(|parts: &Vec<u32>| parts.len() > 1)
        .collect();
    let mut sets = Vec::new();
    while let Some(block) = left.pop() {
        let items: Vec<Item> = block.iter().copied().map(Item::Footprint).collect();
        let Some(first) = Block::new(board, &items) else {
            continue;
        };
        let mut set = vec![first.parts().to_vec()];
        left.retain(|other| match like(&first, board, other) {
            Some(parts) => {
                set.push(parts);
                false
            }
            None => true,
        });
        if set.len() > 1 {
            sets.push(set);
        }
    }
    let wish = |set| Wish {
        need: Need::Alike(set),
        weight: 1.0,
    };
    sets.into_iter().map(wish).collect()
}

/// The parts of another block in the order of those that they stand for. They are looked for on a board with nothing
/// else on it, as a capacitor between two supplies could else stand for one of any block.
fn like(first: &Block, board: &Board, other: &[u32]) -> Option<Vec<u32>> {
    if other.len() != first.parts().len() {
        return None;
    }
    let only = |(n, part): (u32, &Arc<Footprint>)| match other.contains(&n) {
        true => part.clone(),
        false => Arc::default(),
    };
    let alone = Board {
        footprints: Arc::new((0..).zip(board.footprints.iter()).map(only).collect()),
        // The search takes a board that shares its layers for the block's own.
        layers: Arc::new(board.layers.to_vec()),
        ..board.clone()
    };
    let twins = first.twins_on(&alone).ok()?;
    twins.into_iter().next().map(|twin| twin.parts)
}

#[cfg(test)]
mod tests {
    use ecad_model::*;

    use super::*;

    fn part(reference: &str, nets: &[u32]) -> Arc<Footprint> {
        let pad = |(n, &net): (usize, &u32)| Pad {
            number: (n + 1).to_string().into(),
            net: NetId(net),
            ..Pad::default()
        };
        Arc::new(Footprint {
            properties: vec![Property {
                name: "Reference".into(),
                value: reference.into(),
                text: None,
            }],
            library: reference[..1].into(),
            pads: nets.iter().enumerate().map(pad).collect(),
            ..Footprint::default()
        })
    }

    /// Two channels of a chip, a resistor and a connector, with their capacitors in a block of their own.
    fn board() -> (Board, Vec<Framed>) {
        let channel = |n: u32| {
            let net = |of: u32| 10 * n + of;
            [
                part(&format!("U{n}"), &[1, 2, net(1), net(2)]),
                part(&format!("R{n}"), &[net(1), net(2)]),
                part(&format!("J{n}"), &[net(2), 2]),
                part(&format!("C{n}"), &[1, 2]),
            ]
        };
        let board = Board {
            footprints: Arc::new((1..=2).flat_map(channel).collect()),
            ..Board::default()
        };
        let framed = |title: &str, parts: &[&str]| Framed {
            title: title.into(),
            parts: parts.iter().map(|part| (*part).into()).collect(),
        };
        let framed = vec![
            framed("Channel 1", &["J1", "R1", "U1"]),
            framed("Channel 2", &["J2", "R2", "U2"]),
            framed("Decoupling", &["C1", "C2"]),
        ];
        (board, framed)
    }

    fn near(part: u32, to: u32) -> Wish {
        let need = Need::Near {
            thing: Thing::Pad(ecad_place::PadRef { part, pad: 0 }),
            to: ecad_place::PadRef { part: to, pad: 0 },
            distance: 0,
        };
        Wish { need, weight: 1.0 }
    }

    fn at_the_edge(part: u32) -> Wish {
        let need = Need::Edge {
            part,
            faces: 0.0,
            overhang: 0,
        };
        Wish { need, weight: 1.0 }
    }

    #[test]
    fn a_capacitor_goes_with_the_chip_it_serves_and_channels_look_the_same() {
        let (board, framed) = board();
        let wishes = [near(3, 0), near(7, 4), at_the_edge(2), at_the_edge(6)];
        let needs: Vec<Need> = of(&board, &framed, &wishes).into_iter().map(|wish| wish.need).collect();
        let [Need::Block(one), Need::Block(two), Need::Alike(channels)] = &needs[..] else {
            panic!("{needs:?}")
        };
        assert_eq!((&one[..], &two[..]), (&[0, 1, 2, 3][..], &[4, 5, 6, 7][..]));
        // The connectors are not in it, and each part stands for the one that is joined as it is.
        let first = channels.iter().find(|channel| channel.contains(&0)).unwrap();
        let second = channels.iter().find(|channel| channel.contains(&4)).unwrap();
        let mut pairs: Vec<_> = first.iter().zip(second).collect();
        pairs.sort();
        assert_eq!(pairs, [(&0, &4), (&1, &5), (&3, &7)]);
    }

    #[test]
    fn a_capacitor_in_the_block_of_another_chip_stays_there() {
        let (board, mut framed) = board();
        framed[0].parts.push("C2".into());
        framed.truncate(2);
        let needs = of(&board, &framed, &[near(7, 4)]);
        assert_eq!(needs[0].need, Need::Block(vec![0, 1, 2, 7]));
    }
}
