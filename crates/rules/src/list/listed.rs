//! Every rule of a board, the strongest first.

use std::sync::Arc;

use ecad_model::{LayerSet, Nm};

use crate::custom::{CustomRule, Demand, Kinds};
use crate::engine::kinds_in;
use crate::net::What;
use crate::{ClassPart, Constraint, Item, ItemId, NetRange, Reason, Rules};

/// One rule, whoever has it.
#[derive(Clone, Debug, PartialEq)]
pub struct Listed {
    /// What the engine calls it. Numbers of the project's own rules change with the file.
    pub from: Reason,
    pub kind: RuleKind,
    pub name: Arc<str>,
    pub asks: Vec<Asked>,
    /// What it forbids, in words such as `tracks`.
    pub forbids: Vec<&'static str>,
    /// The condition of one of the project's own, as written.
    pub condition: Option<Arc<str>>,
    /// `None` is all of them.
    pub layers: Option<LayerSet>,
    /// Whether it can be put before the rule above it, and after the one below.
    pub can_rise: bool,
    pub can_sink: bool,
}

/// Whose rule it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleKind {
    /// A rule area on the board.
    Area,
    /// One of the project's own, from its rule file.
    Custom,
    /// The same, when it is a setting of one net.
    Net,
    Class,
    /// The limits of the whole board.
    Board,
}

/// A figure that a rule asks for. What its numbers are is said with each [`Constraint`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    pub constraint: Constraint,
    pub range: NetRange,
    /// For lengths and skews: the numbers are attoseconds.
    pub in_time: bool,
}

impl Asked {
    fn new(constraint: Constraint, range: NetRange) -> Self {
        Self {
            constraint,
            range,
            in_time: false,
        }
    }

    fn least(constraint: Constraint, min: Nm) -> Self {
        let min = Some(min);
        Self::new(
            constraint,
            NetRange {
                min,
                ..NetRange::default()
            },
        )
    }

    fn usual(constraint: Constraint, usual: Option<Nm>) -> Option<Self> {
        let range = NetRange {
            usual: Some(usual?),
            ..NetRange::default()
        };
        Some(Self::new(constraint, range))
    }

    fn of(demand: &Demand) -> Option<Self> {
        let range = NetRange {
            min: demand.min,
            usual: demand.opt,
            max: demand.max,
        };
        (!range.is_empty()).then_some(Self {
            constraint: demand.constraint,
            range,
            in_time: demand.in_time,
        })
    }
}

impl Rules {
    /// Every rule of the board, the strongest first: rule areas, the project's own from the last in the file to the
    /// first, net classes with the usual one last, and the limits of the board. None of the project's own while its
    /// file has a mistake.
    pub fn listed(&self) -> Vec<Listed> {
        let mut all = self.listed_areas();
        all.extend(self.listed_custom());
        all.extend(self.listed_classes());
        all.push(self.listed_limits());
        all
    }

    fn listed_areas(&self) -> Vec<Listed> {
        let areas = ItemId::all(self.board()).filter_map(|id| match id.find(self.board())? {
            Item::Zone(zone, footprint) => Some((id, zone, footprint, zone.keepout?)),
            _ => None,
        });
        let listed = areas.map(|(id, zone, footprint, keepout)| {
            let own = zone.name.as_deref().filter(|name| !name.is_empty());
            let name = own.unwrap_or("Rule area").to_owned();
            let of = footprint.map(|f| format!(" of {}", f.reference())).unwrap_or_default();
            Listed {
                forbids: kinds_in(&keepout).words(),
                layers: Some(zone.layers),
                ..Listed::new(Reason::Keepout(id), RuleKind::Area, &(name + &of))
            }
        });
        listed.collect()
    }

    fn listed_custom(&self) -> Vec<Listed> {
        let blocks: Vec<_> = self.own_blocks().collect();
        let last = self.custom.len().saturating_sub(1);
        let listed = self.custom.iter().enumerate().rev().map(|(n, rule)| {
            let net = blocks.get(n).and_then(|block| match &block.what {
                What::Net(net) => Some(net.net.as_str()),
                _ => None,
            });
            let kind = if net.is_some() { RuleKind::Net } else { RuleKind::Custom };
            Listed {
                asks: rule.demands.iter().filter_map(Asked::of).collect(),
                forbids: forbidden_by(rule),
                condition: rule.condition.as_ref().map(|condition| condition.source.clone()),
                layers: rule.layers,
                can_rise: n < last,
                can_sink: n > 0,
                ..Listed::new(Reason::Rule(n as u32), kind, &rule.name)
            }
        });
        listed.collect()
    }

    fn listed_classes(&self) -> Vec<Listed> {
        let classes = &self.board().classes;
        let is_whole = |n: &usize| self.facts.is_class_whole(*n as u32);
        let order = (1..classes.len()).chain((!classes.is_empty()).then_some(0));
        let listed = order.filter(is_whole).map(|n| {
            let class = &classes[n];
            let clearance = class.clearance.map(|min| Asked::least(Constraint::Clearance, min));
            let others = [
                Asked::usual(Constraint::TrackWidth, class.track_width),
                Asked::usual(Constraint::ViaDiameter, class.via_size),
                Asked::usual(Constraint::HoleSize, class.via_drill),
                Asked::usual(Constraint::PairGap, class.pair_gap),
            ];
            Listed {
                asks: clearance.into_iter().chain(others.into_iter().flatten()).collect(),
                ..Listed::new(Reason::Class(n as u32, ClassPart::Usual), RuleKind::Class, &class.name)
            }
        });
        listed.collect()
    }

    fn listed_limits(&self) -> Listed {
        let limits = &self.facts.limits;
        let least = [
            (Constraint::Clearance, limits.clearance),
            (Constraint::TrackWidth, limits.track_width),
            (Constraint::ViaDiameter, limits.via_size),
            (Constraint::HoleSize, limits.hole),
            (Constraint::HoleClearance, limits.hole_clearance),
            (Constraint::HoleToHole, limits.hole_to_hole),
            (Constraint::EdgeClearance, limits.edge_clearance),
        ];
        Listed {
            asks: least.map(|(constraint, min)| Asked::least(constraint, min)).to_vec(),
            ..Listed::new(Reason::Board, RuleKind::Board, "Board limits")
        }
    }
}

impl Listed {
    fn new(from: Reason, kind: RuleKind, name: &str) -> Self {
        Self {
            from,
            kind,
            name: name.into(),
            asks: vec![],
            forbids: vec![],
            condition: None,
            layers: None,
            can_rise: false,
            can_sink: false,
        }
    }
}

fn forbidden_by(rule: &CustomRule) -> Vec<&'static str> {
    let all = rule.demands.iter().map(|demand| demand.forbids);
    all.fold(Kinds::default(), Kinds::and).words()
}

impl Kinds {
    /// What they are, for people.
    fn words(self) -> Vec<&'static str> {
        let vias = [
            (Self::THROUGH_VIAS, "through vias"),
            (Self::BLIND_VIAS, "blind vias"),
            (Self::BURIED_VIAS, "buried vias"),
            (Self::MICRO_VIAS, "microvias"),
        ];
        let has_all_vias = self.0 & Self::VIAS.0 == Self::VIAS.0;
        let vias = vias.into_iter().filter(|_| !has_all_vias);
        let others = [
            (Self::PADS, "pads"),
            (Self::ZONES, "copper areas"),
            (Self::TEXTS, "texts"),
            (Self::GRAPHICS, "drawings"),
            (Self::HOLES, "holes"),
            (Self::FOOTPRINTS, "parts"),
        ];
        let all = [(Self::TRACKS, "tracks")]
            .into_iter()
            .chain(has_all_vias.then_some((Self::VIAS, "vias")))
            .chain(vias)
            .chain(others);
        all.filter(|(kind, _)| self.has(*kind)).map(|(_, word)| word).collect()
    }
}
