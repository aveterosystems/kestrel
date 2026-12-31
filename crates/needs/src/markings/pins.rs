//! What is on each pin of a connector that anybody can wire as they like, such as a header or a terminal block. A
//! plug with a standard of its own, such as USB, needs none.

use ecad_model::NetId;
use ecad_text::unescape;

use super::{Marking, MarkingAbout, MarkingKind};
use crate::circuit::{Circuit, Pin, Sort, is_supply_name};

/// More pins than these are a bus or a card, whose pins nobody looks up on the board.
const MOST: usize = 40;

/// What parts the words in the name of a net.
const BREAKS: [char; 3] = ['_', '-', '.'];

impl Circuit<'_> {
    pub(super) fn pin_markings(&self, part: usize) -> Vec<Marking> {
        if !self.is_free_connector(part) || self.is_debug_header(part) {
            return Vec::new();
        }
        let pins: Vec<&Pin> = self.part(part).pins.iter().filter(|pin| is_wired(pin)).collect();
        let words = match self.poles(&pins) {
            Some(poles) => poles.map(|pole| Some(pole.to_owned())).to_vec(),
            None => self.short_words(&pins),
        };
        // The supplies alone would leave out what the connector is there for.
        let is_silent = |(pin, words): (&&Pin, &Option<String>)| words.is_none() && !self.board.is_unconnected(pin.net);
        let says_signal = |(pin, words): (&&Pin, &Option<String>)| words.is_some() && !self.is_power(pin.net);
        if pins.iter().zip(&words).any(is_silent) && !pins.iter().zip(&words).any(says_signal) {
            return Vec::new();
        }
        let marking = |(pin, words): (&&Pin, Option<String>)| {
            Some(Marking {
                kind: MarkingKind::Pin,
                about: MarkingAbout::Pin(part, pin.number.clone()),
                words: words?,
            })
        };
        let mut markings: Vec<Marking> = pins.iter().zip(words).filter_map(marking).collect();
        markings.dedup_by(|a, b| a.about == b.about);
        markings
    }

    /// Whether the pins of a connector have no names of their own, so that only the board can say what they are.
    fn is_free_connector(&self, part: usize) -> bool {
        let pins = &self.part(part).pins;
        let is_plain = |pin: &Pin| pin.name.is_empty() || pin.name.starts_with("PIN");
        self.sort(part) == Sort::Connector
            && (2..=MOST).contains(&pins.len())
            && pins.iter().filter(|pin| is_wired(pin)).all(is_plain)
    }

    /// Plus and minus for a supply on two pins whose name doesn't say its voltage.
    fn poles(&self, pins: &[&Pin]) -> Option<[&'static str; 2]> {
        let [a, b] = pins else { return None };
        let is_pole = |net: NetId| {
            let net = self.net(net);
            net.volts.is_none() && is_supply_name(&net.short.to_uppercase())
        };
        match (self.is_ground(a.net), self.is_ground(b.net)) {
            (true, false) if is_pole(b.net) => Some(["-", "+"]),
            (false, true) if is_pole(a.net) => Some(["+", "-"]),
            _ => None,
        }
    }

    /// The names of the nets without what they all begin with, as the connector is named for that: `COM`, `NO` and
    /// `NC` for `K1_COM`, `K1_NO` and `K1_NC`.
    fn short_words(&self, pins: &[&Pin]) -> Vec<Option<String>> {
        let words: Vec<Option<String>> = pins.iter().map(|pin| self.signal_name(pin.net)).collect();
        let is_signal = |pin: &Pin| {
            let net = self.net(pin.net);
            !net.is_ground && !is_supply_name(&net.short.to_uppercase())
        };
        let signals = pins.iter().zip(&words).filter(|(pin, _)| is_signal(pin));
        let signals: Vec<&str> = signals.filter_map(|(_, word)| word.as_deref()).collect();
        let Some(prefix) = shared_start(&signals) else {
            return words;
        };
        let cut = |word: String| word.strip_prefix(&prefix).map_or(word.clone(), str::to_owned);
        words.into_iter().map(|word| word.map(cut)).collect()
    }

    /// What people call a net, or else what is behind the one resistor that it goes through.
    fn signal_name(&self, net: NetId) -> Option<String> {
        let behind = || {
            let resistors = self
                .of_sort(net, Sort::Resistor)
                .filter_map(|at| self.across(at.0, net));
            let mut signals = resistors.filter(|&far| !self.is_power(far));
            signals.next().filter(|_| signals.next().is_none())
        };
        self.net_word(net).or_else(|| self.net_word(behind()?))
    }

    /// What people call a net, if anybody gave it a name.
    pub(super) fn net_word(&self, net: NetId) -> Option<String> {
        if net == NetId::NONE || self.is_unnamed(net) || self.board.is_unconnected(net) {
            return None;
        }
        // A slash within a word, as in RX/IO3, is written as an escape, so all others part a path.
        let name = &self.board.nets.get(net.0 as usize)?.name;
        let name = unescape(name.rsplit('/').next()?);
        (!name.is_empty()).then_some(name)
    }
}

/// Mounting pins and shields take no wire.
fn is_wired(pin: &Pin) -> bool {
    !pin.is_shield() && !pin.name.starts_with("MOUNT") && !matches!(&*pin.number, "MP" | "SH")
}

/// The first word that all of several names have, with the break after it. `None` if only numbers would be left.
fn shared_start(names: &[&str]) -> Option<String> {
    let [first, others @ ..] = names else { return None };
    let end = first.find(BREAKS)? + 1;
    let start = &first[..end];
    let is_word = |rest: &str| rest.contains(|c: char| c.is_ascii_alphabetic());
    let rest = |name: &&&str| name.strip_prefix(start).is_some_and(is_word);
    (!others.is_empty() && names.iter().all(|name| rest(&name))).then(|| start.to_owned())
}
