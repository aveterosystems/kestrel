//! The parts that were found, with a small picture of the footprint of each.

use ecad_parts::SymbolPlace;
use gpui::{
    AnyElement, Context, Div, FontWeight, HighlightStyle, IntoElement, ParentElement, Role, SharedString, Styled,
    StyledText, UnderlineStyle, div, prelude::*, px, uniform_list,
};
use gpui_base::Scrollbar;

use crate::{
    drawings::small_footprint,
    parts::{finding::Shelf, view::Room},
    widgets::{glide_row, link, plate, press, ring, wash},
    workspace::Workspace,
};

const LINE: f32 = 48.;
/// The space at each side of a line.
const SIDE: f32 = 6.;

impl Workspace {
    pub(super) fn parts_list(&mut self, room: Room, cx: &mut Context<Self>) -> Div {
        let count = self.parts.rows.places.len();
        let body = if self.parts.shows_notes {
            self.library_notes()
        } else if count == 0 {
            self.empty_list(cx)
        } else {
            self.filled_list(count, room, cx)
        };
        div()
            .flex()
            .flex_col()
            .min_h_0()
            .child(body)
            .children(self.notes_line(cx))
    }

    fn filled_list(&mut self, count: usize, room: Room, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme.clone();
        let (scroll, focus) = (self.parts.scroll.clone(), ring(&theme));
        let list = uniform_list(
            "part list",
            count,
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                let places = this.parts.rows.places.get(range.clone()).unwrap_or_default().to_vec();
                this.need_thumbs(&places, cx);
                let rows = places.into_iter().zip(range);
                rows.filter_map(|(at, n)| this.part_row(n, at, room, cx))
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&scroll)
        .size_full();
        div()
            .id("part rows")
            .role(Role::ListBox)
            .aria_label("Parts")
            .relative()
            .flex_1()
            .min_h_0()
            .mt(px(if room.is_panel() { 0. } else { 8. }))
            .track_focus(&self.parts.focus)
            .tab_index(0)
            .focus_visible(move |s| s.shadow(focus))
            .child(glide_row(
                self.parts.chosen_row(),
                LINE,
                SIDE,
                scroll.clone(),
                plate(&theme, theme.pick, 9., false),
            ))
            .child(list)
            .child(div().absolute().inset_0().child(Scrollbar::vertical(&scroll)))
            .into_any_element()
    }

    fn part_row(&self, n: usize, at: SymbolPlace, room: Room, cx: &mut Context<Self>) -> Option<AnyElement> {
        let search = self.parts.search.as_ref()?;
        let (library, entry) = search.index.symbol(at)?;
        let theme = &self.theme;
        let is_on = self.parts.at == Some(at);
        let name: SharedString = entry.name.to_string().into();
        let thumb = self.parts.thumbs.of(at).cloned().unwrap_or_default();
        let quiet = if is_on { theme.ink2 } else { theme.ink3 };
        let words = self.inputs.parts.read(cx).value().to_string();
        // Under this heading it matters more which parts of the project it is.
        let uses = self.parts.used.symbols.get(&*library.id(entry));
        let about = match uses.filter(|_| self.parts.shelf == Shelf::Project) {
            Some(uses) => uses.references.join(", ").into(),
            None => SharedString::from(entry.description.to_string()),
        };
        let texts = div()
            .relative()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .truncate()
                    .child(self.with_found(name.clone(), &words)),
            )
            .child(div().text_size(px(12.)).text_color(quiet).truncate().child(about));
        let label = name.clone();
        let row = press(("part", n), name, theme)
            .role(Role::ListBoxOption)
            .aria_selected(is_on)
            .debug_selector(move || format!("part {label}"))
            .tab_stop(false)
            .w_full()
            .h(px(LINE))
            .pl(px(7.))
            .pr(px(10.))
            .gap(px(10.))
            .rounded(px(9.))
            .when(is_on, |s| s.text_color(theme.pick_ink))
            .when(!is_on, |s| s.child(wash(theme.raised, 9.)))
            .child(small_footprint::picture(thumb.footprint, self.small_inks()))
            .child(texts)
            .when(!room.is_panel() && !thumb.name.is_empty(), |s| {
                let tag = div().relative().flex_none().max_w(px(92.)).truncate();
                s.child(tag.text_size(px(12.)).text_color(quiet).child(thumb.name))
            })
            .on_click(cx.listener(move |this, e: &gpui::ClickEvent, window, cx| {
                this.parts.focus.focus(window, cx);
                if this.parts.at != Some(at) {
                    this.choose_part(Some(at), cx);
                }
                if e.click_count() == 2 {
                    this.place_part(window, cx);
                }
            }));
        Some(div().px(px(SIDE)).child(row).into_any_element())
    }

    /// A name with the letters that were searched for marked.
    fn with_found(&self, name: SharedString, words: &str) -> StyledText {
        let theme = &self.theme;
        let style = if theme.dark {
            HighlightStyle::color(theme.gold_text)
        } else {
            HighlightStyle {
                underline: Some(UnderlineStyle {
                    thickness: px(1.),
                    ..Default::default()
                }),
                ..Default::default()
            }
        };
        let marks = found_in(&name, words).into_iter().map(move |range| (range, style));
        StyledText::new(name).with_highlights(marks)
    }

    fn empty_list(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let words = self.inputs.parts.read(cx).value().trim().to_owned();
        let shelf = self.parts.shelf;
        let text = if self.parts.search.is_none() {
            "Reading the libraries…".to_owned()
        } else if !words.is_empty() {
            format!("Nothing here matches “{words}”.")
        } else {
            let text = match shelf {
                Shelf::Recent => "Parts you place are listed here.",
                Shelf::Starred => "Star a part to keep it here.",
                Shelf::Project => "The schematic of this project has no parts from your libraries.",
                Shelf::Mine => "Parts you import are kept here. Drop a zip from a part site anywhere on this window.",
                Shelf::All => "No libraries were found. They come with KiCad.",
                Shelf::Kind(_) => "Nothing here.",
            };
            text.to_owned()
        };
        let widen = (!words.is_empty() && shelf != Shelf::All).then(|| {
            link("search all", "Search all parts", theme)
                .debug_selector(|| "search all parts".into())
                .on_click(cx.listener(|this, _, _, cx| this.open_shelf(Shelf::All, cx)))
        });
        div()
            .flex_1()
            .min_h_0()
            .px(px(14.))
            .py(px(14.))
            .flex()
            .flex_col()
            .items_start()
            .gap(px(4.))
            .text_color(theme.ink2)
            .child(text)
            .children(widen)
            .into_any_element()
    }

    /// Says below the list that some libraries could not be read, and shows which when it is pressed.
    fn notes_line(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let notes = &self.parts.search.as_ref()?.index.notes;
        let text = match (self.parts.shows_notes, notes.len()) {
            (_, 0) => return None,
            (true, _) => "Back to the parts".to_owned(),
            (false, 1) => "Something could not be read".to_owned(),
            (false, n) => format!("{n} things could not be read"),
        };
        let line = link("library notes", text, &self.theme)
            .debug_selector(|| "library notes".into())
            .on_click(cx.listener(|this, _, _, cx| {
                this.parts.shows_notes = !this.parts.shows_notes;
                cx.notify();
            }));
        let line = div().flex_none().px(px(14.)).py(px(6.)).text_size(px(12.)).child(line);
        Some(line.into_any_element())
    }

    fn library_notes(&mut self) -> AnyElement {
        let scroll = self.scroll("library notes");
        let notes = self.parts.search.as_ref().map(|search| search.index.notes.clone());
        let notes = notes.unwrap_or_default().into_iter();
        let list = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .px(px(14.))
            .py(px(14.))
            .text_color(self.theme.ink2)
            .children(notes.map(|note| div().child(note)));
        div()
            .id("notes")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .child(list)
            .into_any_element()
    }
}

/// Where the words are in a name, in order and without one lying over another.
fn found_in(name: &str, words: &str) -> Vec<std::ops::Range<usize>> {
    // Only plain letters change here, so that places stay the same.
    let (name, words) = (name.to_ascii_lowercase(), words.to_ascii_lowercase());
    let mut found: Vec<_> = words
        .split_whitespace()
        .filter_map(|word| name.find(word).map(|at| at..at + word.len()))
        .collect();
    found.sort_by_key(|range| (range.start, range.end));
    let mut end = 0;
    found.retain(|range| {
        let is_free = range.start >= end;
        end = if is_free { range.end } else { end };
        is_free
    });
    found
}

#[cfg(test)]
mod tests {
    use super::found_in;

    #[test]
    fn found_letters_are_marked_once() {
        assert_eq!(found_in("LM358-N", "lm 358"), [0..2, 2..5]);
        assert_eq!(found_in("LM358-N", "lm35 358 n"), [0..4, 6..7]);
        assert_eq!(found_in("Ω_R", "r _"), [2..3, 3..4]);
        assert!(found_in("LM358", "amplifier").is_empty());
    }
}
