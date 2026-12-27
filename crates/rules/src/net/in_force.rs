//! What counts for a net, and who says so.
//!
//! It is asked for copper of the net that is far away from everything, so rules about places have no say. Those that
//! decide for copper there is are listed by [`Rules::exceptions`].

use std::collections::BTreeSet;
use std::sync::Arc;

use ecad_model::*;

use super::blocks::What;
use super::{NetRange, NetRules};
use crate::{Constraint, Item, Reason, Rules};

/// Farther from the origin than any board reaches.
const FAR: Point = Point {
    x: 100_000 * MM,
    y: 100_000 * MM,
};

/// Who decides a figure for a net.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    /// The net itself, with one of its [`NetRules`].
    Net,
    /// Its class.
    Class(Arc<str>),
    /// The limits in the board setup.
    Board,
    /// Another rule of the project, by its name.
    Rule(Arc<str>),
    /// The copper area that a pad joins.
    Area,
}

/// A figure that counts for a net, each part with who decides it. `None` where nobody asks for anything.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InForce {
    pub min: Option<(Nm, Origin)>,
    pub usual: Option<(Nm, Origin)>,
    pub max: Option<(Nm, Origin)>,
}

impl InForce {
    /// What new copper gets.
    pub fn new_copper(&self) -> Option<Nm> {
        let usual = self.usual.as_ref().or(self.min.as_ref())?.0;
        Some(self.range().clamp(usual))
    }

    pub(super) fn range(&self) -> NetRange {
        let figure = |of: &Option<(Nm, Origin)>| of.as_ref().map(|(figure, _)| *figure);
        NetRange {
            min: figure(&self.min),
            usual: figure(&self.usual),
            max: figure(&self.max),
        }
    }
}

impl NetRange {
    fn clamp(&self, figure: Nm) -> Nm {
        let figure = figure.min(self.max.unwrap_or(Nm::MAX));
        figure.max(self.min.unwrap_or(0))
    }
}

/// Copper of a net that is nowhere near anything.
pub(super) struct Sample {
    pub track: Track,
    via: Via,
    footprint: Footprint,
    pad: Pad,
}

impl Sample {
    pub fn new(net: NetId, layer: LayerId, board: &Board) -> Self {
        let copper: LayerSet = board.copper().collect();
        let ends = (board.copper().next(), board.copper().last());
        Self {
            track: Track {
                shape: TrackShape::Line { start: FAR, end: FAR },
                width: 0,
                layer,
                net,
                locked: false,
                src: None,
            },
            via: Via {
                at: FAR,
                span: (ends.0.unwrap_or_default(), ends.1.unwrap_or_default()),
                pads: copper,
                net,
                ..Via::default()
            },
            footprint: Footprint {
                place: Placement { at: FAR, angle: 0.0 },
                ..Footprint::default()
            },
            pad: Pad {
                layers: copper,
                net,
                ..Pad::default()
            },
        }
    }
}

impl Rules {
    /// Whether the net is half of a pair with a gap of its own, from its class, a rule or a tuning profile. Its width is
    /// for the impedance then and not for the current. Names such as V+ and V− alone don't make a pair.
    pub fn is_side_by_side(&self, net: NetId) -> bool {
        if self.pair(net).is_none() {
            return false;
        }
        let gap = self.in_force(net, Constraint::PairGap, None).usual;
        let by_class = gap.is_some_and(|(_, origin)| match origin {
            Origin::Class(name) => &*name != "Default",
            Origin::Rule(_) | Origin::Net => true,
            Origin::Board | Origin::Area => false,
        });
        let mut copper = self.board().copper();
        by_class || copper.any(|layer| self.profile_sizes(net, layer).is_some_and(|(_, gap)| gap.is_some()))
    }

    /// What counts for a net on a layer: for its track width, via diameter, via hole, clearance, length, via count, or
    /// the gap and width of the spokes on its pads. Without a layer, one that has its tracks.
    pub fn in_force(&self, net: NetId, constraint: Constraint, layer: Option<LayerId>) -> InForce {
        let layer = layer.or_else(|| self.layers_for(net).iter().next()).unwrap_or_default();
        let sample = Sample::new(net, layer, self.board());
        let (item, other) = match constraint {
            Constraint::ViaDiameter | Constraint::HoleSize => (Item::Via(&sample.via), None),
            Constraint::SpokeGap | Constraint::SpokeWidth => {
                let pad = Item::Pad(&sample.footprint, &sample.pad);
                (pad, self.area_of(net).map(|zone| Item::Zone(zone, None)))
            }
            _ => (Item::Track(&sample.track), None),
        };
        let found = self.parts(constraint, item, other, layer);
        let own = self.own_rules(net);
        let [min, usual, max] = found.map(|part| part.map(|(figure, reason)| (figure, self.origin(reason, &own))));
        InForce { min, usual, max }
    }

    /// How the pads of a net join its copper areas, unless a pad or part has its own setting. `None` when it has no
    /// area and nobody says.
    pub fn join_in_force(&self, net: NetId) -> Option<(PadJoin, Origin)> {
        let Some(zone) = self.area_of(net) else {
            return Some((self.net_rules(net).join?, Origin::Net));
        };
        let layer = zone.layers.iter().next()?;
        let sample = Sample::new(net, layer, self.board());
        let (join, reason) = self.join(&sample.footprint, &sample.pad, zone, layer);
        Some((join, self.origin(reason, &self.own_rules(net))))
    }

    /// The first copper area of a net.
    fn area_of(&self, net: NetId) -> Option<&Zone> {
        let mut zones = self.board().zones.iter().map(|zone| &**zone);
        zones.find(|zone| zone.net == net && zone.keepout.is_none() && !zone.teardrop)
    }

    /// Who keeps the tracks of a net off a layer. `None` when they may be there.
    pub fn layer_off(&self, net: NetId, layer: LayerId) -> Option<Origin> {
        let reason = self.reason_off(net, layer)?;
        Some(self.origin(reason, &self.own_rules(net)))
    }

    fn reason_off(&self, net: NetId, layer: LayerId) -> Option<Reason> {
        let sample = Sample::new(net, layer, self.board());
        self.forbidden(Item::Track(&sample.track)).map(|answer| answer.reason)
    }

    /// The copper layers that the tracks of a net may be on.
    pub fn layers_for(&self, net: NetId) -> LayerSet {
        let copper = self.board().copper();
        if !self.has_custom(Constraint::Disallow) {
            return copper.collect();
        }
        copper.filter(|&layer| self.reason_off(net, layer).is_none()).collect()
    }

    /// The other rules of the project that decide the width of some tracks of a net or the size of some of its vias,
    /// although the net asks for its own.
    pub fn exceptions(&self, net: NetId) -> Vec<Arc<str>> {
        use Constraint::{HoleSize, TrackWidth, ViaDiameter};
        let (settings, own) = (self.net_rules(net), self.own_rules(net));
        let has = |constraint| settings.asks_for(constraint);
        let board = self.board();
        let tracks = board.tracks.iter().filter(|t| t.net == net && has(TrackWidth));
        let tracks = tracks.map(|t| (TrackWidth, Item::Track(t), t.layer));
        let vias = board.vias.iter().filter(|v| v.net == net);
        let vias = vias.flat_map(|v| [ViaDiameter, HoleSize].map(|asked| (asked, Item::Via(v), v.span.0)));
        let mut names = BTreeSet::new();
        for (constraint, item, layer) in tracks.chain(vias.filter(|(asked, ..)| has(*asked))) {
            let found = self.parts(constraint, item, None, layer).into_iter().flatten();
            names.extend(found.filter_map(|(_, reason)| match self.origin(reason, &own) {
                Origin::Rule(name) => Some(name),
                _ => None,
            }));
        }
        names.into_iter().collect()
    }

    /// Which rules of the file are settings of a net, by their number.
    fn own_rules(&self, net: NetId) -> Vec<bool> {
        let name = self.facts.net_name(net);
        let rules = self
            .blocks()
            .iter()
            .filter(|block| !matches!(block.what, What::Version));
        rules.map(|block| block.of(name).is_some()).collect()
    }

    fn origin(&self, reason: Reason, own: &[bool]) -> Origin {
        match reason {
            Reason::Rule(n) if own.get(n as usize) == Some(&true) => Origin::Net,
            Reason::Rule(n) => Origin::Rule(self.custom.get(n as usize).map_or("".into(), |rule| rule.name.clone())),
            // The first part is the class itself, and after it comes the default one where it leaves something open.
            Reason::Class(class, _) => {
                let parts = self.facts.class_parts(class).first();
                Origin::Class(parts.cloned().unwrap_or_else(|| "Default".into()))
            }
            Reason::Zone | Reason::Keepout(_) => Origin::Area,
            Reason::Nothing | Reason::Board | Reason::Pad | Reason::Footprint | Reason::NetTie => Origin::Board,
        }
    }
}

impl NetRules {
    /// Whether a net has a figure of its own for this.
    pub fn asks_for(&self, constraint: Constraint) -> bool {
        !self.range(constraint).is_empty()
    }
}
