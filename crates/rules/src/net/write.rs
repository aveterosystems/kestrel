//! Other settings for a net, as other text of the rule file.
//!
//! Only what is different is written, in the rule that has it already. A new rule goes after every rule that is about
//! nets, classes or the whole board, so that it counts more than those, and before the last ones that are about places,
//! which go on being exceptions. Of the rules here the one with the larger clearance comes later, because of two nets
//! KiCad takes what the later rule says.

use std::ops::Range;

use ecad_model::{LayerId, Nm, PadJoin, to_mm};

use super::blocks::{self, Asks, Block, Value, What};
use super::{NetRange, NetRules, RANGES, in_blocks, name, text};
use crate::Constraint;
use crate::facts::Facts;

/// What the names of rules have after that of their net.
pub(super) const NOT_ON: &str = ", not on ";
pub(super) const NECK: &str = ", neck-down";

const JOIN: (&str, Constraint) = ("zone_connection", Constraint::ZoneConnection);

/// The rule file while the settings of nets in it are changed.
pub(crate) struct File<'a> {
    pub text: String,
    /// The rules in the text, read again after each change.
    blocks: Vec<Block>,
    /// The net whose settings are being changed.
    net: &'a str,
    facts: &'a Facts,
}

impl<'a> File<'a> {
    pub fn new(source: &str, facts: &'a Facts) -> Self {
        Self {
            text: source.to_owned(),
            blocks: blocks::read(source, facts),
            net: "",
            facts,
        }
    }

    /// Gives one net other settings.
    pub fn give(&mut self, net: &'a str, to: &NetRules) {
        self.net = net;
        let was = in_blocks(&self.blocks, net);
        for ((word, was), to) in RANGES.into_iter().zip(was.ranges()).zip(to.ranges()) {
            if was != to {
                self.set(word, (!to.is_empty()).then_some(Value::Range(*to)));
            }
        }
        if was.join != to.join {
            self.set(JOIN, to.join.map(Value::Join));
        }
        if was.clearance != to.clearance {
            self.order();
        }
        for layer in self.facts.board.copper() {
            match (was.layers_off.contains(layer), to.layers_off.contains(layer)) {
                (false, true) => self.add_ban(layer),
                (true, false) => self.remove(|asks| matches!(asks, Asks::LayerOff(off) if *off == layer)),
                _ => {}
            }
        }
    }

    // shortcut: every change reads the whole file again, which takes seconds for a thousand nets at once. Read only the
    // rule that changed when that is asked for.
    fn read_again(&mut self) {
        self.blocks = blocks::read(&self.text, self.facts);
    }

    /// Writes one figure where the last rule has it that counts, and takes it out of the others.
    fn set(&mut self, (word, constraint): (&str, Constraint), to: Option<Value>) {
        let written = to.map(|value| in_words(word, value));
        let own = || self.blocks.iter().filter_map(|block| block.of(self.net));
        let mut places: Vec<Range<usize>> = own()
            .flat_map(|block| block.values())
            .filter(|(asked, ..)| *asked == constraint)
            .map(|(_, _, at)| at.clone())
            .collect();
        let last = own()
            .filter_map(|block| Some(block.values().last()?.2.clone()))
            .next_back();
        let kept = written.as_ref().and_then(|_| places.pop());
        // From the end, so that the places before stay where they are.
        match (written, kept, last) {
            (Some(written), Some(at), _) => self.text.replace_range(at, &written),
            (Some(written), None, Some(last)) => text::add_part(&mut self.text, last, &written),
            (Some(written), None, None) => self.add(&written),
            (None, ..) => {}
        }
        for at in places.into_iter().rev() {
            text::cut(&mut self.text, at);
        }
        self.remove_empty();
        self.read_again();
    }

    /// Takes out the rules of this net that ask for nothing any more. What was one of them has only its name and
    /// its condition left.
    fn remove_empty(&mut self) {
        let rules = crate::custom::brackets::read(&self.text).unwrap_or_default();
        let is_empty = |rule: &crate::custom::brackets::Item| {
            let heads: Vec<_> = rule.rest().iter().skip(1).map(|part| part.head()).collect();
            let condition = rule.rest().last().and_then(|part| part.rest().first()?.word());
            rule.head() == Some("rule")
                && heads == [Some("condition")]
                && condition.and_then(name::read).is_some_and(|(net, _)| net == self.net)
        };
        let start = |rule: &crate::custom::brackets::Item| rule.source.as_ptr() as usize - self.text.as_ptr() as usize;
        let empty: Vec<Range<usize>> = rules
            .iter()
            .filter(|rule| is_empty(rule))
            .map(|rule| start(rule)..start(rule) + rule.source.len())
            .collect();
        for at in empty.into_iter().rev() {
            text::cut_rule(&mut self.text, at);
        }
    }

    fn remove(&mut self, wanted: impl Fn(&Asks) -> bool) {
        for block in self.blocks.iter().rev() {
            if block.of(self.net).is_some_and(|own| wanted(&own.asks)) {
                text::cut_rule(&mut self.text, block.at.clone());
            }
        }
        self.read_again();
    }

    fn add_ban(&mut self, layer: LayerId) {
        let layer = &self.facts.board.layers[layer.0 as usize].name;
        let rule = format!(
            "(rule {}\n  (layer {})\n  (condition {})\n  (constraint disallow track))",
            name::in_quotes(&format!("{}{NOT_ON}{layer}", self.net)),
            name::in_quotes(layer),
            name::condition(self.net, false),
        );
        self.insert(&rule, None);
    }

    /// Says how narrow the tracks of a net may be at a part, or not any more. A narrower track is allowed after all
    /// that says how wide one has to be.
    pub fn give_neck(&mut self, net: &'a str, to: Option<Nm>) {
        self.net = net;
        let is_neck = |block: &Block| match block.of(self.net).map(|own| &own.asks) {
            Some(Asks::Neck(width)) => Some(*width),
            _ => None,
        };
        let widths: Vec<Nm> = self.blocks.iter().filter_map(is_neck).collect();
        let is_after = |place: usize| self.blocks.iter().rposition(|block| is_neck(block).is_some()) >= Some(place);
        if widths == to.into_iter().collect::<Vec<_>>() && (to.is_none() || is_after(self.place(None))) {
            return;
        }
        self.remove(|asks| matches!(asks, Asks::Neck(_)));
        let Some(width) = to else { return };
        let rule = format!(
            "(rule {}\n  (condition {})\n  (constraint track_width (min {})))",
            name::in_quotes(&format!("{}{NECK}", self.net)),
            name::condition(self.net, true),
            length(width),
        );
        self.insert(&rule, None);
    }

    /// Adds a rule with one constraint.
    fn add(&mut self, constraint: &str) {
        let rule = format!(
            "(rule {}\n  (condition {})\n  {constraint})",
            name::in_quotes(self.net),
            name::condition(self.net, false),
        );
        self.insert(&rule, None);
    }

    /// Takes rules out, and puts another where the first of them was. Without any, it goes before all others, so that it
    /// is the weakest.
    pub fn replace(&mut self, old: Vec<Range<usize>>, new: Option<&str>) {
        for (n, at) in old.iter().enumerate().rev() {
            match new {
                Some(new) if n == 0 => {
                    let new = new.replace('\n', text::line_end(&self.text));
                    self.text.replace_range(at.clone(), &new);
                }
                _ => text::cut_rule(&mut self.text, at.clone()),
            }
        }
        if let (Some(new), []) = (new, &old[..]) {
            self.start();
            let version = self.blocks.first().map_or(0, |block| block.at.end);
            text::add_rule(&mut self.text, version, new);
        }
        self.read_again();
    }

    /// Every file starts with its version.
    fn start(&mut self) {
        if self.blocks.is_empty() {
            let end = text::line_end(&self.text);
            if !self.text.is_empty() && !self.text.ends_with('\n') {
                self.text.push_str(end);
            }
            self.text.push_str("(version 1)");
            self.read_again();
        }
    }

    fn insert(&mut self, rule: &str, clearance: Option<Nm>) {
        self.start();
        let after = self
            .blocks
            .get(self.place(clearance).saturating_sub(1))
            .map_or(0, |block| block.at.end);
        text::add_rule(&mut self.text, after, rule);
        self.read_again();
    }

    /// Before which rule a new one of this net goes.
    fn place(&self, clearance: Option<Nm>) -> usize {
        let after_last = |wanted: &dyn Fn(&Block) -> bool| self.blocks.iter().rposition(wanted).map_or(0, |at| at + 1);
        let after_others =
            after_last(&|block| matches!(block.what, What::Version | What::Other { is_exception: false }));
        let after_own = after_last(&|block| block.of(self.net).is_some_and(|own| !matches!(own.asks, Asks::Neck(_))));
        let after_smaller = after_last(&|block| block.clearance().is_some() && block.clearance() < clearance);
        after_others.max(after_own).max(after_smaller).max(1)
    }

    /// Moves the rule with the clearance of this net to where the larger of two clearances counts.
    fn order(&mut self) {
        let blocks = &self.blocks;
        let Some(at) = blocks
            .iter()
            .rposition(|b| b.of(self.net).is_some() && b.clearance().is_some())
        else {
            return;
        };
        let clearance = blocks[at].clearance();
        let is_larger = |block: &Block| block.clearance() > clearance;
        let is_smaller = |block: &Block| block.clearance().is_some() && block.clearance() < clearance;
        if !blocks[..at].iter().any(is_larger) && !blocks[at..].iter().any(is_smaller) {
            return;
        }
        let rule = self.text[blocks[at].at.clone()].replace("\r\n", "\n");
        text::cut_rule(&mut self.text, blocks[at].at.clone());
        self.read_again();
        self.insert(&rule, clearance);
    }
}

fn in_words(word: &str, value: Value) -> String {
    match value {
        Value::Range(range) => {
            let NetRange { min, usual, max } = range;
            let limits = [("min", min), ("opt", usual), ("max", max)];
            let limits = limits.into_iter().filter_map(|(limit, figure)| Some((limit, figure?)));
            let figure = |figure: Nm| match word {
                "via_count" => figure.to_string(),
                _ => length(figure),
            };
            let limits: String = limits
                .map(|(limit, value)| format!(" ({limit} {})", figure(value)))
                .collect();
            format!("(constraint {word}{limits})")
        }
        Value::Join(join) => {
            let join = match join {
                PadJoin::Solid => "solid",
                PadJoin::None => "none",
                PadJoin::Spokes | PadJoin::SpokesOnHoles => "thermal_reliefs",
            };
            format!("(constraint {word} {join})")
        }
    }
}

/// A length to the nanometre, which is what the file and the board both go by.
fn length(length: Nm) -> String {
    format!("{}mm", to_mm(length))
}
