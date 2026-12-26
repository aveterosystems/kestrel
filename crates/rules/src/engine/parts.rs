//! Who decides each part of a figure: the least, the usual and the most. An [`Answer`] has one reason for all three.

use ecad_model::{LayerId, Nm};

use super::{Answer, ClassPart, Reason, Rules, built_in, local};
use crate::expression::Question;
use crate::{Constraint, Item};

impl Rules {
    /// The least, usual and most that is asked of `a` with `b`, each with who asks. The settings of single pads and
    /// parts are left out.
    pub(crate) fn parts(
        &self,
        constraint: Constraint,
        a: Item,
        b: Option<Item>,
        layer: LayerId,
    ) -> [Option<(Nm, Reason)>; 3] {
        let question = Question {
            facts: &self.facts,
            constraint,
            a,
            b,
            layer: Some(layer),
            any_way: false,
        };
        let mut found = [None; 3];
        for (n, demand) in self.fitting(&question) {
            for (part, figure) in found.iter_mut().zip([demand.min, demand.opt, demand.max]) {
                *part = part.or(figure.map(|figure| (figure, Reason::Rule(n))));
            }
        }
        let mut own = Answer::default();
        built_in::fill(&question, &mut own);
        if found == [None; 3] {
            own = local::raise(own, &question);
        }
        // The class says what is usual, and only the board what is too little.
        let of_least = match own.reason {
            Reason::Class(_, ClassPart::Usual | ClassPart::Pair) if own.opt.is_some() => Reason::Board,
            reason => reason,
        };
        found[0] = found[0].or(own.min.map(|min| (min, of_least)));
        found[1] = found[1].or(own.opt.map(|opt| (opt, own.reason)));
        found
    }
}
