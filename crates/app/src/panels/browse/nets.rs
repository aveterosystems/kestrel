//! The nets of a design in groups: supplies, pairs, the buses their names make, the rest, and those nobody named.

use std::collections::{HashMap, HashSet};

use ecad_connect::Signal;
use ecad_model::NetId;
use ecad_nets::bundles;
use ecad_rules::Pair;

use crate::{
    design::{
        Design,
        connections::Connections,
        names::{by_name, is_named},
    },
    panels::browse::groups::{Entry, Group, Of, TO_ROUTE},
};

/// What is known of the nets besides their names.
pub(super) struct Known<'a> {
    /// The nets that supply something, and the grounds.
    pub supplies: HashSet<NetId>,
    /// The pair each net is one half of, by net number.
    pub pairs: &'a [Option<Pair>],
    /// Nets joined by parts in series.
    pub signals: &'a [Signal],
}

/// Every net once, in the groups of the panel. The names within a group leave out what the group is called.
pub(super) fn net_groups(design: &Design, known: &Known) -> Vec<Group> {
    let name = |net: NetId| design.board.nets.get(net.0 as usize).map_or("", |n| &*n.name);
    let mut left: Vec<NetId> = design.facts.net_list.clone();
    let plain = |net: NetId| entry(design, net, design.net_marked(net));
    let mut groups = vec![];

    let power = take(&mut left, |net| known.supplies.contains(&net));
    groups.push(Group::new(
        "power",
        "Power",
        Of::Nets,
        power.into_iter().map(plain).collect(),
    ));

    let pair = |net: NetId| known.pairs.get(net.0 as usize)?.as_ref();
    // Both halves have to be there, or half a pair would stand alone.
    let listed: HashSet<NetId> = left.iter().copied().collect();
    let halves = take(&mut left, |net| pair(net).is_some_and(|p| listed.contains(&p.other)));
    let positive = halves
        .into_iter()
        .filter(|&net| pair(net).is_some_and(|p| p.is_positive));
    let both = positive
        .flat_map(|net| [Some(net), pair(net).map(|p| p.other)])
        .flatten();
    groups.push(Group {
        each: 2,
        ..Group::new("pairs", "Pairs", Of::Nets, both.map(plain).collect())
    });

    let names: Vec<&str> = left.iter().map(|&net| name(net)).collect();
    let mut buses = bundles(&names);
    buses.sort_by(|a, b| by_name(&a.name, &b.name));
    let mut bundled = HashSet::new();
    for bus in buses {
        let members = bus.members.into_iter().map(|(at, short)| {
            bundled.insert(left[at]);
            entry(design, left[at], short)
        });
        let entries = members.collect();
        groups.push(Group::new(format!("bus {}", bus.name), bus.name, Of::Nets, entries));
    }
    left.retain(|net| !bundled.contains(net));

    // Taken out before the series parts, so that all that still need a name are found in one place.
    let nameless = take(&mut left, |net| !is_named(name(net)));
    let series = in_series(design, known.signals, &mut left);
    groups.push(Group::new("series", "Through series parts", Of::Nets, series));

    let rest = left.into_iter().map(plain).collect();
    groups.push(Group::new("rest", "Other nets", Of::Nets, rest));
    let nameless = nameless.into_iter().map(plain).collect();
    groups.push(Group::new("nameless", "Without a name", Of::Nets, nameless));

    groups.retain(|group| !group.entries.is_empty());
    for group in &mut groups {
        tell_apart(design, group);
        say_classes(design, group);
    }
    groups
}

/// The nets with connections left to route, those of a higher priority first. `None` when all is routed, or that is not known yet.
pub(super) fn to_route(design: &Design, connections: Option<&Connections>) -> Option<Group> {
    let connections = connections.filter(|c| c.missing > 0)?;
    let nets = connections.state.nets_to_route(design.facts.net_list.iter().copied());
    let entries = nets.into_iter().map(|net| entry(design, net, design.net_marked(net)));
    let mut group = Group::new(TO_ROUTE, "To route", Of::Nets, entries.collect());
    tell_apart(design, &mut group);
    say_priorities(design, &mut group);
    (!group.entries.is_empty()).then_some(group)
}

/// Takes out what fits, in order.
fn take(from: &mut Vec<NetId>, fits: impl Fn(NetId) -> bool) -> Vec<NetId> {
    let (taken, left) = from.iter().partition(|net| fits(**net));
    *from = left;
    taken
}

fn entry(design: &Design, net: NetId, name: String) -> Entry {
    Entry {
        id: net.0,
        name,
        whole: design.net_marked(net),
        ..Default::default()
    }
}

/// The nets left that parts in series join to others, each signal together, with those of the parts that
/// each is on.
fn in_series(design: &Design, signals: &[Signal], left: &mut Vec<NetId>) -> Vec<Entry> {
    let mut out = vec![];
    let waiting: HashSet<NetId> = left.iter().copied().collect();
    for signal in signals {
        for &net in signal.nets.iter().filter(|net| waiting.contains(net)) {
            let parts = signal.parts.iter().map(|&part| &design.board.footprints[part]);
            let parts = parts.filter(|part| part.pads.iter().any(|pad| pad.net == net));
            let parts: Vec<&str> = parts.map(|part| part.reference()).collect();
            out.push(Entry {
                about: parts.join(", "),
                ..entry(design, net, design.net_marked(net))
            });
        }
    }
    let taken: HashSet<u32> = out.iter().map(|e| e.id).collect();
    left.retain(|net| !taken.contains(&net.0));
    out
}

/// Says the sheet of nets that share a name with another in the group.
fn tell_apart(design: &Design, group: &mut Group) {
    let mut uses: HashMap<String, usize> = HashMap::new();
    for entry in &group.entries {
        *uses.entry(entry.name.clone()).or_default() += 1;
    }
    for entry in group.entries.iter_mut().filter(|entry| uses[&entry.name] > 1) {
        let name = design.board.nets.get(entry.id as usize).map_or("", |n| &*n.name);
        let sheet = name
            .rsplit_once('/')
            .map_or("", |(path, _)| path)
            .trim_start_matches('/');
        add_about(entry, &ecad_text::unescape(sheet));
    }
}

/// Says the class of the nets whose class sets them apart from others in the group.
fn say_classes(design: &Design, group: &mut Group) {
    let class = |entry: &Entry| design.board.nets.get(entry.id as usize).map_or(0, |net| net.class);
    let first = group.entries.first().map(class);
    if group.entries.iter().all(|entry| Some(class(entry)) == first) {
        return;
    }
    for entry in &mut group.entries {
        let name = design.class_name(NetId(entry.id));
        if name != "Default" {
            add_about(entry, &name);
        }
    }
}

/// Says why the first ones are first.
fn say_priorities(design: &Design, group: &mut Group) {
    for entry in &mut group.entries {
        let priority = design.board.routing_of(NetId(entry.id)).map_or(0, |own| own.priority);
        if priority > 0 {
            add_about(entry, &format!("priority {priority}"));
        }
    }
}

fn add_about(entry: &mut Entry, words: &str) {
    if !entry.about.is_empty() && !words.is_empty() {
        entry.about += ", ";
    }
    entry.about += words;
}
