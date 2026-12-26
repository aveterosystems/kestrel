//! The row that says which footprint a part has: a small picture of it, its package in plain words and its library. On a
//! sheet it opens the list to choose another from.

use std::{collections::HashSet, sync::Arc};

use ecad_edit::schematic::SheetItem;
use ecad_model::Footprint;
use ecad_parts::package;
use gpui::{AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, Styled, div, prelude::*, px};

use super::fields::FieldRow;
use crate::{
    drafting::Word,
    drawings::small_footprint::picture,
    widgets::{opens, row_button, row_caret, rows::named, tip},
    workspace::Workspace,
};

/// How large the picture is, which is as high as the two lines beside it.
const PICTURE: f32 = 28.;

impl Workspace {
    /// The row for symbols, to choose another one.
    pub(super) fn footprint_row(
        &mut self,
        field: &FieldRow,
        symbols: &[SheetItem],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = self.word_of_selection(&Word::Field("Footprint".into())).flatten();
        let shown = id
            .as_deref()
            .filter(|id| !id.is_empty())
            .and_then(|id| self.picture_called(id, cx));
        let theme = self.theme.clone();
        let (name, about) = match id.as_deref() {
            None => {
                let word = Word::Field("Footprint".into());
                let all: HashSet<_> = symbols.iter().filter_map(|&s| self.words_of(&word, s)).collect();
                (format!("{} different footprints", all.len()), String::new())
            }
            Some("") => ("None yet".to_owned(), String::new()),
            Some(id) => in_words(id, symbols.len()),
        };
        let is_known = !about.is_empty();
        let full = id
            .filter(|id| !id.is_empty())
            .unwrap_or_else(|| "Choose a footprint".into());
        let button = row_button("footprint", "Footprint", &theme)
            .debug_selector(|| "box Footprint".into())
            .py(px(if is_known { 4. } else { 0. }))
            .pr(px(1.))
            .children(shown.map(|picture| picture.size(px(PICTURE))))
            .child(texts(name, about, &theme).when(!is_known, |s| s.text_color(theme.ink3)))
            .child(row_caret(&theme).bottom(px(if is_known { 5. } else { 6. })))
            .tooltip(tip(&theme, full, String::new()));
        let button = opens(button, cx, |this, at, window, cx| {
            this.open_footprints(at, window, cx);
        });
        // Beside the caret and on the line of the library, which is short, so that nothing covers the package.
        let end = self
            .field_end(field, symbols, cx)
            .top_auto()
            .bottom(px(1.))
            .right(px(20.))
            .h(px(22.));
        let end = is_known.then_some(end);
        named(&theme, "Footprint", div().relative().child(button).children(end)).into_any_element()
    }

    /// The same for a part of the board, whose footprint is what is seen there, or for so many parts that all have it.
    pub(super) fn own_footprint_row(&self, footprint: &Arc<Footprint>, of: usize) -> AnyElement {
        let theme = &self.theme;
        let (name, about) = in_words(&footprint.library, of);
        let body = div()
            .id("footprint")
            .flex()
            .items_center()
            .gap(px(6.))
            .pl(px(7.))
            .pr(px(1.))
            .py(px(4.))
            .child(self.part_picture(footprint.clone()).size(px(PICTURE)))
            .child(texts(name, about, theme))
            .tooltip(tip(theme, footprint.library.to_string(), String::new()));
        named(theme, "Footprint", div().child(body)).into_any_element()
    }

    /// The footprint of that library and name as it is on the board, or else as the libraries have it once it is read.
    fn picture_called(&mut self, id: &str, cx: &mut Context<Self>) -> Option<Div> {
        let part = self.selected_parts().first().copied().filter(|_| self.design.has_board);
        let own = part.and_then(|part| self.design.board.footprints.get(part));
        match own {
            Some(own) if *own.library == *id => Some(self.part_picture(own.clone())),
            _ => {
                let read = self.library_footprint(id, cx)?;
                Some(picture(Some(read), self.small_inks()))
            }
        }
    }
}

/// The package with its pitch, and below it the library, or that so many parts all have it.
fn in_words(id: &str, of: usize) -> (String, String) {
    let (name, long) = package(id);
    let library = id.split_once(':').map_or("In no library", |(library, _)| library);
    let about = if of > 1 {
        format!("Same for all {of}")
    } else {
        library.to_owned()
    };
    // A figure stays on one line with its unit.
    let name = long.map_or(name.clone(), |long| format!("{name}, {long}"));
    (name.replace(" mm", "\u{a0}mm"), about)
}

fn texts(name: String, about: String, theme: &crate::theme::Theme) -> Div {
    let has_more = !about.is_empty();
    // A pitch at the end is worth another line, and more where the panel is narrow.
    let name = div()
        .whitespace_normal()
        .line_clamp(5)
        .line_height(px(16.))
        .when(has_more, |s| s.font_weight(FontWeight::MEDIUM))
        .child(name);
    div().flex_1().min_w_0().child(name).when(has_more, |s| {
        s.child(div().truncate().text_size(px(11.5)).text_color(theme.ink3).child(about))
    })
}
