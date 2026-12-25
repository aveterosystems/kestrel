//! What is asked above the part on show: whether a part out of a zip is wanted, and whether KiCad may know of it.

use gpui::{
    AnyElement, Context, Div, FontWeight, HighlightStyle, ParentElement, Styled, StyledText, div, prelude::*, px,
};

use crate::{
    parts::{
        Choosing,
        importing::Import,
        view::{Room, choices::Choice},
    },
    widgets::{button, chooser, main_button},
    workspace::Workspace,
};

impl Workspace {
    pub(super) fn part_banner(&self, cx: &mut Context<Self>) -> Option<Div> {
        let theme = &self.theme;
        let body = if let Some(import) = &self.parts.import {
            let symbols = (import.supplied.symbols.len() > 1).then(|| self.symbol_chooser(import, cx));
            div()
                .debug_selector(|| "import".into())
                .child(import_text(import))
                .children(symbols)
        } else if self.parts.asks_kicad {
            let text = "KiCad does not know the library of your own parts yet. It can go on KiCad’s list of libraries. \
                 A copy of the list as it is now stays beside it.";
            let no = button("not in kicad", "Not now", theme)
                .debug_selector(|| "not in kicad".into())
                .on_click(cx.listener(|this, _, _, cx| this.answer_for_kicad(false, cx)));
            let yes = main_button("in kicad", "Add it to the list", theme)
                .debug_selector(|| "in kicad".into())
                .on_click(cx.listener(|this, _, _, cx| this.answer_for_kicad(true, cx)));
            let buttons = div().flex().justify_end().gap(px(6.)).child(no).child(yes);
            div().child(text).child(buttons)
        } else {
            return None;
        };
        let banner = body.flex().flex_col().flex_none().gap(px(8.)).mb(px(12.));
        Some(banner.px(px(12.)).py(px(8.)).rounded(px(9.)).bg(theme.raised))
    }

    /// Which symbol of the zip is on show, when it holds several.
    fn symbol_chooser(&self, import: &Import, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let short = |id: &str| id.split_once(':').map_or(id, |(_, name)| name).to_owned();
        let name = |n: usize| {
            import
                .supplied
                .symbols
                .get(n)
                .map_or_else(String::new, |symbol| short(&symbol.id))
        };
        let shown = chooser("symbol", "Symbol", name(import.choice.symbol), theme)
            .debug_selector(|| "part symbol".into())
            .w_full()
            .h(px(27.))
            .px(px(9.))
            .justify_between()
            .rounded(px(7.))
            .bg(theme.field)
            .shadow(theme.edge())
            .on_click(cx.listener(|this, _, window, cx| this.toggle_choosing(Choosing::Symbol, window, cx)));
        let list = (self.parts.choosing == Some(Choosing::Symbol)).then(|| {
            let rows = (0..import.supplied.symbols.len()).map(|n| Choice {
                name: name(n).into(),
                small: "".into(),
                is_on: n == import.choice.symbol,
            });
            self.choices(rows.collect(), None, false, cx, |this, n, cx| {
                this.choose_import_symbol(n, cx)
            })
        });
        div().relative().child(shown).children(list)
    }

    /// The buttons for a part out of a zip, in place of those for placing.
    pub(super) fn import_buttons(&self, room: Room, cx: &mut Context<Self>) -> Option<[AnyElement; 2]> {
        let import = self.parts.import.as_ref()?;
        let theme = &self.theme;
        let name = if import.taken.is_empty() {
            "Add to my parts"
        } else {
            "Replace"
        };
        let no = room
            .shaped(button("leave import", "Cancel", theme))
            .debug_selector(|| "leave import".into())
            .on_click(cx.listener(|this, _, _, cx| this.leave_import(cx)));
        let yes = room
            .shaped(main_button("keep import", name, theme))
            .debug_selector(|| "keep import".into())
            .when(room.is_panel(), |s| s.flex_1())
            .on_click(cx.listener(|this, _, window, cx| this.keep_import(window, cx)));
        Some([no.into_any_element(), yes.into_any_element()])
    }
}

fn import_text(import: &Import) -> StyledText {
    let file = &import.file;
    let text = if import.taken.is_empty() {
        let supplied = &import.supplied;
        let kinds = [
            (supplied.symbols.len(), "symbol"),
            (supplied.footprints.len(), "footprint"),
            (supplied.models.len(), "3D model"),
        ];
        let kinds = kinds.iter().filter(|(count, _)| *count > 0);
        let kinds: Vec<_> = kinds.map(|(count, what)| counted(*count, what)).collect();
        format!("{file} holds {}. Look at it, then add the part.", listed(&kinds))
    } else {
        format!("{file}: my parts already have {}. Replace that?", listed(&import.taken))
    };
    let bold = HighlightStyle {
        font_weight: Some(FontWeight::SEMIBOLD),
        ..Default::default()
    };
    StyledText::new(text).with_highlights([(0..file.len(), bold)])
}

fn counted(count: usize, what: &str) -> String {
    if count == 1 {
        format!("a {what}")
    } else {
        format!("{count} {what}s")
    }
}

/// Such as “a symbol, a footprint and a 3D model”.
fn listed(all: &[String]) -> String {
    match all {
        [first @ .., last] if !first.is_empty() => format!("{} and {last}", first.join(", ")),
        _ => all.concat(),
    }
}

#[cfg(test)]
mod tests {
    use super::{counted, listed};

    #[test]
    fn what_a_zip_holds_is_said_in_a_sentence() {
        let all = [counted(1, "symbol"), counted(3, "footprint"), counted(1, "3D model")];
        assert_eq!(listed(&all), "a symbol, 3 footprints and a 3D model");
        assert_eq!(listed(&all[..1]), "a symbol");
    }
}
