//! Which texts tell somebody something: not those that somebody has written already, and not those that several lights
//! or buttons would share.

use ecad_model::{Board, LayerId, LayerKind, Nm, Point, Property, Rect, Text};

use super::{Marking, MarkingAbout, MarkingKind, Markings};
use crate::circuit::{Circuit, Sort};

/// How far from the middle of a part a text can be and still be about it.
const NEAR: Nm = 12_000_000;
/// How far from its pads the name of a part stands at most.
const BESIDE: Nm = 5_000_000;

impl Markings {
    pub(super) fn keep_telling(&mut self, circuit: &Circuit) {
        let shared = |at: usize| {
            let (own, sort) = (&self.all[at], self.all[at].part().map(|part| circuit.sort(part)));
            let is_shared = |other: &Marking| {
                other.kind == own.kind
                    && other.words == own.words
                    && other.part().map(|part| circuit.sort(part)) == sort
            };
            let is_one = own.kind == MarkingKind::Function && matches!(sort, Some(Sort::Led | Sort::Button));
            is_one && self.all.iter().filter(|other| is_shared(other)).count() > 1
        };
        let shared: Vec<usize> = (0..self.all.len()).filter(|&at| shared(at)).collect();
        let parts = shared.iter().filter_map(|&at| self.all[at].part());
        self.unknown.extend(parts);
        self.unknown.sort_unstable();
        let mut at = 0..;
        self.all.retain(|_| at.next().is_some_and(|at| !shared.contains(&at)));

        let written = written(circuit.board);
        self.all.retain(|marking| !is_written(circuit.board, marking, &written));
        let is_named = |part: usize| is_named(circuit.board, part);
        self.all
            .retain(|marking| marking.kind != MarkingKind::Function || !marking.part().is_some_and(is_named));
        self.unknown.retain(|part| !is_named(*part));
    }
}

/// Whether somebody wrote a word right beside a part, which is what they call it. A sign for a pin has a letter less.
fn is_named(board: &Board, part: usize) -> bool {
    let part = &board.footprints[part];
    let around = Rect::around(part.pads.iter().map(|pad| part.place.apply(pad.at))).grown(BESIDE);
    let is_word = |text: &Text| text.text.chars().filter(|c| c.is_alphabetic()).count() > 1;
    let mut texts = board.texts.iter().filter(|text| is_others(board, text));
    texts.any(|text| is_word(text) && around.contains(text.at))
}

/// What others wrote on the silkscreen, with its place.
fn written(board: &Board) -> Vec<(Point, String)> {
    let is_silk = |text: &Text| is_silk(board, text);
    let texts = board.texts.iter().filter(|text| is_others(board, text));
    let texts = texts.map(|text| (text.at, plain(board, &text.text)));
    let of_parts = board.footprints.iter().flat_map(|part| {
        let texts = part
            .texts
            .iter()
            .filter(|text| is_silk(text) && !text.text.contains("${"));
        let texts = texts.map(|text| (part.place.apply(text.at), plain(board, &text.text)));
        let is_shown = |property: &&Property| property.text.as_ref().is_some_and(is_silk);
        let values = part.properties.iter().filter(is_shown);
        texts.chain(values.map(|value| (part.place.apply(Point::ZERO), plain(board, &value.value))))
    });
    texts.chain(of_parts).collect()
}

fn is_silk(board: &Board, text: &Text) -> bool {
    let layer = board.layers.get(text.layer.0 as usize);
    text.visible && layer.is_some_and(|layer| layer.kind == LayerKind::Silk)
}

/// Whether a text of the board is on the silkscreen and not one of ours.
fn is_others(board: &Board, text: &Text) -> bool {
    is_silk(board, text) && !text.src.is_some_and(|src| board.markings.contains_key(&src))
}

fn is_written(board: &Board, marking: &Marking, written: &[(Point, String)]) -> bool {
    let near = match (&marking.about, marking.kind) {
        (MarkingAbout::Board, _) => None,
        (MarkingAbout::Part(part), MarkingKind::Function) => Some(board.footprints[*part].place.apply(Point::ZERO)),
        _ => return false,
    };
    let Some(near) = near else {
        return is_titled(board, &marking.words, written);
    };
    let words = plain(board, &marking.words);
    let is_it = |(at, other): &(Point, String)| *other == words && near.distance(*at) <= NEAR as f64;
    written.iter().any(is_it)
}

/// Whether a text begins with the first word of the name of the board. Whoever wrote that wrote what they want beside it.
fn is_titled(board: &Board, title: &str, written: &[(Point, String)]) -> bool {
    let title = ecad_text::fill_in(title.lines().next().unwrap_or_default(), LayerId(0), None, board).text;
    let first = title
        .split(|c: char| !c.is_alphanumeric())
        .find(|word| !word.is_empty());
    let first = first.unwrap_or_default().to_uppercase();
    !first.is_empty() && written.iter().any(|(_, other)| other.starts_with(&first))
}

/// Letters and digits only, as `RS-485` and `RS485` are the same to a reader.
fn plain(board: &Board, words: &str) -> String {
    let words = ecad_text::fill_in(words, LayerId(0), None, board).text;
    let letters = words.chars().filter(|c| c.is_alphanumeric());
    letters.flat_map(char::to_uppercase).collect()
}
