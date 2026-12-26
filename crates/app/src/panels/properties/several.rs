//! Several parts together: what they are and which, what they have in common on the board, and which are alike.

use std::{collections::HashSet, sync::Arc};

use ecad_edit::{Command, Setting};
use ecad_parts::what_it_is;
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Stateful, Styled, Window, div, prelude::*, px};

use super::differing::each_said;
use crate::{
    design::names::by_name,
    panels::section::list_line,
    widgets::{marked, tip},
    workspace::{Selection, View, Workspace},
};

/// How many names are shown before the rest are only counted.
const NAMES: usize = 9;

/// The name of a part and what it is, where that is known.
pub(super) type Called = (String, Option<&'static str>);

impl Workspace {
    /// What the parts are and how many, with their names below.
    pub(super) fn parts_heading(&self, mut parts: Vec<Called>, buttons: Vec<Stateful<Div>>) -> AnyElement {
        parts.sort_by(|a, b| by_name(&a.0, &b.0));
        // A part may have several symbols.
        parts.dedup_by(|a, b| a.0 == b.0);
        let theme = &self.theme;
        let chip = |name: String| {
            div()
                .max_w_full()
                .px(px(7.))
                .py(px(1.))
                .rounded(px(6.))
                .bg(theme.raised)
                .text_size(px(12.))
                .text_color(theme.ink2)
                .child(div().truncate().child(marked(name)))
        };
        // One name more takes no more room than saying that there is one more.
        let shown = if parts.len() > NAMES + 1 { NAMES } else { parts.len() };
        let names = |parts: &[Called]| parts.iter().map(|part| part.0.clone()).collect::<Vec<_>>();
        let rest = (parts.len() > shown).then(|| {
            chip(format!("+{}", parts.len() - shown)).id("more names").tooltip(tip(
                theme,
                names(&parts[shown..]).join(", "),
                String::new(),
            ))
        });
        let chips = div()
            .debug_selector(|| "names".into())
            .mt(px(5.))
            .flex()
            .flex_wrap()
            .gap(px(4.))
            .children(names(&parts[..shown]).into_iter().map(chip))
            .children(rest);
        self.heading_of(None, how_many(&parts), Some(chips.into_any_element()), buttons)
    }

    /// The same for parts of the board, by their numbers.
    pub(super) fn called(&self, parts: &[usize]) -> Vec<Called> {
        let footprints = &self.design.board.footprints;
        let references = parts.iter().filter_map(|&part| Some(footprints.get(part)?.reference()));
        references
            .map(|reference| (reference.to_owned(), what_it_is(self.symbol_id(reference), reference)))
            .collect()
    }

    /// The value and the footprint of parts on the board.
    fn parts_naming(&mut self, parts: &[usize], window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let design = self.design.clone();
        let footprints = parts.iter().filter_map(|&part| design.board.footprints.get(part));
        let mut footprints: Vec<_> = footprints.collect();
        footprints.sort_by(|a, b| by_name(a.reference(), b.reference()));
        // Only a part that has a value can be given another.
        let said = footprints.iter();
        let said = said.filter_map(|f| Some((f.reference().to_owned(), f.property("Value")?.to_owned())));
        let said = each_said(said);
        let field: Arc<str> = "Value".into();
        let value = if said.len() > 1 && !self.opened().fields.contains(&field) {
            self.differing_row(&field, said, Self::give_value, vec![], cx)
        } else {
            let shown = if let [one] = &said[..] {
                one.words.clone()
            } else {
                String::new()
            };
            self.naming_row("Value", shown, window, cx)
        };
        let libraries: HashSet<_> = footprints.iter().map(|f| &f.library).collect();
        let footprint = match footprints[..] {
            [first, ..] if libraries.len() == 1 => self.own_footprint_row(first, footprints.len()),
            _ => self.plain_row("Footprint", format!("{} different footprints", libraries.len())),
        };
        self.section("Part", "", vec![value, footprint], window, cx)
    }

    /// What several parts and nothing else have in common, and what they are included in.
    pub(super) fn parts_together(
        &mut self,
        parts: &[usize],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        // As with one part, the schematic says it wherever that is on show.
        let fields = (self.view != View::Board)
            .then(|| self.fields_section(window, cx))
            .flatten();
        let mut out = vec![match fields {
            Some(fields) => fields,
            None => self.parts_naming(parts, window, cx),
        }];
        out.extend(self.include_section(window, cx));
        out
    }

    fn give_value(&mut self, _: &Arc<str>, words: &str, _: &mut Window, cx: &mut Context<Self>) {
        let items = self.selection.things();
        let to = Setting::Value(words.into());
        self.edit(&Command::Set { items, to }, cx);
    }

    /// The parts that are selected, with those of the same value and footprint together.
    pub(super) fn selected_part_groups(
        &mut self,
        selected: &[usize],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = self.theme.clone();
        let design = self.design.clone();
        let chosen: HashSet<usize> = selected.iter().copied().collect();
        let mut groups: Vec<(&str, &str, Vec<usize>)> = vec![];
        for part in design.facts.part_list.iter().filter(|part| chosen.contains(part)) {
            let footprint = &design.board.footprints[*part];
            let (value, library) = (footprint.value(), &*footprint.library);
            match groups.iter_mut().find(|g| (g.0, g.1) == (value, library)) {
                Some(group) => group.2.push(*part),
                None => groups.push((value, library, vec![*part])),
            }
        }
        let rows = groups.into_iter().enumerate().map(|(k, (value, _, parts))| {
            let names: Vec<_> = parts.iter().map(|p| design.board.footprints[*p].reference()).collect();
            list_line(
                ("group", k),
                names.join(", "),
                value.to_owned(),
                false,
                self.row_height(),
                &theme,
            )
            .on_click(cx.listener(move |this, _, _, cx| this.select(Selection::Parts(parts.clone()), false, cx)))
        });
        let rows = vec![Self::wide_rows(rows.collect())];
        self.section("Alike parts", selected.len().to_string(), rows, window, cx)
    }
}

/// "3 resistors", or "3 parts" when they are of several kinds or it is not known what they are.
fn how_many(parts: &[Called]) -> String {
    let first = parts.first().and_then(|part| part.1);
    let kind = first.filter(|_| parts.iter().all(|part| part.1 == first));
    format!("{} {}", parts.len(), kind.map_or("parts".into(), plural))
}

/// The name of a kind of part as it stands in the middle of a sentence, for several of them.
fn plural(kind: &str) -> String {
    let is_short = kind.chars().all(char::is_uppercase);
    let kind = if is_short { kind.to_owned() } else { kind.to_lowercase() };
    match kind.strip_suffix("ry") {
        Some(start) => format!("{start}ries"),
        None if kind.ends_with("ch") => format!("{kind}es"),
        None => format!("{kind}s"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_of_one_kind_go_by_its_name() {
        let of = |kinds: &[Option<&'static str>]| {
            let parts: Vec<_> = kinds.iter().map(|kind| (String::new(), *kind)).collect();
            how_many(&parts)
        };
        assert_eq!(of(&[Some("Resistor"); 3]), "3 resistors");
        assert_eq!(of(&[Some("LED"); 2]), "2 LEDs");
        assert_eq!(of(&[Some("Switch"); 2]), "2 switches");
        assert_eq!(of(&[Some("Battery"); 2]), "2 batteries");
        assert_eq!(of(&[Some("Relay"); 2]), "2 relays");
        assert_eq!(of(&[Some("Resistor"), Some("Capacitor")]), "2 parts");
        assert_eq!(of(&[None, None]), "2 parts");
        assert_eq!(of(&[Some("Resistor"), None]), "2 parts");
    }
}
