//! Which nets the copper of a net tie may touch: those of the pads it is there to join.
//!
//! Ported from `FOOTPRINT::BuildNetTieCache` in KiCad's `pcbnew/footprint.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::collections::HashMap;

use ecad_model::{Board, Footprint, NetId, Pad};

use crate::shape::{self, Outline};
use crate::{Item, item};

#[derive(Debug)]
pub(super) struct Ties(HashMap<usize, Vec<NetId>>);

fn address<T>(of: &T) -> usize {
    std::ptr::from_ref(of) as usize
}

impl Ties {
    pub fn new(f: &Footprint, board: &Board) -> Self {
        let mut nets: HashMap<usize, Vec<NetId>> = HashMap::new();
        let copper: Vec<_> = f.shapes.iter().filter(|s| item::is_copper(board, s.layer)).collect();
        for group in &f.net_ties {
            let pads: Vec<&Pad> = f.pads.iter().filter(|p| group.contains(&p.number)).collect();
            if pads.len() < 2 {
                continue;
            }
            let joined: Vec<NetId> = pads.iter().map(|p| p.net).collect();
            for pad in &pads {
                nets.entry(address(*pad)).or_default().extend(&joined);
                for shape in &copper {
                    let pad = Outline::new(shape::pad(&pad.on(shape.layer), &f.place, 0));
                    if pad.touches(&Outline::new(shape::drawing(shape, &f.place))) {
                        nets.entry(address(*shape)).or_default().extend(&joined);
                    }
                }
            }
        }
        Self(nets)
    }

    pub fn allows(&self, item: Item, net: NetId) -> bool {
        let place = match item {
            Item::Pad(_, p) | Item::PadHole(_, p) => address(p),
            Item::Shape(s, _) => address(s),
            _ => return false,
        };
        self.0.get(&place).is_some_and(|nets| nets.contains(&net))
    }
}
