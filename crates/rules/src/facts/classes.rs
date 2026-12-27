//! What each net class asks for once the classes it is made of are put together.

use std::sync::Arc;

use ecad_model::{Board, DesignSettings, MicroViaClass, NetClass, Nm};

/// A value and the class that gave it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Given {
    pub value: Nm,
    pub by: u32,
}

#[derive(Clone, Debug)]
pub(crate) struct ClassFacts {
    /// The classes it is made of, joined by commas.
    pub name: Arc<str>,
    pub parts: Vec<Arc<str>>,
    pub clearance: Given,
    pub track_width: Given,
    pub via_size: Given,
    pub via_drill: Given,
    pub micro_via_size: Given,
    pub micro_via_drill: Given,
    pub pair_width: Given,
    pub pair_gap: Given,
}

/// A class with its place in the board's list.
type Part<'a> = (u32, &'a NetClass, MicroViaClass);

pub(super) fn all(board: &Board, settings: &DesignSettings) -> Vec<ClassFacts> {
    let unnamed = NetClass {
        name: "Default".into(),
        ..Default::default()
    };
    let classes = match &board.classes[..] {
        [] => std::slice::from_ref(&unnamed),
        some => some,
    };
    let part = |n: usize| {
        let class = &classes[n];
        let micro = settings.micro_vias.get(&class.name).cloned().unwrap_or_default();
        (n as u32, class, micro)
    };
    let resolved = |n: usize| {
        let parts = parts_of(classes, n).into_iter().map(part).collect::<Vec<_>>();
        resolve(&parts, &part(0))
    };
    (0..classes.len()).map(resolved).collect()
}

/// A net in several classes has one named after all of them, as `Fast, Slow`.
fn parts_of(classes: &[NetClass], n: usize) -> Vec<usize> {
    let find = |name: &str| classes.iter().position(|c| &*c.name == name);
    let parts: Option<Vec<usize>> = classes[n].name.split(", ").map(find).collect();
    parts.unwrap_or_else(|| vec![n])
}

/// What a default class that says nothing asks for, by the values of KiCad's `common/netclass.cpp`.
pub fn usual_class() -> NetClass {
    NetClass {
        name: "".into(),
        clearance: Some(200_000),
        track_width: Some(200_000),
        via_size: Some(600_000),
        via_drill: Some(300_000),
        pair_width: Some(200_000),
        pair_gap: Some(250_000),
    }
}

fn resolve(parts: &[Part], default: &Part) -> ClassFacts {
    // Ported from `NET_SETTINGS::makeEffectiveNetclass` and `addMissingDefaults` in KiCad's
    // `common/project/net_settings.cpp`. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
    // GPL-3.0-or-later.
    let needs_default = std::cell::Cell::new(false);
    let usual = usual_class();
    let given = |of: fn(&Part) -> Option<Nm>, usual: Option<Nm>| {
        let own = parts.iter().find_map(|p| Some(Given { value: of(p)?, by: p.0 }));
        own.unwrap_or_else(|| {
            needs_default.set(true);
            Given {
                value: of(default).or(usual).unwrap_or(0),
                by: default.0,
            }
        })
    };
    let mut facts = ClassFacts {
        name: "".into(),
        parts: parts.iter().map(|p| p.1.name.clone()).collect(),
        clearance: given(|p| p.1.clearance, usual.clearance),
        track_width: given(|p| p.1.track_width, usual.track_width),
        via_size: given(|p| p.1.via_size, usual.via_size),
        via_drill: given(|p| p.1.via_drill, usual.via_drill),
        micro_via_size: given(|p| p.2.size, Some(300_000)),
        micro_via_drill: given(|p| p.2.drill, Some(100_000)),
        pair_width: given(|p| p.1.pair_width, usual.pair_width),
        pair_gap: given(|p| p.1.pair_gap, usual.pair_gap),
    };
    if needs_default.get() && !parts.iter().any(|p| p.0 == default.0) {
        facts.parts.push(default.1.name.clone());
    }
    facts.name = facts.parts.join(",").into();
    facts
}
