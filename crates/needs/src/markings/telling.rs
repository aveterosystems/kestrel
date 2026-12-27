//! Which texts tell somebody something: not those that somebody has written already, and not those that several lights
//! or buttons would share.

use ecad_model::{Board, LayerId, LayerKind, Nm, Point, Property, Text};

use super::{Marking, MarkingAbout, MarkingKind, Markings};
use crate::circuit::{Circuit, Sort};

/// How far from the middle of a part a text can be and still be about it.
const NEAR: Nm = 12_000_000;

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
    }
}

/// What others wrote on the silkscreen, with its place.
fn written(board: &Board) -> Vec<(Point, String)> {
    let is_silk = |text: &Text| {
        let layer = board.layers.get(text.layer.0 as usize);
        text.visible && layer.is_some_and(|layer| layer.kind == LayerKind::Silk)
    };
    let is_own = |text: &Text| text.src.is_some_and(|src| board.markings.contains_key(&src));
    let texts = board.texts.iter().filter(|text| is_silk(text) && !is_own(text));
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

fn is_written(board: &Board, marking: &Marking, written: &[(Point, String)]) -> bool {
    let near = match (&marking.about, marking.kind) {
        (MarkingAbout::Board, _) => None,
        (MarkingAbout::Part(part), MarkingKind::Function) => Some(board.footprints[*part].place.apply(Point::ZERO)),
        _ => return false,
    };
    // Whoever wrote the name of the board wrote what they want beside it.
    let words = marking.words.lines().next().unwrap_or_default();
    let words = plain(board, if near.is_none() { words } else { &marking.words });
    let is_it =
        |(at, other): &(Point, String)| *other == words && near.is_none_or(|near| near.distance(*at) <= NEAR as f64);
    written.iter().any(is_it)
}

/// Letters and digits only, as `RS-485` and `RS485` are the same to a reader.
fn plain(board: &Board, words: &str) -> String {
    let words = ecad_text::fill_in(words, LayerId(0), None, board).text;
    let letters = words.chars().filter(|c| c.is_alphanumeric());
    letters.flat_map(char::to_uppercase).collect()
}
