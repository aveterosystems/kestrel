//! Finds the parts that are joined as others are. It starts from the main part and goes on along the nets, and where
//! several parts would do it tries the likeliest first and goes back when that leads nowhere.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};

use ecad_model::*;

use super::Twin;

/// How many pairs of parts are tried for one twin before it is given up.
const TRIES: u32 = 2_000;

/// The net on each pad by its number. Pads with one number are joined, so the first that has a net stands for all.
pub(super) fn pins(part: &Footprint) -> BTreeMap<&str, NetId> {
    let mut pins = BTreeMap::new();
    for pad in part.pads.iter().filter(|pad| !pad.number.is_empty()) {
        let net = pins.entry(&*pad.number).or_insert(pad.net);
        if *net == NetId::NONE {
            *net = pad.net;
        }
    }
    pins
}

struct Part<'a> {
    pins: BTreeMap<&'a str, NetId>,
    /// Its name without that of its library, as projects call the same library differently.
    footprint: &'a str,
    value: &'a str,
    /// Its sheets and its symbol.
    path: Vec<&'a str>,
    /// Its reference, such as "R" and 12.
    letters: &'a str,
    number: u32,
}

impl<'a> Part<'a> {
    fn all(board: &'a Board) -> Vec<Self> {
        board.footprints.iter().map(|part| Self::new(part)).collect()
    }

    fn new(part: &'a Footprint) -> Self {
        let reference = part.reference();
        let letters = reference.trim_end_matches(|c: char| c.is_ascii_digit());
        Self {
            pins: pins(part),
            footprint: part.library.rsplit(':').next().unwrap_or_default(),
            value: part.value(),
            path: part.path.as_deref().unwrap_or("").split('/').collect(),
            letters,
            number: reference[letters.len()..].parse().unwrap_or(0),
        }
    }

    fn is_like(&self, other: &Self) -> bool {
        self.footprint == other.footprint && self.pins.keys().eq(other.pins.keys())
    }
}

struct Search<'a> {
    /// The parts of the board that the block is on.
    own: Vec<Part<'a>>,
    /// Those of the board that is searched, which can be the same one.
    parts: Vec<Part<'a>>,
    block: &'a [u32],
    /// The parts on each net of the board that is searched.
    on_net: HashMap<NetId, Vec<u32>>,
    /// The nets that join parts of the block to one another.
    joins: HashSet<NetId>,
    taken: HashSet<u32>,
    tries: u32,
    /// The most parts that had a counterpart at once, and the one that had none then.
    stuck: (usize, Option<u32>),
}

/// Which parts and nets stand for those of the block so far.
#[derive(Clone, Default)]
struct Pairs {
    parts: HashMap<u32, u32>,
    taken: HashSet<u32>,
    nets: HashMap<NetId, NetId>,
    back: HashMap<NetId, NetId>,
}

/// `board` is where the block is, and `on` the board that is searched. `None` for that is the same board.
pub(super) fn twins(board: &Board, block: &[u32], on: Option<&Board>) -> Result<Vec<Twin>, Option<u32>> {
    let (own, parts) = (Part::all(board), Part::all(on.unwrap_or(board)));
    let mut on_net: HashMap<NetId, Vec<u32>> = HashMap::new();
    for (n, part) in (0..).zip(&parts) {
        for net in part.pins.values().collect::<HashSet<_>>() {
            on_net.entry(*net).or_default().push(n);
        }
    }
    let mut seen = HashSet::new();
    let all = block.iter().flat_map(|&n| own[n as usize].pins.values().copied());
    let joins = all.filter(|net| *net != NetId::NONE && !seen.insert(*net)).collect();
    let mut search = Search {
        own,
        parts,
        block,
        on_net,
        joins,
        taken: block.iter().copied().filter(|_| on.is_none()).collect(),
        tries: 0,
        stuck: (0, None),
    };
    let main = block[0];
    let mut found = Vec::new();
    for other in search.like(main, &Pairs::default()) {
        search.tries = 0;
        let none = Pairs::default();
        let first = search
            .joined(main, other, &none)
            .map(|nets| none.with(main, other, nets));
        if let Some(pairs) = first.and_then(|pairs| search.go_on(pairs)) {
            let parts: Vec<u32> = block.iter().map(|part| pairs.parts[part]).collect();
            search.taken.extend(&parts);
            found.push(Twin { parts });
        }
    }
    if found.is_empty() {
        return Err(search.stuck.1.or(Some(main)));
    }
    Ok(found)
}

impl Search<'_> {
    fn own(&self, n: u32) -> &Part<'_> {
        &self.own[n as usize]
    }

    fn part(&self, n: u32) -> &Part<'_> {
        &self.parts[n as usize]
    }

    /// Finds a counterpart for every part that has none yet.
    fn go_on(&mut self, pairs: Pairs) -> Option<Pairs> {
        // The one with the fewest that would do is settled first.
        let open = self.block.iter().filter(|part| !pairs.parts.contains_key(part));
        let choices = open.map(|&part| (part, self.choices(part, &pairs)));
        let Some((part, others)) = choices.min_by_key(|(part, others)| (others.len(), *part)) else {
            return Some(pairs);
        };
        if others.is_empty() && (self.stuck.1.is_none() || pairs.parts.len() > self.stuck.0) {
            self.stuck = (pairs.parts.len(), Some(part));
        }
        for other in others {
            self.tries += 1;
            if self.tries > TRIES {
                return None;
            }
            let nets = self.joined(part, other, &pairs)?;
            let done = self.go_on(pairs.with(part, other, nets));
            if done.is_some() {
                return done;
            }
        }
        None
    }

    /// The parts that could stand for one of the block, the likeliest first.
    fn choices(&self, part: u32, pairs: &Pairs) -> Vec<u32> {
        let own = self.own(part);
        let nets = own.pins.values().filter_map(|net| pairs.nets.get(net));
        let nearest = nets.filter_map(|net| self.on_net.get(net)).min_by_key(|on| on.len());
        let fits = |other: &u32| self.joined(part, *other, pairs).is_some();
        match nearest {
            Some(on) => self.sorted(part, on.iter().copied().filter(fits).collect(), pairs),
            None => self.like(part, pairs).into_iter().filter(fits).collect(),
        }
    }

    /// All parts of the same kind that are not taken.
    fn like(&self, part: u32, pairs: &Pairs) -> Vec<u32> {
        let own = self.own(part);
        let all = (0..)
            .zip(&self.parts)
            .filter(|(n, other)| !self.taken.contains(n) && own.is_like(other));
        self.sorted(part, all.map(|(n, _)| n).collect(), pairs)
    }

    /// A part of the same symbol on the sheet that stands for the block's comes first, then those with the same value,
    /// and then the one whose number is as far from the block's as those of the parts settled before, as designers
    /// count one circuit after the other.
    fn sorted(&self, part: u32, mut all: Vec<u32>, pairs: &Pairs) -> Vec<u32> {
        let own = self.own(part);
        let main = self.block[0];
        let expected = pairs.parts.get(&main).map(|&twin| self.moved_path(part, main, twin));
        let number = self.expected_number(part, pairs);
        all.sort_by_key(|&n| {
            let other = self.part(n);
            let same = expected
                .as_ref()
                .map_or(other.path.last() == own.path.last(), |path| *path == other.path);
            (
                Reverse(same),
                other.value != own.value,
                number.map(|number| (i64::from(other.number) - number).abs()),
                other.number,
                n,
            )
        });
        all
    }

    /// The number that a counterpart would have if it were counted on from the nearest part with the same letters.
    fn expected_number(&self, part: u32, pairs: &Pairs) -> Option<i64> {
        let own = self.own(part);
        let settled = pairs.parts.iter().map(|(&of, &twin)| (self.own(of), self.part(twin)));
        let alike = settled.filter(|(of, twin)| of.letters == own.letters && twin.letters == own.letters);
        let (of, twin) = alike.min_by_key(|(of, _)| (of.number.abs_diff(own.number), of.number))?;
        Some(i64::from(own.number) + i64::from(twin.number) - i64::from(of.number))
    }

    /// The path of a part with the sheets that differ between two others swapped.
    fn moved_path(&self, part: u32, from: u32, to: u32) -> Vec<&str> {
        let (from, to) = (&self.own(from).path, &self.part(to).path);
        let is_swap = from.len() == to.len();
        let path = self.own(part).path.iter().enumerate();
        path.map(|(n, step)| match from.get(n) {
            Some(own) if is_swap && own == step => to[n],
            _ => step,
        })
        .collect()
    }

    /// The nets that would stand for each other if one part stood for another. `None` when they are not joined alike.
    fn joined(&self, part: u32, other: u32, pairs: &Pairs) -> Option<Vec<(NetId, NetId)>> {
        let (own, twin) = (self.own(part), self.part(other));
        if self.taken.contains(&other) || pairs.taken.contains(&other) || !own.is_like(twin) {
            return None;
        }
        let mut new: Vec<(NetId, NetId)> = Vec::new();
        // A pad that is joined to nothing in the block can be joined to anything.
        let pins = own.pins.values().zip(twin.pins.values());
        for (&net, &to) in pins.filter(|(net, _)| self.joins.contains(net)) {
            let known = pairs
                .nets
                .get(&net)
                .copied()
                .or(find(&new, |pair| pair.0 == net).map(|pair| pair.1));
            let back = pairs
                .back
                .get(&to)
                .copied()
                .or(find(&new, |pair| pair.1 == to).map(|pair| pair.0));
            match (known, back) {
                _ if to == NetId::NONE => return None,
                (None, None) => new.push((net, to)),
                (known, back) if known == Some(to) && back == Some(net) => {}
                _ => return None,
            }
        }
        Some(new)
    }
}

fn find(pairs: &[(NetId, NetId)], is_one: impl Fn(&(NetId, NetId)) -> bool) -> Option<(NetId, NetId)> {
    pairs.iter().copied().find(is_one)
}

impl Pairs {
    fn with(&self, part: u32, other: u32, nets: Vec<(NetId, NetId)>) -> Self {
        let mut all = self.clone();
        all.parts.insert(part, other);
        all.taken.insert(other);
        all.back.extend(nets.iter().map(|&(net, to)| (to, net)));
        all.nets.extend(nets);
        all
    }
}
