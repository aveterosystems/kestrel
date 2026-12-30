//! What single nets ask for, for whoever shows and changes it.
//!
//! What KiCad knows is written as rules in its own rule file, so that KiCad checks the same. A rule there that is about
//! one net by its name, and asks for nothing else than a net can be given here, is a setting of that net, whoever wrote
//! it. All other rules, and comments, stay as they are. The rest of [`NetRules`] is only for this program.
//!
//! - `name`: names of nets in conditions
//! - `blocks`: the rules of the file as pieces of its text
//! - `text`: taking pieces out of the text and putting others in
//! - `write`: other settings for a net, as other text
//! - `fits`: which settings are refused
//! - `change`: [`Rules::change_nets`], new settings for several nets at once
//! - `follow`: nets that have another name now, and settings of nets that are gone
//! - `in_force`: [`Rules::in_force`], what counts for a net and who says so

mod blocks;
mod change;
mod fits;
mod follow;
mod in_force;
pub(crate) mod name;
#[cfg(test)]
mod tests;
mod text;
mod write;

use ecad_model::{LayerSet, NetId, NetRouting, Nm, PadJoin};

use crate::custom::CustomRule;
use crate::facts::Facts;
use crate::{Constraint, Rules};
use blocks::{Asks, Value};
pub(crate) use blocks::{Block, What};
pub use change::NetChange;
pub use follow::rename_nets;
pub(crate) use name::in_quotes;
pub(crate) use write::File;

pub use in_force::{InForce, Origin};

/// What one net asks for itself. What it leaves open is up to its class, the board or other rules.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NetRules {
    /// In nanometres, like all but the count.
    pub track_width: NetRange,
    pub via_diameter: NetRange,
    pub via_hole: NetRange,
    /// Only the least of it counts.
    pub clearance: NetRange,
    pub length: NetRange,
    pub via_count: NetRange,
    /// Copper layers that its tracks may not be on.
    pub layers_off: LayerSet,
    /// How its pads join copper areas.
    pub join: Option<PadJoin>,
    /// The gap that spokes go across. Only the least of it counts.
    pub spoke_gap: NetRange,
    pub spoke_width: NetRange,
    /// What KiCad has no place for.
    pub routing: NetRouting,
}

/// A figure with its limits. `None` where nothing is said.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NetRange {
    pub min: Option<Nm>,
    /// What new copper gets.
    pub usual: Option<Nm>,
    pub max: Option<Nm>,
}

impl NetRange {
    /// Whether nothing is said.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// What this says, and where it says nothing what `other` does.
    fn or(self, other: Self) -> Self {
        Self {
            min: self.min.or(other.min),
            usual: self.usual.or(other.usual),
            max: self.max.or(other.max),
        }
    }
}

/// The settings that are figures, by KiCad's words for them.
const RANGES: [(&str, Constraint); 8] = [
    ("track_width", Constraint::TrackWidth),
    ("via_diameter", Constraint::ViaDiameter),
    ("hole_size", Constraint::HoleSize),
    ("clearance", Constraint::Clearance),
    ("length", Constraint::Length),
    ("via_count", Constraint::ViaCount),
    ("thermal_relief_gap", Constraint::SpokeGap),
    ("thermal_spoke_width", Constraint::SpokeWidth),
];

impl NetRules {
    /// The figures, in the order of [`RANGES`].
    fn ranges(&self) -> [&NetRange; 8] {
        [
            &self.track_width,
            &self.via_diameter,
            &self.via_hole,
            &self.clearance,
            &self.length,
            &self.via_count,
            &self.spoke_gap,
            &self.spoke_width,
        ]
    }

    /// What is asked for one of the rules. Nothing for those that a net can't have.
    pub fn range(&self, constraint: Constraint) -> NetRange {
        let mut all = RANGES.iter().zip(self.ranges());
        let range = all.find(|((_, known), _)| *known == constraint);
        range.map(|(_, range)| *range).unwrap_or_default()
    }

    /// The same to be changed. `None` for those that a net can't have.
    pub fn range_mut(&mut self, constraint: Constraint) -> Option<&mut NetRange> {
        Some(match constraint {
            Constraint::TrackWidth => &mut self.track_width,
            Constraint::ViaDiameter => &mut self.via_diameter,
            Constraint::HoleSize => &mut self.via_hole,
            Constraint::Clearance => &mut self.clearance,
            Constraint::Length => &mut self.length,
            Constraint::ViaCount => &mut self.via_count,
            Constraint::SpokeGap => &mut self.spoke_gap,
            Constraint::SpokeWidth => &mut self.spoke_width,
            _ => return None,
        })
    }
}

impl Rules {
    /// What a net asks for itself.
    pub fn net_rules(&self, net: NetId) -> NetRules {
        let mut settings = in_blocks(self.blocks(), self.facts.net_name(net));
        settings.routing = self.board().routing_of(net).cloned().unwrap_or_default();
        settings
    }

    /// The rules of the file as pieces of its text. None when it has a mistake.
    pub(crate) fn blocks(&self) -> &[Block] {
        self.blocks.get_or_init(|| match self.problems().is_empty() {
            true => blocks::read(self.source(), &self.facts),
            false => vec![],
        })
    }

    /// The text of the project's own rules.
    pub fn source(&self) -> &str {
        self.facts.rule_text()
    }
}

/// The rules without those that let KiCad take a neck-down, for nets that have one here. Here a neck-down is checked by
/// where it is and how long, and not by a part being near. What is left of a rule keeps its number.
pub(crate) fn without_necks(mut rules: Vec<CustomRule>, facts: &Facts) -> Vec<CustomRule> {
    if facts.board.necks().next().is_none() {
        return rules;
    }
    let blocks = blocks::read(facts.rule_text(), facts);
    let blocks = blocks.iter().filter(|block| !matches!(block.what, What::Version));
    for (rule, block) in rules.iter_mut().zip(blocks) {
        if let What::Net(own) = &block.what
            && matches!(own.asks, Asks::Neck(_))
            && facts
                .board
                .net_routing
                .get(&*own.net)
                .is_some_and(|routing| routing.neck.is_some())
        {
            (rule.condition, rule.demands) = (None, vec![]);
        }
    }
    rules
}

/// The settings that the rules of the file are for a net. Of two that give the same figure the later one counts.
fn in_blocks(blocks: &[Block], net: &str) -> NetRules {
    let mut settings = NetRules::default();
    for block in blocks.iter().rev().filter_map(|block| block.of(net)) {
        match &block.asks {
            Asks::LayerOff(layer) => settings.layers_off.insert(*layer),
            Asks::Neck(_) => {}
            Asks::Values(values) => {
                for (constraint, value, _) in values {
                    match value {
                        Value::Join(join) => settings.join = settings.join.or(Some(*join)),
                        Value::Range(range) => {
                            if let Some(known) = settings.range_mut(*constraint) {
                                *known = known.or(*range);
                            }
                        }
                    }
                }
            }
        }
    }
    settings
}
