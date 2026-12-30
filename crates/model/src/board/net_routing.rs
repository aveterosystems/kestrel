//! How the tracks of one net are to run. KiCad's files have no place for any of it.

use std::sync::Arc;

use crate::{Board, Nm};

/// What a net asks for by its name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NetRouting {
    /// Whether a new track leaves the old way between the same two ends where it is.
    pub keeps_loops: bool,
    pub topology: Topology,
    /// 0 to 100. Nets with more come first where nets left to route are listed.
    pub priority: u8,
    pub neck: Option<NeckDown>,
    /// Whether its connections to route are left out of the drawing. They still count as not routed.
    pub hides_ratsnest: bool,
}

/// The order in which the pads of a net are to be joined.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Topology {
    /// Whatever is shortest.
    #[default]
    Shortest,
    /// One pad after the other, from this one.
    DaisyChain(PadName),
    /// This one with each of the others.
    Star(PadName),
}

/// A pad, by what stays the same when the board is saved or renumbered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PadName {
    /// The uuid of its footprint.
    pub footprint: Arc<str>,
    pub number: Arc<str>,
}

/// The narrower track that may lead away from a pad.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NeckDown {
    pub width: Nm,
    /// How far it may run from the edge of the pad. [`Nm::MAX`] for a track that may be as narrow anywhere.
    pub longest: Nm,
}

impl Topology {
    /// The pad that it starts from.
    pub fn start(&self) -> Option<&PadName> {
        match self {
            Self::Shortest => None,
            Self::DaisyChain(pad) | Self::Star(pad) => Some(pad),
        }
    }
}

impl Board {
    /// The nets that may have narrower tracks at their pads.
    pub fn necks(&self) -> impl Iterator<Item = (&Arc<str>, &NeckDown)> {
        self.net_routing
            .iter()
            .filter_map(|(net, routing)| Some((net, routing.neck.as_ref()?)))
    }

    /// The places in their lists of a footprint and its first pad of that name on a net.
    pub fn pad_named(&self, name: &PadName, net: crate::NetId) -> Option<(usize, usize)> {
        let footprint = self.footprints.iter().position(|f| f.uuid == name.footprint)?;
        let mut pads = self.footprints[footprint].pads.iter();
        let pad = pads.position(|pad| pad.number == name.number && pad.net == net)?;
        Some((footprint, pad))
    }

    /// The neck-down that a net may have.
    pub fn neck_of(&self, net: crate::NetId) -> Option<&NeckDown> {
        self.routing_of(net)?.neck.as_ref()
    }

    /// What a net asks of its tracks, if it asks for anything.
    pub fn routing_of(&self, net: crate::NetId) -> Option<&NetRouting> {
        self.net_routing.get(&self.nets.get(net.0 as usize)?.name)
    }
}
