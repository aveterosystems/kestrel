//! Texts that somebody wrote beside a part, which go where the part goes.

use std::collections::BTreeSet;
use std::sync::Arc;

use ecad_model::*;
use ecad_nets::Page;

use crate::layout::body_rooms;
use crate::sections::{Sections, is_title, middle};
use crate::squares::Area;
use crate::symbols::extent;

/// How far from a part a text is about it, 25 mm. It's our own choice.
const NEAR: i32 = 20;
/// How far apart the lines of one note are at most.
const TOGETHER: i32 = 2;

/// Texts that go with a part, and stay as they are among each other.
#[derive(Clone, Debug)]
pub(crate) struct Note {
    /// Their places among the texts of the sheet.
    pub texts: Vec<usize>,
    /// The uuid of the part.
    pub part: Arc<str>,
    pub is_above: bool,
}

/// The texts nearest to a part that is drawn again, in the same section of the sheet. Titles are seen to elsewhere.
pub(super) fn notes(page: &Page, again: &BTreeSet<usize>, sections: &Sections) -> Vec<Note> {
    let sheet = page.sheet();
    let bodies: Vec<(usize, Area)> = sheet
        .symbols
        .iter()
        .enumerate()
        .flat_map(|(n, symbol)| {
            body_rooms(page, symbol)
                .into_iter()
                .map(move |room| (n, Area::under(room)))
        })
        .collect();
    let note = |texts: Vec<usize>| {
        let rooms = texts.iter().map(|&n| room(&sheet.texts[n]));
        let room = rooms.fold(Rect::EMPTY, Rect::union);
        let area = Area::under(room);
        let nearest = bodies.iter().map(|(symbol, body)| (body.gap(&area), *symbol, body));
        let (gap, symbol, body) = nearest.min_by_key(|(gap, symbol, _)| (*gap, *symbol))?;
        let part = &sheet.symbols[symbol].uuid;
        (gap <= NEAR && again.contains(&symbol) && sections.is_with(part, middle(room))).then(|| Note {
            texts,
            part: part.clone(),
            is_above: area.max.y <= body.min.y,
        })
    };
    together(sheet).into_iter().filter_map(note).collect()
}

/// Texts that may move, those beside each other in one set.
fn together(sheet: &Sheet) -> Vec<Vec<usize>> {
    let is_locked = |text: &SchText| text.src.is_some_and(|src| sheet.locked.contains(&src));
    let may_move = |text: &SchText| text.visible && text.boxed.is_none() && !is_locked(text) && !is_title(text);
    let mut sets: Vec<Vec<usize>> = Vec::new();
    for (n, text) in sheet.texts.iter().enumerate().filter(|(_, text)| may_move(text)) {
        let area = Area::under(room(text));
        let is_beside = |set: &mut Vec<usize>| {
            let mut others = set.iter().map(|&other| Area::under(room(&sheet.texts[other])));
            others.any(|other| other.gap(&area) <= TOGETHER)
        };
        let mut set: Vec<usize> = sets.extract_if(.., is_beside).flatten().collect();
        set.push(n);
        sets.push(set);
    }
    sets
}

fn room(text: &SchText) -> Rect {
    extent(&text.text, text.at, text.angle, &text.style)
}
