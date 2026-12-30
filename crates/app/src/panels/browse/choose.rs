//! Which row holds the selection, and what choosing a row does, with the pointer or with keys.

use ecad_model::NetId;
use gpui::{Context, KeyDownEvent, Pixels, Point, ScrollStrategy, Window};

use crate::{
    overlays::MenuLine,
    panels::{
        browse::{
            BrowseKind, BrowseTab, Place,
            groups::{Entry, Of, Row, TO_ROUTE},
        },
        tables::view::step,
    },
    workspace::{Selection, Workspace},
};

impl Workspace {
    pub(super) fn browse_entry(&self, row: Row) -> Option<&Entry> {
        let Row::Entry { at, line, entry } = row else {
            return None;
        };
        let group = self.browser.groups[self.browser.tab as usize].get(at)?;
        match line {
            Some(line) => group.lines.get(line)?.entries.get(entry),
            None => group.entries.get(entry),
        }
    }

    /// The numbers of the parts or nets that are lit, the first selected in front.
    pub(super) fn browse_lit(&self) -> Vec<u32> {
        match self.browser.tab {
            BrowseTab::Parts => self.selected_parts().into_iter().map(|p| p as u32).collect(),
            BrowseTab::Nets => self.selected_net().map(|n| n.0).into_iter().collect(),
            BrowseTab::Rules => vec![],
        }
    }

    /// The row that carries the highlight: where the user went last, or else the first that is selected, or else the
    /// folded heading it is under.
    pub(crate) fn selected_browse_row(&self) -> Option<usize> {
        let browser = &self.browser;
        if self.in_library_editor() {
            let is_first = |i: &u32| self.library_row_on(*i as usize).1;
            return browser.things.iter().position(is_first);
        }
        let lit = self.browse_lit();
        let is_cursor = |row: &Row| browser.cursor.as_ref().is_some_and(|place| self.is_at(*row, place));
        let cursor = browser.rows.iter().position(is_cursor);
        let stands = |place: &Place| place.1.is_none_or(|id| lit.contains(&id));
        if cursor.is_some() && browser.cursor.as_ref().is_some_and(stands) {
            return cursor;
        }
        let first = *lit.first()?;
        let groups = &browser.groups[browser.tab as usize];
        let is_first = |row: &Row| self.browse_entry(*row).is_some_and(|entry| entry.id == first);
        let is_own = |row: &Row| matches!(row, Row::Entry { at, .. } if groups[*at].key != TO_ROUTE);
        let place = |fits: &dyn Fn(&Row) -> bool| browser.rows.iter().position(fits);
        if let Some(row) = place(&|row| is_own(row) && is_first(row)) {
            return Some(row);
        }
        let (home, inside) = groups
            .iter()
            .enumerate()
            .filter(|(_, group)| group.key != TO_ROUTE)
            .find_map(|(at, group)| Some((at, group.line_of(first)?)))?;
        let is_line =
            |row: &Row| matches!(row, Row::Line { at, .. } if *at == home) && self.heading_key(*row) == inside;
        let is_group = |row: &Row| matches!(row, Row::Group { at, .. } if *at == home);
        inside.and_then(|_| place(&is_line)).or_else(|| place(&is_group))
    }

    fn is_at(&self, row: Row, (key, id): &Place) -> bool {
        match (row, id) {
            (Row::Entry { at, .. }, Some(id)) => {
                let is_it = self.browse_entry(row).is_some_and(|entry| entry.id == *id);
                is_it && self.browser.groups[self.browser.tab as usize][at].key == *key
            }
            (Row::Entry { .. }, None) | (_, Some(_)) => false,
            (_, None) => self.heading_key(row) == Some(key),
        }
    }

    fn place_of(&self, row: Row) -> Option<Place> {
        match row {
            Row::Entry { at, .. } => {
                let group = self.browser.groups[self.browser.tab as usize].get(at)?;
                Some((group.key.clone(), Some(self.browse_entry(row)?.id)))
            }
            _ => Some((self.heading_key(row)?.to_owned(), None)),
        }
    }

    /// Selects what is in a row, or with `add` puts it in or takes it out of the selection. A heading only takes the
    /// highlight.
    pub(crate) fn choose_browse_row(&mut self, row: usize, add: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.browser.focus.focus(window, cx);
        cx.notify();
        if let Some(&thing) = self.browser.things.get(row) {
            return self.choose_library_row(thing as usize, add, cx);
        }
        let Some(&row) = self.browser.rows.get(row) else { return };
        self.browser.cursor = self.place_of(row);
        let Some(id) = self.browse_entry(row).map(|entry| entry.id) else {
            return;
        };
        match self.browser.tab {
            BrowseTab::Parts if add => self.toggle_part(id as usize, cx),
            BrowseTab::Parts => self.select(Selection::Parts(vec![id as usize]), true, cx),
            BrowseTab::Nets => self.select(Selection::Net(NetId(id)), true, cx),
            BrowseTab::Rules => {}
        }
    }

    /// Goes where the name of a heading leads: to the sheet, or to the table with only these nets. Other headings only
    /// fold.
    pub(super) fn open_heading(&mut self, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(&heading) = self.browser.rows.get(row) else {
            return;
        };
        self.browser.cursor = self.place_of(heading);
        let groups = &self.browser.groups[self.browser.tab as usize];
        let of = match heading {
            Row::Group { at, .. } => groups.get(at).map(|group| (group.of, group.key.clone())),
            _ => None,
        };
        match of {
            Some((Of::Sheet(sheet), _)) => self.show_sheet(sheet, cx),
            Some((Of::Nets, key)) => {
                self.show_only_nets(&key, window, cx);
                if !self.is_group_open(&key) {
                    self.turn_group(key, true, cx);
                }
            }
            _ => self.fold_heading(row, None, cx),
        }
    }

    /// Folds or opens the heading in a row, or turns it when it is not said which.
    pub(super) fn fold_heading(&mut self, row: usize, open: Option<bool>, cx: &mut Context<Self>) {
        let heading = self.browser.rows.get(row).copied();
        // With something typed all are open, and an empty one has nothing to show.
        let has_rows = matches!(heading, Some(Row::Group { count: 1.., .. } | Row::Line { .. }));
        if !has_rows || !self.browse_ask(cx).is_empty() {
            return;
        }
        if let Some(key) = heading.and_then(|row| self.heading_key(row)).map(str::to_owned) {
            let open = open.unwrap_or(!self.is_group_open(&key));
            self.turn_group(key, open, cx);
        }
    }

    pub(super) fn browse_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let at = self.selected_browse_row();
        if let Some(to) = step(at, self.browse_len(), e) {
            cx.stop_propagation();
            self.browser.scroll.scroll_to_item(to, ScrollStrategy::Nearest);
            return self.choose_browse_row(to, false, window, cx);
        }
        let Some(at) = at.filter(|_| !e.keystroke.modifiers.modified()) else {
            return;
        };
        let Some(&row) = self.browser.rows.get(at) else { return };
        let is_heading = !matches!(row, Row::Entry { .. });
        match e.keystroke.key.as_str() {
            "enter" | "space" if is_heading => self.open_heading(at, window, cx),
            "right" if is_heading => self.fold_heading(at, Some(true), cx),
            "left" if is_heading => self.fold_heading(at, Some(false), cx),
            "left" => {
                let above = |row: &Row| !matches!(row, Row::Entry { .. });
                if let Some(heading) = self.browser.rows[..at].iter().rposition(above) {
                    self.browser.scroll.scroll_to_item(heading, ScrollStrategy::Nearest);
                    self.choose_browse_row(heading, false, window, cx);
                }
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    /// Goes to the first part or net that matches what was typed.
    pub(crate) fn choose_first_match(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_entry = |row: &Row| matches!(row, Row::Entry { .. });
        let first = match self.browse_kind() {
            BrowseKind::Parts | BrowseKind::Nets => self.browser.rows.iter().position(is_entry).or(Some(0)),
            BrowseKind::Rules => None,
            BrowseKind::Footprint | BrowseKind::Symbol => Some(0),
        };
        if let Some(row) = first.filter(|_| self.browse_len() > 0) {
            self.choose_browse_row(row, false, window, cx);
        }
    }

    pub(super) fn browse_menu(&mut self, row: usize, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        self.choose_browse_row(row, false, window, cx);
        let list = match self.browser.rows.get(row) {
            None => return,
            Some(Row::Entry { .. }) => match (self.selected_net(), self.selected_parts().first().copied()) {
                (Some(net), _) => self.net_menu(net),
                (_, Some(part)) => self.part_menu(part),
                _ => return,
            },
            Some(heading) => self.heading_menu(row, *heading),
        };
        self.open_menu_at(list, at.x.into(), at.y.into(), window, cx);
    }

    fn heading_menu(&self, row: usize, heading: Row) -> Vec<Option<MenuLine>> {
        let groups = &self.browser.groups[self.browser.tab as usize];
        let of = match heading {
            Row::Group { at, .. } => groups.get(at).map(|group| group.of),
            _ => None,
        };
        let leads = match of {
            Some(Of::Sheet(_)) => Some("Open sheet"),
            Some(Of::Nets) => Some("Show in the table"),
            _ => None,
        };
        let mut list = vec![];
        if let Some(name) = leads {
            let go =
                move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| this.open_heading(row, window, cx);
            list.extend([Some(MenuLine::new(name, go)), None]);
        }
        list.extend([("Unfold all", true), ("Fold all", false)].map(|(name, open)| {
            Some(MenuLine::new(
                name,
                move |this: &mut Self, _: &mut Window, cx: &mut Context<Self>| this.turn_all_groups(open, cx),
            ))
        }));
        list
    }
}
