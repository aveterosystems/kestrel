//! What a rule is about: the things it says something of, whatever stands beside them.

use ecad_model::NetId;

use crate::custom::CustomRule;
use crate::expression::Question;
use crate::item::is_on_copper;
use crate::{Constraint, Item, Reason, Rules};

impl Rules {
    /// Whether a rule says something of an item. One about two things covers each that can be one of them. A rule
    /// area covers nothing, as it is a place.
    pub fn covers(&self, rule: Reason, item: Item) -> bool {
        match rule {
            Reason::Rule(n) => self
                .custom
                .get(n as usize)
                .is_some_and(|rule| self.is_about(rule, item)),
            Reason::Class(class, _) => {
                let net = item.net(self.board()).filter(|net| *net != NetId::NONE);
                net.is_some_and(|net| self.facts.is_in_class(net, class))
            }
            Reason::Board => item.net(self.board()).is_some(),
            _ => false,
        }
    }

    fn is_about(&self, rule: &CustomRule, item: Item) -> bool {
        let layers = item.layers(self.board());
        if rule.layers.is_some_and(|own| own.0 & layers.0 == 0) {
            return false;
        }
        let mut concerned = rule
            .demands
            .iter()
            .filter(|demand| self.concerns(demand.constraint, item));
        concerned.any(|demand| {
            let question = Question {
                facts: &self.facts,
                constraint: demand.constraint,
                a: item,
                b: None,
                layer: None,
                any_way: false,
            };
            rule.condition
                .as_ref()
                .is_none_or(|condition| condition.may_hold(&question))
        })
    }

    /// Whether a demand of this kind is ever made of such an item.
    fn concerns(&self, constraint: Constraint, item: Item) -> bool {
        use Constraint::*;
        let has_hole = match item {
            Item::Via(_) => true,
            Item::Pad(_, pad) => pad.drill.is_some(),
            _ => false,
        };
        let is_route = matches!(item, Item::Track(_));
        let is_footprint = matches!(item, Item::Footprint(_));
        match constraint {
            TrackWidth | TrackAngle | TrackSegmentLength | PairGap | PairUncoupled => is_route,
            ViaDiameter | ViaDangling | ViaCount => matches!(item, Item::Via(_)),
            HoleSize | HoleToHole | AnnularWidth => has_hole,
            CourtyardClearance => is_footprint,
            SilkClearance | TextHeight | TextThickness => {
                !is_footprint && !is_on_copper(self.board(), item.layers(self.board()))
            }
            ZoneConnection | SpokeGap | SpokeWidth | MinimumSpokes => matches!(item, Item::Pad(..) | Item::Zone(..)),
            MaskExpansion | MaskSliver | PasteMargin | PasteRatio | BridgedMask => matches!(item, Item::Pad(..)),
            Disallow | Assertion | PhysicalClearance | PhysicalHoleClearance => true,
            Clearance | Creepage | HoleClearance | EdgeClearance | ConnectionWidth | Length | Skew => {
                item.net(self.board()).is_some()
            }
        }
    }
}
