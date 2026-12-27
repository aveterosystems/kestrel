//! What documents and the user say of the needs of a circuit, and how that wins over what was found.

use std::sync::Arc;

use ecad_model::Board;
use serde_json::{Map, Value};

use crate::find::groups;
use crate::{Ask, Key, Need, Origin};

/// What is known beyond what the finder says. Saved with the project.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Corrections {
    /// Needs that the user says are not there.
    pub wrong: Vec<Key>,
    /// Needs that documents or the user add, or say otherwise than what was found.
    pub needs: Vec<Need>,
}

impl Corrections {
    pub fn is_empty(&self) -> bool {
        self.wrong.is_empty() && self.needs.is_empty()
    }

    /// Says that something is needed, in place of what was said of it before.
    pub fn add(&mut self, need: Need) {
        if let Some(key) = need.ask.key() {
            self.wrong.retain(|wrong| !wrong.means(&key));
            self.needs.retain(|other| !other.is_about(&key));
            self.needs.push(need);
        }
    }

    /// Says that something isn't needed, whoever else says so.
    pub fn mark_wrong(&mut self, key: Key) {
        self.needs
            .retain(|need| need.origin != Origin::User || !need.is_about(&key));
        if !self.wrong.contains(&key) {
            self.wrong.push(key);
        }
    }

    /// Takes back the last word on something: that it is wrong, or else what was said to be needed.
    pub fn take_back(&mut self, key: &Key) {
        let count = self.wrong.len();
        self.wrong.retain(|wrong| !wrong.means(key));
        if self.wrong.len() == count {
            self.needs.retain(|need| !need.is_about(key));
        }
    }

    /// Whether a need is said to be wrong. What the user asks for never is.
    pub fn is_wrong(&self, need: &Need) -> bool {
        need.origin != Origin::User && self.wrong.iter().any(|wrong| need.is_about(wrong))
    }

    /// Those that a board has. What can't be read of them is left out.
    pub fn on(board: &Board) -> Self {
        Self::read(&part_of(board)).0
    }

    /// The text that puts them on a board in place of those it has, see [`Board::layout_needs`]. What can't be read
    /// there stays.
    pub fn text_for(&self, board: &Board) -> Result<Option<Arc<str>>, String> {
        let mut part = part_of(board);
        self.write(&mut part)?;
        Ok((!part.is_empty()).then(|| Value::from(part).to_string().into()))
    }
}

/// All that a board has been told, with what can't be read.
fn part_of(board: &Board) -> Map<String, Value> {
    let text = board.layout_needs.as_deref();
    text.and_then(|text| serde_json::from_str(text).ok())
        .unwrap_or_default()
}

/// The needs to go by. Of those that say something of the same thing, see [`Key`], the user's counts for more than that
/// of a document, that for more than what was found, and among equals the later one counts. Groups follow the needs
/// that are left.
pub fn merge(found: &[Need], corrections: &Corrections) -> Vec<Need> {
    let is_group = |need: &Need| matches!((&need.origin, &need.ask), (Origin::Found(_), Ask::Together { .. }));
    let single = found.iter().filter(|need| !is_group(need)).cloned();
    let mut needs = corrected(single.collect(), corrections);
    needs.extend(groups::groups(&needs));
    corrected(needs, corrections)
}

fn corrected(mut needs: Vec<Need>, corrections: &Corrections) -> Vec<Need> {
    for need in &corrections.needs {
        let Some(key) = need.ask.key() else { continue };
        let stands = |other: &Need| other.origin.rank() > need.origin.rank();
        if !needs.iter().any(|other| other.is_about(&key) && stands(other)) {
            needs.retain(|other| !other.is_about(&key));
            needs.push(need.clone());
        }
    }
    needs.retain(|need| !corrections.is_wrong(need));
    needs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Document, Kind, PinName, Spot, Sure};

    fn pin(part: &str, number: &str) -> PinName {
        PinName {
            part: part.into(),
            number: number.into(),
        }
    }

    fn near(what: Spot, to: &str, origin: Origin) -> Need {
        Need {
            kind: Kind::Decoupling,
            ask: Ask::Near {
                what,
                to: pin("U1", to),
                limit: None,
                weight: 1.0,
            },
            reason: String::new(),
            sure: Sure::Likely,
            origin,
        }
    }

    /// The part and the number of the pin it is to be near, of each.
    fn targets(needs: &[Need]) -> Vec<[&str; 2]> {
        fn one(need: &Need) -> Option<[&str; 2]> {
            match &need.ask {
                Ask::Near { what, to, .. } => Some([&**what.part(), &*to.number]),
                _ => None,
            }
        }
        needs.iter().filter_map(one).collect()
    }

    #[test]
    fn the_user_wins_over_a_document_and_that_over_what_was_found() {
        let part = |name: &str| Spot::Part(name.into());
        let found = [
            near(part("C1"), "1", Origin::Found(None)),
            near(part("C2"), "2", Origin::Found(None)),
        ];
        let document = near(part("C1"), "4", Origin::Document(Document::default()));
        let user = near(Spot::Pin(pin("C1", "2")), "5", Origin::User);
        let merged = |needs: &[&Need], wrong: &[Key]| {
            let needs = needs.iter().map(|n| (*n).clone()).collect();
            merge(
                &found,
                &Corrections {
                    wrong: wrong.to_vec(),
                    needs,
                },
            )
        };
        assert_eq!(targets(&merged(&[], &[])), [["C1", "1"], ["C2", "2"]]);
        assert_eq!(targets(&merged(&[&document], &[])), [["C2", "2"], ["C1", "4"]]);
        // In whichever order they were added.
        assert_eq!(targets(&merged(&[&document, &user], &[])), [["C2", "2"], ["C1", "5"]]);
        assert_eq!(targets(&merged(&[&user, &document], &[])), [["C2", "2"], ["C1", "5"]]);
        // Among equals the later one counts.
        let later = near(part("C1"), "6", Origin::User);
        assert_eq!(targets(&merged(&[&user, &later], &[])), [["C2", "2"], ["C1", "6"]]);
        // What is wrong goes, whoever found it, but not what the user added.
        let wrong = [Key::Near(part("C1"))];
        assert_eq!(targets(&merged(&[&document], &wrong)), [["C2", "2"]]);
        assert_eq!(targets(&merged(&[&user], &wrong)), [["C2", "2"], ["C1", "5"]]);
    }

    #[test]
    fn groups_follow_what_the_user_changed() {
        let found = [near(Spot::Part("C1".into()), "1", Origin::Found(None))];
        let mut moved = near(Spot::Part("C1".into()), "3", Origin::User);
        if let Ask::Near { to, .. } = &mut moved.ask {
            *to = pin("U2", "3");
        }
        let groups = |corrections: &Corrections| {
            let asks = merge(&found, corrections).into_iter().map(|need| need.ask);
            let parts = asks.filter_map(|ask| match ask {
                Ask::Together { parts } => Some(parts.iter().map(|p| p.to_string()).collect::<Vec<_>>()),
                _ => None,
            });
            parts.collect::<Vec<_>>()
        };
        assert_eq!(groups(&Corrections::default()), [["U1", "C1"]]);
        let corrections = Corrections {
            wrong: vec![],
            needs: vec![moved],
        };
        assert_eq!(groups(&corrections), [["U2", "C1"]]);
        let corrections = Corrections {
            wrong: vec![Key::Together("U1".into())],
            needs: vec![],
        };
        assert!(groups(&corrections).is_empty());
    }

    #[test]
    fn the_last_word_on_something_is_what_is_taken_back() {
        let part = |name: &str| Spot::Part(name.into());
        let found = [near(part("C1"), "1", Origin::Found(None))];
        let key = Key::Near(part("C1"));
        let mut said = Corrections::default();
        let now = |said: &Corrections| merge(&found[..], said).len();
        said.mark_wrong(key.clone());
        said.mark_wrong(key.clone());
        assert!(said.is_wrong(&found[0]) && now(&said) == 0);
        // Asking for it again says that it isn't wrong, also of one pin of it.
        let own = Spot::Pin(pin("C1", "2"));
        said.add(near(own, "5", Origin::User));
        assert!(said.wrong.is_empty() && !said.is_wrong(&said.needs[0]));
        assert_eq!(targets(&merge(&found, &said)), [["C1", "5"]]);
        said.add(near(part("C1"), "6", Origin::User));
        assert_eq!(targets(&merge(&found, &said)), [["C1", "6"]]);
        said.take_back(&key);
        assert_eq!(said, Corrections::default());
        // What a document says is only marked, so that it is there again afterwards.
        said.add(near(part("C1"), "4", Origin::Document(Document::default())));
        said.mark_wrong(key.clone());
        assert_eq!(now(&said), 0);
        said.take_back(&key);
        assert_eq!(targets(&merge(&found, &said)), [["C1", "4"]]);
    }
}
