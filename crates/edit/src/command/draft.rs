//! A board that a command is working on, and what it has touched so far.

use std::collections::BTreeSet;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use ecad_model::*;

use super::{Error, New, Outcome, dimension, group};
use crate::change::{Change, split};
use crate::item::Item;
use crate::motion::*;
use crate::page::{PageSetting, names_title};
use crate::step::without;

pub(super) struct Draft {
    pub board: Board,
    pub sides: Sides,
    changed: BTreeSet<Item>,
    removed: Vec<Item>,
    added: Vec<Item>,
}

impl Draft {
    pub fn new(board: &Board) -> Self {
        Self {
            board: board.clone(),
            sides: Sides::of(board),
            changed: BTreeSet::new(),
            removed: Vec::new(),
            added: Vec::new(),
        }
    }

    pub fn track(&mut self, n: u32) -> &mut Track {
        self.changed.insert(Item::Track(n));
        &mut Arc::make_mut(&mut self.board.tracks)[n as usize]
    }

    pub fn via(&mut self, n: u32) -> &mut Via {
        self.changed.insert(Item::Via(n));
        &mut Arc::make_mut(&mut self.board.vias)[n as usize]
    }

    pub fn zone(&mut self, n: u32) -> &mut Zone {
        self.changed.insert(Item::Zone(n));
        Arc::make_mut(&mut Arc::make_mut(&mut self.board.zones)[n as usize])
    }

    pub fn part(&mut self, n: u32) -> &mut Footprint {
        self.changed.insert(Item::Footprint(n));
        Arc::make_mut(&mut Arc::make_mut(&mut self.board.footprints)[n as usize])
    }

    pub fn shape(&mut self, n: u32) -> &mut Shape {
        self.changed.insert(Item::Shape(n));
        &mut Arc::make_mut(&mut self.board.shapes)[n as usize]
    }

    pub fn text(&mut self, n: u32) -> &mut Text {
        self.changed.insert(Item::Text(n));
        &mut Arc::make_mut(&mut self.board.texts)[n as usize]
    }

    /// Moves items.
    pub fn carry(&mut self, items: &[Item], motion: Motion) {
        // Borrowed apart from the board, which the items below are borrowed from.
        let sides = std::mem::take(&mut self.sides);
        let free = self.board.free_texts.clone();
        for &item in items {
            match item {
                Item::Track(n) => move_track(self.track(n), motion, &sides),
                Item::Via(n) => move_via(self.via(n), motion, &sides),
                Item::Zone(n) => move_zone(self.zone(n), motion, &sides),
                Item::Footprint(n) => move_part(self.part(n), &free, motion, &sides),
                Item::Shape(n) => move_shape(self.shape(n), motion, &sides),
                Item::Text(n) => move_text(self.text(n), motion, &sides),
                Item::Property(f, p) => {
                    let part = self.part(f);
                    let place = part.place;
                    if let Some(t) = part.properties.get_mut(p as usize).and_then(|p| p.text.as_mut()) {
                        let free = t.src.is_some_and(|n| free.contains(&n));
                        move_part_text(t, free, &place, motion, &sides);
                    }
                }
            }
        }
        self.sides = sides;
        let numbers: BTreeSet<u32> = items
            .iter()
            .filter_map(|&i| dimension::number(&self.board, i))
            .collect();
        for src in numbers {
            if let Some(moved) = Arc::make_mut(&mut self.board.dimensions).get_mut(&src) {
                move_dimension(moved, motion);
            }
        }
    }

    pub fn lock(&mut self, item: Item, locked: bool) {
        match item {
            Item::Track(n) => self.track(n).locked = locked,
            Item::Via(n) => self.via(n).locked = locked,
            Item::Zone(n) => self.zone(n).locked = locked,
            Item::Footprint(n) => self.part(n).locked = locked,
            Item::Shape(_) | Item::Text(_) => {
                let src = self.named(item);
                self.touch(item);
                self.mark_locked(src, locked);
            }
            Item::Property(f, _) => {
                if let Some(src) = item.src(&self.board) {
                    self.touch(Item::Footprint(f));
                    self.mark_locked(src, locked);
                }
            }
        }
    }

    fn mark_locked(&mut self, src: u32, locked: bool) {
        if locked != self.board.locked.contains(&src) {
            let marks = Arc::make_mut(&mut self.board.locked);
            let _ = if locked { marks.insert(src) } else { marks.remove(&src) };
        }
    }

    /// The number of an item, which gets one if it has none.
    pub fn named(&mut self, item: Item) -> u32 {
        if let Some(src) = item.src(&self.board) {
            return src;
        }
        let src = self.number(None);
        *match item {
            Item::Track(n) => &mut self.track(n).src,
            Item::Via(n) => &mut self.via(n).src,
            Item::Zone(n) => &mut self.zone(n).src,
            Item::Footprint(n) | Item::Property(n, _) => &mut self.part(n).src,
            Item::Shape(n) => &mut self.shape(n).src,
            Item::Text(n) => &mut self.text(n).src,
        } = Some(src);
        src
    }

    /// Says that something about an item is different that its list does not show.
    fn touch(&mut self, item: Item) {
        self.changed.insert(item);
    }

    /// Changes the page. Texts that say something of it count as changed.
    pub fn retitle(&mut self, to: &PageSetting) -> Result<(), Error> {
        to.put_on_board(&mut self.board.title).map_err(Error::Unfit)?;
        let texts = (0..).zip(&*self.board.texts);
        let texts = texts.filter(|(_, t)| names_title(&t.text));
        let parts = (0..).zip(&*self.board.footprints);
        let parts = parts.filter(|(_, part)| texts_of(part).any(|t| names_title(&t.text)));
        let items = texts
            .map(|(n, _)| Item::Text(n))
            .chain(parts.map(|(n, _)| Item::Footprint(n)));
        self.changed.extend(items);
        Ok(())
    }

    /// A number for something new, which may be a copy.
    pub fn number(&mut self, copy_of: Source) -> u32 {
        let made = Arc::make_mut(&mut self.board.made);
        made.push(copy_of);
        MADE + (made.len() as u32 - 1)
    }

    pub fn remove(&mut self, items: Vec<Item>) {
        group::leave(self, &items);
        self.removed.extend(items);
    }

    /// Takes out what something else has come in place of, which leaves groups as they are.
    pub fn replace(&mut self, items: Vec<Item>) {
        self.removed.extend(items);
    }

    /// Puts an item at the end of its list.
    pub fn add(&mut self, new: New) -> Item {
        fn push<T: Clone>(list: &mut Arc<Vec<T>>, item: T) -> u32 {
            let list = Arc::make_mut(list);
            list.push(item);
            list.len() as u32 - 1
        }
        let board = &mut self.board;
        let item = match new {
            New::Track(t) => Item::Track(push(&mut board.tracks, t)),
            New::Via(v) => Item::Via(push(&mut board.vias, v)),
            New::Zone(mut z) => {
                Arc::make_mut(&mut z).uuid = new_uuid(board, z.src);
                Item::Zone(push(&mut board.zones, z))
            }
            New::Footprint(f) => Item::Footprint(push(&mut board.footprints, f)),
            New::Shape(s) => Item::Shape(push(&mut board.shapes, s)),
            New::Text(t) => Item::Text(push(&mut board.texts, t)),
        };
        self.added.push(item);
        item
    }

    /// Takes the removed items out and says what became different from the board before.
    pub fn finish(mut self, before: &Board, mut locked: Vec<Item>) -> Outcome {
        locked.sort_unstable();
        dimension::follow(&mut self.board, self.changed.iter().chain(&self.added).copied());
        self.changed
            .retain(|&i| i.is_on(before) && differs(before, &self.board, i));
        self.removed.sort_unstable();
        without(&mut self.board, &self.removed);
        if !self.removed.is_empty() {
            dimension::forget_gone(&mut self.board);
        }
        self.added.sort_unstable();
        // They stand behind everything that was there, so all that went of their kind went before them.
        let gone = |kind: fn(u32) -> Item| {
            let below = |to: Item| self.removed.partition_point(|&r| r < to);
            (below(kind(u32::MAX)) - below(kind(0))) as u32
        };
        for item in &mut self.added {
            let (kind, number) = split(*item);
            *item = kind(number - gone(kind));
        }
        let mut changed: Vec<Item> = self.changed.into_iter().collect();
        // A step that changes some things and removes others moves the numbers of what it changed. So those count as
        // removed as they were, and added as they are.
        if !self.removed.is_empty() {
            let new = |&item: &Item| {
                let (kind, number) = split(item);
                kind(number - self.removed.iter().filter(|&&r| kind(0) <= r && r < item).count() as u32)
            };
            self.added.extend(changed.iter().map(new));
            self.added.sort_unstable();
            self.removed.append(&mut changed);
            self.removed.sort_unstable();
        }
        Outcome {
            change: Change::between(before, &self.board, changed, self.removed, self.added),
            board: self.board,
            locked,
        }
    }
}

/// A name for a new area, as it settles which of two alike areas is filled first. The same edit gives the same
/// one again.
fn new_uuid(board: &Board, src: Source) -> u128 {
    let half = |attempt: u32, part: u8| {
        let mut hasher = DefaultHasher::new();
        (src, attempt, part).hash(&mut hasher);
        hasher.finish()
    };
    let is_new = |uuid: &u128| board.zones.iter().all(|z| z.uuid != *uuid);
    // Marked as a random one, which is what KiCad makes.
    let made = |n| u128::from(half(n, 0) & !0xf000 | 0x4000) << 64 | u128::from(half(n, 1) >> 2 | 1 << 63);
    (0..).map(made).find(is_new).unwrap_or_default()
}

fn texts_of(part: &Footprint) -> impl Iterator<Item = &Text> {
    part.properties
        .iter()
        .filter_map(|p| p.text.as_ref())
        .chain(&part.texts)
}

fn differs(old: &Board, new: &Board, item: Item) -> bool {
    let retitled = |text: &Text| old.title != new.title && names_title(&text.text);
    let relocked = |src: Source| src.is_some_and(|n| old.locked.contains(&n) != new.locked.contains(&n));
    let measures = |board: &Board, src: Source| board.dimensions.get(&src?).cloned();
    let is_other = |src: Source| relocked(src) || measures(old, src) != measures(new, src);
    match item {
        Item::Track(n) => old.tracks[n as usize] != new.tracks[n as usize],
        Item::Via(n) => old.vias[n as usize] != new.vias[n as usize],
        Item::Zone(n) => old.zones[n as usize] != new.zones[n as usize],
        Item::Footprint(n) | Item::Property(n, _) => {
            let (old, new) = (&old.footprints[n as usize], &new.footprints[n as usize]);
            old != new || texts_of(new).any(|t| relocked(t.src) || retitled(t))
        }
        Item::Shape(n) => old.shapes[n as usize] != new.shapes[n as usize] || is_other(item.src(new)),
        Item::Text(n) => {
            let text = &new.texts[n as usize];
            old.texts[n as usize] != *text || is_other(item.src(new)) || retitled(text)
        }
    }
}
