//! Whether a condition about two things can hold for one of them, when nobody knows the other yet.

use super::{Expression, Node, Operator, Question, Subject};

impl Expression {
    /// Whether it is about `a` and can hold for it beside something else. `b` of the question is left out. A condition
    /// that names only one of the two is about that one, whatever it is beside.
    pub fn may_hold(&self, question: &Question) -> bool {
        let turned = Question {
            b: Some(question.a),
            ..*question
        };
        let as_first = self.names(Subject::A) || !self.names(Subject::B);
        as_first && self.root.truth(question, Subject::B) != Some(false)
            || self.names(Subject::B) && self.root.truth(&turned, Subject::A) != Some(false)
    }

    fn names(&self, wanted: Subject) -> bool {
        let mut is_named = false;
        self.root.visit(&mut |node| {
            if let Node::Property(subject, _) | Node::Call(subject, ..) = node {
                is_named |= *subject == wanted;
            }
        });
        is_named
    }
}

impl Node {
    /// `None` where it depends on what nobody knows: the item `open`, or a layer that wasn't given.
    fn truth(&self, question: &Question, open: Subject) -> Option<bool> {
        match self {
            Self::Two(Operator::And, two) => match two.each_ref().map(|side| side.truth(question, open)) {
                [Some(false), _] | [_, Some(false)] => Some(false),
                [Some(true), Some(true)] => Some(true),
                _ => None,
            },
            Self::Two(Operator::Or, two) => match two.each_ref().map(|side| side.truth(question, open)) {
                [Some(true), _] | [_, Some(true)] => Some(true),
                [Some(false), Some(false)] => Some(false),
                _ => None,
            },
            Self::Not(of) => of.truth(question, open).map(|is_true| !is_true),
            other => {
                let mut is_known = true;
                other.visit(&mut |node| {
                    if let Self::Property(subject, _) | Self::Call(subject, ..) = node {
                        is_known &= *subject != open && (*subject != Subject::Layer || question.layer.is_some());
                    }
                });
                is_known.then(|| other.value(question).is_true())
            }
        }
    }
}
