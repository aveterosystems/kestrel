//! The component classes of each part: those it was given, and those the project gives to all parts that fit a
//! condition.
//!
//! Ported from `COMPONENT_CLASS_MANAGER` in KiCad's `pcbnew/component_classes/component_class_manager.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::borrow::Cow;
use std::sync::Arc;

use ecad_model::{ClassRule, Footprint, LayerId, Side};

use super::Facts;
use crate::expression::{Expression, Question};
use crate::{Constraint, Item};

/// Gives a class to every part that fits. Without a condition all parts do.
pub(super) struct Assignment {
    class: Arc<str>,
    condition: Option<Expression>,
}

/// Those with a condition that makes no sense are left out, as KiCad does.
pub(super) fn assignments(rules: &[ClassRule]) -> Vec<Assignment> {
    let assignment = |rule: &ClassRule| {
        let condition = &*rule.condition;
        // Classes that hang on classes would go round in circles.
        let plain = condition.to_lowercase().replace([' ', '_'], "");
        let asks_for_classes = plain.contains("componentclass") || plain.contains("${class:");
        let condition = match condition {
            "" => None,
            _ if asks_for_classes => return None,
            _ => Some(Expression::parse(condition).ok()?),
        };
        Some(Assignment {
            class: rule.class.clone(),
            condition,
        })
    };
    rules.iter().filter_map(assignment).collect()
}

impl Facts {
    pub fn component_classes(&self, f: &Footprint) -> Cow<'_, [Arc<str>]> {
        let given = self.of_footprint(f).map_or(&[][..], |details| &details.classes);
        if self.assignments.is_empty() {
            return Cow::Borrowed(given);
        }
        match self.footprint_index(f) {
            Some(n) => Cow::Borrowed(self.component_classes[n].get_or_init(|| self.all_classes(f, given))),
            None => Cow::Owned(self.all_classes(f, given)),
        }
    }

    fn all_classes(&self, f: &Footprint, given: &[Arc<str>]) -> Vec<Arc<str>> {
        let last = self.board.copper().last().unwrap_or_default();
        let question = Question {
            facts: self,
            constraint: Constraint::Assertion,
            a: Item::Footprint(f),
            b: None,
            layer: Some(if f.side == Side::Bottom { last } else { LayerId(0) }),
            any_way: false,
        };
        let fits = |one: &&Assignment| {
            one.condition
                .as_ref()
                .is_none_or(|condition| condition.holds(&question))
        };
        let mut classes = given.to_vec();
        for one in self.assignments.iter().filter(fits) {
            if !classes.contains(&one.class) {
                classes.push(one.class.clone());
            }
        }
        classes
    }
}

#[cfg(test)]
mod tests {
    use ecad_model::DesignSettings;

    use super::*;
    use crate::sample;

    #[test]
    fn parts_get_the_classes_whose_conditions_they_fit() {
        let rule = |class: &str, condition: &str| ClassRule {
            class: class.into(),
            condition: condition.into(),
        };
        let mut board = sample::board();
        let mut part = Footprint {
            library: "Lib:Cap".into(),
            side: Side::Bottom,
            ..sample::footprint("C1", (0.0, 0.0), vec![])
        };
        part.place.angle = 90.0;
        board.footprints = Arc::new(vec![Arc::new(part)]);
        let settings = DesignSettings {
            class_rules: vec![
                rule("Turned", "(A.Orientation == 90 deg) && (A.Layer == 'B.Cu')"),
                rule("Resistor", "(A.Library_Link == 'Lib:Res')"),
                rule("Round", "A.hasComponentClass('Turned')"),
                rule("Wrong", "A.Nothing =="),
                rule("Every", ""),
            ],
            ..Default::default()
        };
        let facts = Facts::new(&board, Arc::new(settings), sample::no_text, None);
        let part = &facts.board.footprints[0];
        let classes = facts.component_classes(part);
        assert_eq!(classes.iter().map(|c| &**c).collect::<Vec<_>>(), ["Turned", "Every"]);
    }
}
