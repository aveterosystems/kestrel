//! Which pin goes to which side of the body, and in which order: KLC S4.2.

use ecad_model::PinKind;

use super::{
    Side,
    drawing::extra_steps,
    kind::{by_name, is_ground},
    pin::Known,
};

/// A side with this many pins of one name and a number is a bus of its own, with room round it.
const BUS: usize = 3;

/// The pins of one unit by side. `None` is a gap between two groups.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Sides {
    pub left: Vec<Option<Known>>,
    pub right: Vec<Option<Known>>,
    pub top: Vec<Known>,
    pub bottom: Vec<Known>,
    /// Those that join nothing.
    pub absent: Vec<Known>,
}

impl Sides {
    pub fn new(pins: Vec<Known>) -> Self {
        let gives_power = pins.iter().any(|pin| pin.kind == PinKind::PowerOut);
        let groups: Vec<(String, Option<Side>)> = groups(&pins);
        let mut sides = Self::default();
        let (mut left, mut right, mut either) = (vec![], vec![], vec![]);
        for pin in pins {
            let own = pin.side.or_else(|| match pin.kind {
                PinKind::PowerIn | PinKind::Passive if is_ground(&pin.name) || is_under_body(&pin.name) => {
                    Some(Side::Bottom)
                }
                PinKind::PowerIn if gives_power => Some(Side::Left),
                PinKind::PowerIn => Some(Side::Top),
                PinKind::PowerOut => Some(Side::Right),
                kind => match groups.iter().find(|(group, _)| *group == pin.group) {
                    Some((_, side)) => *side,
                    None => by_kind(kind).or_else(|| by_kind(by_name(&pin.name)?)),
                },
            });
            match own {
                None if pin.kind == PinKind::NoConnect => sides.absent.push(pin),
                Some(Side::Left) => left.push(pin),
                Some(Side::Right) => right.push(pin),
                Some(Side::Top) => sides.top.push(pin),
                Some(Side::Bottom) => sides.bottom.push(pin),
                None => either.push(pin),
            }
        }
        share(either, &mut left, &mut right);
        (sides.left, sides.right) = (roomy(in_order(left)), roomy(in_order(right)));
        sides
    }
}

/// Whether a name is that of the pad under the body.
fn is_under_body(name: &str) -> bool {
    matches!(name, "EP" | "PAD" | "EPAD")
}

fn by_kind(kind: PinKind) -> Option<Side> {
    match kind {
        PinKind::Input => Some(Side::Left),
        PinKind::Output | PinKind::TriState | PinKind::OpenCollector | PinKind::OpenEmitter => Some(Side::Right),
        _ => None,
    }
}

/// The side of each group that was named: that of most of its inputs and outputs, so that it stays together.
fn groups(pins: &[Known]) -> Vec<(String, Option<Side>)> {
    let mut found: Vec<(String, Option<Side>)> = vec![];
    for pin in pins.iter().filter(|pin| !pin.group.is_empty()) {
        if found.iter().any(|(group, _)| *group == pin.group) {
            continue;
        }
        let toward = |side: Side| {
            let of = pins.iter().filter(|other| other.group == pin.group);
            of.filter(|other| by_kind(other.kind) == Some(side)).count()
        };
        let side = match toward(Side::Left).cmp(&toward(Side::Right)) {
            std::cmp::Ordering::Greater => Some(Side::Left),
            std::cmp::Ordering::Less => Some(Side::Right),
            std::cmp::Ordering::Equal => None,
        };
        found.push((pin.group.clone(), side));
    }
    found
}

/// Puts what can go to either side on the shorter one, without taking groups and buses apart.
fn share(either: Vec<Known>, left: &mut Vec<Known>, right: &mut Vec<Known>) {
    let mut bunches: Vec<(String, Vec<Known>)> = vec![];
    for pin in either {
        let key = match pin.group.is_empty() {
            true => stem(&pin.name).to_owned(),
            false => format!("group {}", pin.group),
        };
        match bunches.iter_mut().find(|(other, _)| *other == key) {
            Some((_, pins)) => pins.push(pin),
            None => bunches.push((key, vec![pin])),
        }
    }
    for (_, pins) in bunches {
        match left.len() <= right.len() {
            true => left.extend(pins),
            false => right.extend(pins),
        }
    }
}

/// Single pins first, then each group and bus with a gap before it. Buses count up from the top.
fn in_order(pins: Vec<Known>) -> Vec<Option<Known>> {
    let count = |stem_of: &Known| {
        let alike = pins
            .iter()
            .filter(|pin| pin.group.is_empty() && stem(&pin.name) == stem(&stem_of.name));
        alike.count()
    };
    let mut bunches: Vec<(String, Vec<Known>)> = vec![(String::new(), vec![])];
    for pin in &pins {
        let key = match () {
            () if !pin.group.is_empty() => format!("group {}", pin.group),
            () if index(&pin.name).is_some() && count(pin) >= BUS => format!("bus {}", stem(&pin.name)),
            () => String::new(),
        };
        match bunches.iter_mut().find(|(other, _)| *other == key) {
            Some((_, pins)) => pins.push(pin.clone()),
            None => bunches.push((key, vec![pin.clone()])),
        }
    }
    let mut out: Vec<Option<Known>> = vec![];
    for (_, mut pins) in bunches.into_iter().filter(|(_, pins)| !pins.is_empty()) {
        let stems: Vec<String> = pins.iter().map(|pin| stem(&pin.name).to_owned()).collect();
        let first = |pin: &Known| stems.iter().position(|other| other == stem(&pin.name));
        pins.sort_by_cached_key(|pin| (first(pin), index(&pin.name)));
        if !out.is_empty() {
            out.push(None);
        }
        out.extend(pins.into_iter().map(Some));
    }
    out
}

/// With free rows above a pin that has several numbers, which stand one over the other there.
fn roomy(slots: Vec<Option<Known>>) -> Vec<Option<Known>> {
    let above = |slot: &Option<Known>| slot.as_ref().map_or(0, extra_steps);
    let with_room = |slot| std::iter::repeat_n(None, above(&slot)).chain([slot]);
    slots.into_iter().flat_map(with_room).collect()
}

/// The name of a bus: that of the pin without the number at its end. `D7`, `D[7]` and `~{D7}` are all in `D`.
fn stem(name: &str) -> &str {
    let name = name.trim_start_matches("~{").trim_end_matches(['}', ']', ')', '>']);
    let stem = name.trim_end_matches(|c: char| c.is_ascii_digit());
    stem.trim_end_matches(['[', '(', '<'])
}

fn index(name: &str) -> Option<u32> {
    let name = name.trim_end_matches(['}', ']', ')', '>']);
    name[name.trim_end_matches(|c: char| c.is_ascii_digit()).len()..]
        .parse()
        .ok()
}
