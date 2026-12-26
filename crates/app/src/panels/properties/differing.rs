//! What several things say where they do not agree: how many values there are, and a list of them with who has each. One
//! click there gives it to all of them.

use std::sync::Arc;

use ecad_edit::schematic::SheetItem;
use gpui::{
    AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px,
    transparent_black,
};

use crate::{
    design::names::by_name,
    drafting::Word,
    panels::section::list_line,
    widgets::{
        row_button, row_caret,
        rows::{INSET, named},
        tip,
    },
    workspace::Workspace,
};

/// One of the values, and the names of those that have it.
#[derive(Debug, PartialEq)]
pub(super) struct Said {
    pub words: String,
    pub names: Vec<String>,
}

/// Makes everything that is selected say one thing in a field.
type Give = fn(&mut Workspace, &Arc<str>, &str, &mut Window, &mut Context<Workspace>);

/// Puts together those that say the same, in the order of their names. They come as the name of each and what it says.
pub(super) fn each_said(all: impl Iterator<Item = (String, String)>) -> Vec<Said> {
    let mut all: Vec<_> = all.collect();
    all.sort_by(|a, b| by_name(&a.0, &b.0));
    let mut said: Vec<Said> = vec![];
    for (name, words) in all {
        let place = said.iter().position(|one| one.words == words).unwrap_or_else(|| {
            let names = vec![];
            said.push(Said { words, names });
            said.len() - 1
        });
        let names = &mut said[place].names;
        // A part may have several symbols.
        if !names.contains(&name) {
            names.push(name);
        }
    }
    said
}

impl Workspace {
    /// What symbols say, by their references.
    pub(super) fn said_by(&self, symbols: &[SheetItem], word: &Word) -> Vec<Said> {
        let one = |&symbol: &SheetItem| Some((self.words_of(&Word::Reference, symbol)?, self.words_of(word, symbol)?));
        each_said(symbols.iter().filter_map(one))
    }

    /// The row of a field that differs. `more` stands at the end of the list.
    pub(super) fn differing_row(
        &self,
        field: &Arc<str>,
        said: Vec<Said>,
        give: Give,
        more: Vec<AnyElement>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = &self.theme;
        let is_open = self.opened().listed.as_ref() == Some(field);
        let button = {
            let field = field.clone();
            row_button(
                SharedString::from(format!("differing {field}")),
                field.to_string(),
                theme,
            )
            .debug_selector(|| format!("box {field}"))
            .aria_expanded(is_open)
            .child(div().flex_1().child(format!("{} different values", said.len())))
            // It is always there, and the words may reach it.
            .child(row_caret(theme).opacity(1.).bg(transparent_black()))
            .on_click(cx.listener(move |this, _, _, cx| this.list_values(&field, cx)))
        };
        let list = is_open.then(|| self.values_list(field, said, give, more, cx));
        let body = div().child(button).children(list);
        named(theme, field.to_string(), body).into_any_element()
    }

    fn values_list(
        &self,
        field: &Arc<str>,
        said: Vec<Said>,
        give: Give,
        more: Vec<AnyElement>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = &self.theme;
        let line = |k: usize, name: String, small: String| list_line(("value", k), name, small, false, 26., theme);
        let another = {
            let field = field.clone();
            line(said.len(), "Another value…".into(), String::new())
                .debug_selector(|| "another value".into())
                .on_click(cx.listener(move |this, _, _, cx| this.open_field(field.clone(), cx)))
        };
        let lines = said.into_iter().enumerate().map(|(k, Said { words, names })| {
            let field = field.clone();
            let shown = if words.is_empty() {
                "Empty".into()
            } else {
                words.clone()
            };
            let names = names.join(", ");
            // There may not be room for all of either.
            let whole = tip(theme, format!("{shown}: {names}"), String::new());
            line(k, shown, names)
                .tooltip(whole)
                .debug_selector(|| format!("value {k}"))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.list_values(&field, cx);
                    give(this, &field, &words, window, cx);
                }))
        });
        let lines: Vec<_> = lines.collect();
        div()
            .mt(px(2.))
            .mb(px(6.))
            .p(px(3.))
            .rounded(px(8.))
            .bg(theme.field)
            .children(lines)
            .child(another)
            .children(more)
            .into_any_element()
    }

    /// A row for what differs and cannot be chosen here.
    pub(super) fn plain_row(&self, name: &'static str, words: String) -> AnyElement {
        let words = div().flex().items_center().h(px(27.)).px(px(INSET)).child(words);
        named(&self.theme, name, words).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn those_that_say_the_same_stand_together() {
        let all = [("R10", "10k"), ("R4", "4k7"), ("R2", "10k"), ("R10", "10k")];
        let said = each_said(all.map(|(name, words)| (name.to_owned(), words.to_owned())).into_iter());
        let shown: Vec<_> = said.iter().map(|one| (&*one.words, one.names.join(" "))).collect();
        assert_eq!(shown, [("10k", "R2 R10".to_owned()), ("4k7", "R4".to_owned())]);
    }
}
