//! The framed blocks of the schematic, and its sheets that are used more than once, so that each circuit gets a place of
//! its own on the board.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use ecad_arrange::Block as Framed;
use ecad_edit::{Block, Item};
use ecad_model::{Board, Footprint, Nm, Schematic};
use ecad_place::{Need, Thing, Wish};

use super::middle::middle;
use super::wishes::pad;

/// How much a millimetre counts that a block is wider or taller than it need be, in millimetres of wire.
const TOGETHER: f64 = 12.0;
/// The same for a millimetre from a circuit of the supply to the edge that all of them are along. They take few tracks and
/// block many, so P. Salmony has them in a strip there, and the middle free for signals.
const SUPPLY_EDGE: f64 = 4.0;
/// And for a millimetre more than [`STEP`] from one circuit of a supply to the next, or to the connector it comes in or leaves at.
const ON_THE_WAY: f64 = 2.0;
const STEP: Nm = 5_000_000;

/// For so many parts that two blocks share, one of them may have another. Most channels have far more.
const FOR_ONE_MORE: usize = 5;

/// A wish for each block to stand by itself, and for those that are the same to look the same.
pub(super) fn blocks(board: &Board, schematic: &Schematic, wishes: &[Wish]) -> Vec<Wish> {
    let mut all = of(board, &ecad_arrange::blocks(schematic), wishes);
    let framed: HashSet<u32> = all.iter().flat_map(|wish| wish.need.parts()).collect();
    let edges = at_edges(wishes);
    let is_taken = |part: &u32| framed.contains(part) || edges.contains(part);
    for channels in sheets_used_again(board, is_taken) {
        let block = |parts: &Vec<u32>| Wish {
            need: Need::Block(parts.clone()),
            weight: TOGETHER,
        };
        all.extend(channels.iter().map(block));
        all.push(Wish {
            need: Need::Alike(channels),
            weight: 1.0,
        });
    }
    all
}

/// A wish for each module of the circuit that isn't in front of a connector or at the edge already. What is to look like
/// something else is laid out with all of its sheet.
pub(super) fn modules(board: &Board, schematic: &Schematic, needs: &[ecad_needs::Need], wishes: &[Wish]) -> Vec<Wish> {
    let mut taken = at_edges(wishes);
    let rows = wishes
        .iter()
        .filter(|wish| matches!(wish.need, Need::InFront { .. } | Need::Alike(_)));
    taken.extend(rows.flat_map(|wish| wish.need.parts()));
    let circuit = ecad_needs::Circuit::read(board, schematic);
    let modules = circuit.modules(needs, |part| taken.contains(&(part as u32)));
    let is_loose = |part: &u32| !taken.contains(part);
    let supply: Vec<u32> = circuit
        .supply_parts()
        .into_iter()
        .map(|part| part as u32)
        .filter(is_loose)
        .collect();
    let supply = (!supply.is_empty()).then_some(Wish {
        need: Need::AtOneEdge(supply),
        weight: SUPPLY_EDGE,
    });
    // Whoever framed a circuit in the schematic wants its parts together, and those outside of it apart.
    let block = |part: &u32| {
        wishes
            .iter()
            .position(|wish| matches!(&wish.need, Need::Block(all) if all.contains(part)))
    };
    let in_blocks = |module: Vec<usize>| {
        let mut parts: BTreeMap<Option<usize>, Vec<u32>> = BTreeMap::new();
        for part in module.into_iter().map(|part| part as u32) {
            parts.entry(block(&part)).or_default().push(part);
        }
        parts.into_values().filter(|parts| parts.len() > 1)
    };
    let wish = |parts: Vec<u32>| Wish {
        need: Need::Module(parts),
        weight: 1.0,
    };
    let follows = |[a, b]: [ecad_needs::PinName; 2]| {
        let (from, to) = (pad(board, &a)?, pad(board, &b)?);
        let need = Need::Near {
            thing: Thing::Pad(from),
            to,
            distance: STEP,
        };
        Some(Wish {
            need,
            weight: ON_THE_WAY,
        })
    };
    let supply_way = circuit.supply_way().into_iter().filter_map(follows);
    // Last, as they may have to give way.
    middle(board, &circuit, needs)
        .into_iter()
        .chain(supply)
        .chain(supply_way)
        .chain(modules.into_iter().flat_map(in_blocks).map(wish))
        .collect()
}

/// The parts of each sheet that is used more than once, for each time it is used, in the same order every time.
fn sheets_used_again(board: &Board, is_taken: impl Fn(&u32) -> bool) -> Vec<Vec<Vec<u32>>> {
    // A path names the sheets down to the part, and then its symbol, which is the same one each time.
    let mut uses: BTreeMap<&str, BTreeMap<&str, u32>> = BTreeMap::new();
    for (n, part) in (0..).zip(board.footprints.iter()).filter(|(n, _)| !is_taken(n)) {
        if let Some((sheet, symbol)) = part.path.as_deref().and_then(|path| path.rsplit_once('/')) {
            uses.entry(sheet).or_default().insert(symbol, n);
        }
    }
    let mut left: Vec<BTreeMap<&str, u32>> = uses.into_values().collect();
    let mut sets = Vec::new();
    while let Some(first) = left.pop() {
        let is_same = |other: &BTreeMap<&str, u32>| other.keys().any(|symbol| first.contains_key(symbol));
        let (mut same, rest): (Vec<_>, Vec<_>) = left.into_iter().partition(is_same);
        left = rest;
        same.push(first);
        let library = |sheet: &BTreeMap<&str, u32>, symbol: &str| {
            let part = sheet.get(symbol)?;
            Some(&board.footprints[*part as usize].library)
        };
        // What is another part in one of them can't look the same.
        let is_shared = |symbol: &&&str| {
            let first = library(&same[0], symbol);
            first.is_some() && same.iter().all(|sheet| library(sheet, symbol) == first)
        };
        let shared: Vec<&str> = same[0].keys().filter(is_shared).copied().collect();
        if same.len() > 1 && shared.len() > 1 {
            let parts = |sheet: &BTreeMap<&str, u32>| shared.iter().map(|symbol| sheet[symbol]).collect();
            sets.push(same.iter().map(parts).collect());
        }
    }
    sets
}

/// The parts that belong at the edge. They aren't among what has to look the same, as each edge has them another way
/// round.
fn at_edges(wishes: &[Wish]) -> HashSet<u32> {
    let edges = wishes.iter().filter_map(|wish| match wish.need {
        Need::Edge { part, .. } => Some(part),
        _ => None,
    });
    edges.collect()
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

/// The blocks that are there several times, joined in the same way each time. One may have a few parts more, such as the
/// resistor that gives the second of two chips another address. Those have no place in the others.
fn alike(board: &Board, blocks: &[Vec<u32>], wishes: &[Wish]) -> Vec<Wish> {
    let edges = at_edges(wishes);
    let inner = |block: &Vec<u32>| block.iter().filter(|part| !edges.contains(part)).copied().collect();
    let mut left: Vec<Vec<u32>> = blocks
        .iter()
        .map(inner)
        .filter(|parts: &Vec<u32>| parts.len() > 1)
        .collect();
    // From the end, the smallest of them comes first.
    left.sort_by_key(|parts| std::cmp::Reverse(parts.len()));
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
    let own = first.parts().len();
    if !(own..=own + own / FOR_ONE_MORE).contains(&other.len()) {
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
    fn a_channel_with_one_part_more_still_looks_like_the_others() {
        // Channels of five parts, and a resistor that only the second one has.
        let channel = |n: u32| {
            let net = |of: u32| 10 * n + of;
            [
                part(&format!("U{n}"), &[1, net(1), net(2), net(3), net(4)]),
                part(&format!("R{n}"), &[net(1), net(2)]),
                part(&format!("C{n}"), &[1, net(2)]),
                part(&format!("L{n}"), &[net(2), net(3)]),
                part(&format!("D{n}"), &[net(3), 1]),
            ]
        };
        let strap = part("R9", &[24, 1]);
        let board = Board {
            footprints: Arc::new((1..=2).flat_map(channel).chain([strap]).collect()),
            ..Board::default()
        };
        let sets = |blocks: &[Vec<u32>]| alike(&board, blocks, &[]);
        let wishes = sets(&[(5..=10).collect(), (0..5).collect()]);
        let [
            Wish {
                need: Need::Alike(channels),
                ..
            },
        ] = &wishes[..]
        else {
            panic!("{wishes:?}")
        };
        let mut pairs: Vec<_> = channels[0].iter().zip(&channels[1]).collect();
        pairs.sort();
        assert_eq!(pairs, [(&0, &5), (&1, &6), (&2, &7), (&3, &8), (&4, &9)]);
        // With two more it is another circuit.
        assert_eq!(sets(&[(5..=10).collect(), (0..4).collect()]).len(), 0);
    }

    #[test]
    fn a_capacitor_in_the_block_of_another_chip_stays_there() {
        let (board, mut framed) = board();
        framed[0].parts.push("C2".into());
        framed.truncate(2);
        let needs = of(&board, &framed, &[near(7, 4)]);
        assert_eq!(needs[0].need, Need::Block(vec![0, 1, 2, 7]));
    }

    #[test]
    fn a_sheet_that_is_used_again_looks_the_same_each_time() {
        let on = |sheet: &str, symbol: &str, reference: &str| {
            let mut part = part(reference, &[1, 2]);
            Arc::make_mut(&mut part).path = Some(format!("/{sheet}/{symbol}").into());
            part
        };
        // The third part is another one the second time, and the last is on a sheet of its own.
        let parts = vec![
            on("left", "a", "U1"),
            on("left", "b", "R1"),
            on("left", "c", "C1"),
            on("right", "b", "R2"),
            on("right", "a", "U2"),
            on("right", "c", "L2"),
            on("power", "d", "U3"),
        ];
        let board = Board {
            footprints: Arc::new(parts),
            ..Board::default()
        };
        let needs = |wishes: &[Wish]| -> Vec<Need> {
            let all = blocks(&board, &Schematic::default(), wishes);
            all.into_iter().map(|wish| wish.need).collect()
        };
        let [Need::Block(one), Need::Block(two), Need::Alike(channels)] = &needs(&[])[..] else {
            panic!("{:?}", needs(&[]))
        };
        assert_eq!(channels, &[one.clone(), two.clone()]);
        let mut both = [one.clone(), two.clone()];
        both.sort();
        assert_eq!(both, [[0, 1], [4, 3]]);
        // With one at the edge of the board too little is left that is there twice.
        assert_eq!(needs(&[at_the_edge(1)]), []);
    }
}
