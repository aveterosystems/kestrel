//! New settings for one net or several, ready to be made one step.

use std::collections::BTreeMap;
use std::sync::Arc;

use ecad_model::{Board, LayerId, NetId, NetRouting, Nm};

use super::blocks::{self, What};
use super::in_force::Sample;
use super::{NetRules, Origin, RANGES, fits, name, write};
use crate::{Constraint, Item, Rules};

/// What a project has once nets have other settings, for `ecad_edit`'s `Command::Nets`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NetChange {
    /// The text of the rule file.
    pub custom_rules: Option<Arc<str>>,
    pub net_routing: Arc<BTreeMap<Arc<str>, NetRouting>>,
    /// What the user should know of it, in sentences: where another rule decides, or a larger clearance no longer
    /// counts.
    pub notes: Vec<String>,
}

impl Rules {
    /// Gives nets the settings beside them, which take the place of all they have. Start from
    /// [`Rules::net_rules`]. The error says in plain words why they can't have them.
    pub fn change_nets(&self, to: &[(NetId, NetRules)]) -> Result<NetChange, String> {
        let was: Vec<NetRules> = to.iter().map(|(net, _)| self.net_rules(*net)).collect();
        let mut routing = (*self.board().net_routing).clone();
        let mut text = self.source().to_owned();
        for ((net, to), was) in to.iter().zip(&was) {
            fits::alone(self, *net, was, to)?;
            let net_name = self.facts.net_name(*net);
            text = write::with(&text, net_name, to, &self.facts);
            match to.routing == NetRouting::default() {
                true => routing.remove(net_name),
                false => routing.insert(net_name.into(), to.routing.clone()),
            };
        }
        let routing = Arc::new(routing);
        let mut after = self.with(&text, &routing);
        for (net, settings) in to {
            let neck = settings.routing.neck.map(|neck| neck.width);
            let neck = neck.filter(|width| *width < after.least_width(*net));
            text = write::with_neck(&text, self.facts.net_name(*net), neck, &self.facts);
        }
        if text != self.source() {
            let mut names = to.iter().map(|(net, _)| self.facts.net_name(*net));
            names.try_for_each(|net| name::refusal(net, &self.facts).map_or(Ok(()), Err))?;
            after = self.with(&text, &routing);
        }
        let mut notes = vec![];
        for ((net, to), was) in to.iter().zip(&was) {
            fits::with_others(&after, *net, was, to)?;
            notes.extend(after.notes_on(*net, was, to));
        }
        self.changed_to(text, routing, notes)
    }

    /// The change to other texts, unless the rule file would have to be written and can't be.
    pub(super) fn changed_to(
        &self,
        text: String,
        net_routing: Arc<BTreeMap<Arc<str>, NetRouting>>,
        notes: Vec<String>,
    ) -> Result<NetChange, String> {
        let custom_rules = match text == self.source() {
            true => self.board().custom_rules.clone(),
            false => {
                self.why_not_written().map_or(Ok(()), Err)?;
                Some(text.into())
            }
        };
        Ok(NetChange {
            custom_rules,
            net_routing,
            notes,
        })
    }

    /// Why the rule file is not to be written, if so.
    fn why_not_written(&self) -> Option<String> {
        if let Some(problem) = self.problems().first() {
            let (line, text) = (problem.line, &problem.text);
            return Some(format!(
                "The rule file has a mistake on line {line}: {text}. Correct it first."
            ));
        }
        let is_lossy = self.source().contains(char::REPLACEMENT_CHARACTER);
        is_lossy.then(|| "The rule file isn't UTF-8 text. Save it as UTF-8 first.".to_owned())
    }

    /// The same project with these texts.
    pub(super) fn with(&self, text: &str, routing: &Arc<BTreeMap<Arc<str>, NetRouting>>) -> Self {
        self.after(&Board {
            custom_rules: Some(text.into()),
            net_routing: routing.clone(),
            ..self.board().clone()
        })
    }

    /// The least width that a net may have on every layer.
    fn least_width(&self, net: NetId) -> Nm {
        let least = |layer| self.in_force(net, Constraint::TrackWidth, Some(layer)).min;
        self.board()
            .copper()
            .filter_map(least)
            .map(|(min, _)| min)
            .max()
            .unwrap_or(0)
    }

    /// What the user should know of the new settings of a net.
    fn notes_on(&self, net: NetId, was: &NetRules, to: &NetRules) -> Vec<String> {
        let net_name = self.facts.net_name(net);
        let mut notes = vec![];
        for (((_, constraint), was), to) in RANGES.into_iter().zip(was.ranges()).zip(to.ranges()) {
            if was == to {
                continue;
            }
            let found = self.in_force(net, constraint, None);
            let parts = [(to.min, &found.min), (to.usual, &found.usual), (to.max, &found.max)];
            let other = parts.into_iter().find_map(|(own, found)| match (own, found) {
                (Some(_), Some((_, Origin::Rule(name)))) => Some(name),
                _ => None,
            });
            if let Some(rule) = other {
                let title = fits::title(constraint).to_lowercase();
                notes.push(format!(
                    "Rule {rule} comes later in the file and decides the {title} of {net_name}."
                ));
            }
        }
        if was.clearance != to.clearance {
            notes.extend(to.clearance.min.and_then(|own| self.clearance_note(net, own)));
            notes.extend(self.pair_note(net));
        }
        let own_size = |s: &NetRules| (s.track_width, s.via_diameter, s.via_hole);
        if own_size(was) != own_size(to) {
            let rules = self.exceptions(net).into_iter();
            notes.extend(rules.map(|rule| format!("Rule {rule} decides for some of the copper of {net_name}.")));
        }
        notes
    }

    /// A rule counts instead of the clearances of classes and areas, also where those are larger.
    fn clearance_note(&self, net: NetId, own: Nm) -> Option<String> {
        let nets = (0..).map(NetId).zip(self.board().nets.iter()).skip(1);
        let classes = nets
            .filter(|(other, _)| *other != net)
            .map(|(other, _)| self.facts.class_of(other));
        let largest = classes
            .map(|class| self.facts.class(class).clearance)
            .max_by_key(|given| given.value)?;
        let (theirs, name) = (largest.value, &self.board().classes.get(largest.by as usize)?.name);
        (theirs > own).then(|| {
            let (net, own, theirs) = (self.facts.net_name(net), fits::length(own), fits::length(theirs));
            format!("{net} keeps {own} from net class {name} too, which asks for {theirs}.")
        })
    }

    /// Of two nets with clearances of their own, the one whose rule comes later in the file decides.
    fn pair_note(&self, net: NetId) -> Option<String> {
        let own = self.net_rules(net).clearance.min?;
        let blocks = blocks::read(self.source(), &self.facts);
        let mut ruled = blocks
            .iter()
            .filter_map(|block| match (&block.what, block.clearance()) {
                (What::Net(of), Some(theirs)) => Some((self.board().net(&of.net)?, theirs)),
                _ => None,
            });
        let sample = |net| Sample::new(net, LayerId::default(), self.board()).track;
        ruled.find_map(|(other, theirs)| {
            let (a, b) = (sample(net), sample(other));
            let found = self
                .ask(Constraint::Clearance, Item::Track(&a), Some(Item::Track(&b)), None)
                .least();
            (other != net && found < own.max(theirs)).then(|| {
                let (net, other) = (self.facts.net_name(net), self.facts.net_name(other));
                let found = fits::length(found);
                format!("Between {net} and {other} only {found} counts, as that rule comes later in the file.")
            })
        })
    }
}
