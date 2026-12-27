//! What the circuit needs of a part, in Properties.

use gpui::{AnyElement, Context, FontWeight, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use super::{Listed, choosing::Word};
use crate::{
    checks::marks::severity_mark,
    panels::section::list_line,
    widgets::{
        link,
        rows::{pairs, row},
    },
    workspace::Workspace,
};

/// How many of a part are listed. The table has them all.
const MOST: usize = 12;

impl Workspace {
    /// The one that is looked at in full, and all of a single part. `None` where there is nothing to say.
    pub(crate) fn layout_needs_section(
        &mut self,
        parts: &[usize],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        self.follow_layout_needs(cx);
        let list = self.layout_needs.list.clone()?;
        let mut body: Vec<AnyElement> = self
            .chosen_need()
            .map(|chosen| self.need_in_full(chosen, cx))
            .into_iter()
            .collect();
        let mut missed = 0;
        if let [part] = parts {
            let own: Vec<_> = list
                .iter()
                .enumerate()
                .filter(|(_, one)| one.parts.contains(part))
                .collect();
            missed = own.iter().filter(|(_, one)| one.is_missed()).count();
            let rows = own.iter().take(MOST).map(|(row, one)| self.need_line(*row, one, cx));
            body.push(Self::wide_rows(rows.collect()));
            if own.len() > MOST {
                let more = format!("And {} more, listed under Checks.", own.len() - MOST);
                body.push(
                    div()
                        .mt(px(6.))
                        .text_color(self.theme.ink3)
                        .child(more)
                        .into_any_element(),
                );
            }
            body.push(self.command_link("addneed", "Add a layout need", cx));
        } else if body.is_empty() {
            return None;
        }
        let note = if missed > 0 {
            format!("{missed} not met")
        } else {
            String::new()
        };
        Some(self.section("Layout needs", note, body, window, cx))
    }

    fn need_line(&self, row: usize, one: &Listed, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let on = self.is_chosen_need(row);
        let [actual, _] = one.figures(self.unit());
        let small = if one.is_wrong { "Not needed".to_owned() } else { actual };
        list_line(
            ("need", row),
            one.name.clone(),
            small,
            on,
            self.row_height(),
            &self.theme,
        )
        .when(one.is_missed(), |s| {
            s.child(severity_mark(ecad_model::Severity::Warning, &self.theme))
        })
        .on_click(cx.listener(move |this, _, _, cx| this.choose_need(row, cx)))
    }

    fn need_in_full(&self, one: &Listed, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let [actual, needs] = one.figures(self.unit());
        let ink = match one.judged.met {
            _ if one.is_wrong => theme.ink3,
            Some(false) => theme.err,
            Some(true) => theme.ok,
            None => theme.ink,
        };
        let actual = div().font_weight(FontWeight::MEDIUM).text_color(ink).child(actual);
        let rows = vec![
            ("Actual".into(), actual.into_any_element()),
            row("Needs", needs),
            row("Source", one.source()),
        ];
        let word = Word::on(one);
        let key = one.need.ask.key();
        let say = link("sayofneed", word.name(), theme).on_click(cx.listener(move |this, _, _, cx| {
            if let Some(key) = key.clone() {
                this.say_of_need(word, key, cx);
            }
        }));
        div()
            .pb(px(8.))
            .child(div().font_weight(FontWeight::MEDIUM).child(one.name.clone()))
            .child(pairs(theme, rows))
            .when(!one.need.reason.is_empty(), |s| {
                s.child(div().mt(px(4.)).child(one.need.reason.clone()))
            })
            .child(div().mt(px(4.)).flex().child(say))
            .into_any_element()
    }
}
