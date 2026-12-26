//! The shelves of parts, the search, and the list that comes of both.

use ecad_parts::{Index, Kind, SymbolPlace};
use gpui::{Context, ScrollStrategy, Window};

use crate::{
    parts::{Choosing, PartBrowser},
    workspace::Workspace,
};

/// Which parts are listed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shelf {
    All,
    /// Those that the open schematic uses.
    Project,
    Recent,
    Starred,
    /// The user's own library.
    Mine,
    Kind(Kind),
}

impl Shelf {
    /// Those that are no kind.
    pub const PLACES: [Self; 5] = [Self::All, Self::Project, Self::Recent, Self::Starred, Self::Mine];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All parts",
            Self::Project => "In this project",
            Self::Recent => "Recently placed",
            Self::Starred => "Starred",
            Self::Mine => "My parts",
            Self::Kind(kind) => kind.label(),
        }
    }
}

/// The parts in the list, and how many there are on every shelf.
#[derive(Default)]
pub(super) struct Rows {
    pub places: Vec<SymbolPlace>,
    /// In the order of [`Shelf::PLACES`].
    pub on_places: [usize; Shelf::PLACES.len()],
    /// In the order of [`Kind::ALL`].
    pub of_kinds: [usize; Kind::ALL.len()],
}

/// How many parts are remembered as placed lately.
const RECENT: usize = 20;

impl Workspace {
    /// Works out what is listed, and keeps the chosen part if it still is.
    pub(super) fn find_parts(&mut self, cx: &mut Context<Self>) {
        self.parts.used.keep_up(&self.design);
        let words = self.inputs.parts.read(cx).value().to_string();
        let Some(search) = self.parts.search.clone() else {
            return;
        };
        let all = search.find(&words, None, None);
        let mut rows = Rows {
            on_places: [all.places.len(), 0, 0, 0, 0],
            of_kinds: all.counts,
            ..Rows::default()
        };
        for (n, shelf) in Shelf::PLACES.into_iter().enumerate().skip(1) {
            let among = self.on_shelf(&search.index, shelf);
            let found = search.find(&words, None, Some(&among)).places;
            rows.on_places[n] = found.len();
            if shelf == self.parts.shelf {
                rows.places = found;
            }
        }
        match self.parts.shelf {
            Shelf::All => rows.places = all.places,
            Shelf::Kind(kind) => rows.places = search.find(&words, Some(kind), None).places,
            _ => {}
        }
        let parts = &mut self.parts;
        let kept = parts.at.filter(|at| rows.places.contains(at));
        let at = kept.or(rows.places.first().copied());
        parts.rows = rows;
        if self.parts.import.is_some() {
            // What is out of a zip stays on show until the user turns to something else.
            self.parts.at = at;
        } else if at != self.parts.at {
            self.choose_part(at, cx);
        }
        self.show_chosen_row(ScrollStrategy::Nearest);
        cx.notify();
    }

    /// Follows what is typed. The best match is chosen, as that is what Enter places.
    pub(crate) fn search_parts(&mut self, cx: &mut Context<Self>) {
        self.parts.shows_notes = false;
        self.find_parts(cx);
        let has_words = !self.inputs.parts.read(cx).value().trim().is_empty();
        let best = self.parts.rows.places.first().copied();
        if has_words && best != self.parts.at {
            self.choose_part(best, cx);
        }
        self.show_chosen_row(ScrollStrategy::Top);
    }

    fn on_shelf(&self, index: &Index, shelf: Shelf) -> Vec<SymbolPlace> {
        let named = |ids: &mut dyn Iterator<Item = &str>| ids.filter_map(|id| index.find_symbol(id)).collect();
        match shelf {
            Shelf::Project => named(&mut self.parts.used.symbols.keys().map(|id| &**id)),
            Shelf::Recent => named(&mut self.settings.parts.recent.iter().map(|id| &**id)),
            Shelf::Starred => named(&mut self.settings.parts.starred.iter().map(|id| &**id)),
            Shelf::Mine => {
                let own = self.parts.places.own.as_ref();
                let is_own = |path| own.is_some_and(|own| own.symbols == path);
                let libraries = index.symbols.iter().enumerate();
                let own = libraries.filter(|(_, library)| is_own(library.path.clone()));
                own.flat_map(|(n, library)| (0..library.symbols.len()).map(move |m| SymbolPlace(n, m)))
                    .collect()
            }
            Shelf::All | Shelf::Kind(_) => vec![],
        }
    }

    pub(super) fn open_shelf(&mut self, shelf: Shelf, cx: &mut Context<Self>) {
        (self.parts.shelf, self.parts.choosing, self.parts.shows_notes) = (shelf, None, false);
        self.find_parts(cx);
        self.show_chosen_row(ScrollStrategy::Top);
    }

    /// Goes some rows down the list, or up it.
    pub(super) fn step_part(&mut self, by: isize, cx: &mut Context<Self>) {
        let parts = &self.parts;
        let Some(last) = parts.rows.places.len().checked_sub(1) else {
            return;
        };
        let to = parts
            .chosen_row()
            .map_or(0, |row| row.saturating_add_signed(by).min(last));
        self.choose_part(parts.rows.places.get(to).copied(), cx);
        self.show_chosen_row(ScrollStrategy::Nearest);
    }

    fn show_chosen_row(&self, how: ScrollStrategy) {
        if let Some(row) = self.parts.chosen_row() {
            self.parts.scroll.scroll_to_item(row, how);
        }
    }

    /// Whether the part on show is starred.
    pub(super) fn is_starred(&self, id: &str) -> bool {
        self.settings.parts.starred.iter().any(|starred| starred == id)
    }

    pub(super) fn star_part(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.parts.part.as_ref().map(|part| part.id.clone()) else {
            return;
        };
        let starred = &mut self.settings.parts.starred;
        match starred.iter().position(|other| *other == id) {
            Some(at) => drop(starred.remove(at)),
            None => starred.push(id),
        }
        self.save_settings_soon(cx);
        self.find_parts(cx);
    }

    /// Notes that a part was placed.
    pub(super) fn part_was_placed(&mut self, id: &str, cx: &mut Context<Self>) {
        let recent = &mut self.settings.parts.recent;
        recent.retain(|other| other != id);
        recent.insert(0, id.to_owned());
        recent.truncate(RECENT);
        self.save_settings_soon(cx);
        self.find_parts(cx);
    }

    /// Opens a list of choices, or shuts it.
    pub(super) fn toggle_choosing(&mut self, what: Choosing, window: &mut Window, cx: &mut Context<Self>) {
        let is_open = self.parts.choosing == Some(what);
        self.parts.choosing = (!is_open).then_some(what);
        if self.parts.choosing == Some(Choosing::Footprint) {
            self.inputs.part_footprint.clone().update(cx, |input, cx| {
                input.set_value("", window, cx);
                input.focus(window, cx);
            });
        }
        cx.notify();
    }
}

impl PartBrowser {
    /// The row of the list that is chosen.
    pub(super) fn chosen_row(&self) -> Option<usize> {
        let at = self.at?;
        self.rows.places.iter().position(|place| *place == at)
    }
}
