//! The line that is worked on, in the properties panel.

use ecad_fab::Column;
use ecad_model::Side;
use gpui::{
    AnyElement, ClickEvent, Context, Div, IntoElement, ParentElement, Stateful, Styled, Window, div, prelude::*, px,
    relative,
};

use super::side_name;
use crate::{
    panels::section::list_line,
    widgets::{
        EASE, Seg, button, choice, eased, main_button,
        rows::{pairs, row},
        seg, tick_box, tip,
    },
    workspace::{Selection, View, Workspace},
};

impl Workspace {
    /// `None` when no board is built, and when what is selected is not on its list.
    pub(crate) fn assembly_properties(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Vec<AnyElement>> {
        let side = self.assembly.as_ref()?.side;
        let is_shown = matches!(self.selection, Selection::Nothing | Selection::Parts(_));
        if !is_shown || self.view == View::Simulate {
            return None;
        }
        self.list_parts();
        let line = self.line_at();
        if line.is_none() && !self.selected_parts().is_empty() {
            return None;
        }
        let about = format!("{} on the {}", self.progress_in_words()?, side_name(side));
        let done = self.head_commands(&[("assemble", "End hand assembly")], cx);
        let mut out = vec![
            self.heading("Hand assembly", about, done),
            self.progress_bar(window, cx),
            self.side_choice(side, cx),
        ];
        let Some(line) = line else { return Some(out) };
        let note = format!("{} of {}", line + 1, self.bom.list.lines.len());
        let about = self.line_facts(line, cx);
        out.push(self.section("Line", note, about, window, cx));
        let (parts, note) = self.line_parts(line, cx);
        out.push(self.section("Parts to place", note, parts, window, cx));
        Some(out)
    }

    fn progress_bar(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (done, all) = self.placed().count(&self.design.board, &self.bom.list);
        let share = done as f32 / all.max(1) as f32;
        let share = eased("placed so far", share, 260, EASE, window, cx).clamp(0., 1.);
        let bar = div().h_full().rounded(px(3.)).bg(self.theme.act).w(relative(share));
        div()
            .mx(px(14.))
            .mb(px(12.))
            .h(px(6.))
            .rounded(px(3.))
            .bg(self.theme.line)
            .child(bar)
            .into_any_element()
    }

    fn side_choice(&self, side: Side, cx: &mut Context<Self>) -> AnyElement {
        let sides = [Side::Top, Side::Bottom];
        let on = sides.iter().position(|one| *one == side);
        let names = vec![choice("Top"), choice("Bottom")];
        let choice = seg(
            "built side",
            Seg::Wide,
            names,
            on,
            &self.theme,
            cx,
            move |this, i, window, cx| {
                this.focus.focus(window, cx);
                this.build_side(sides[i], cx);
            },
        );
        div().px(px(14.)).pb(px(8.)).child(choice).into_any_element()
    }

    /// What the line says in every column, and the buttons to go on.
    fn line_facts(&self, line: usize, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let list = &self.bom.list;
        let texts = &list.lines[line].texts;
        let columns = list.columns.iter().zip(texts);
        // The parts have a list of their own.
        let facts = columns.filter(|(column, text)| column.column != Column::References && !text.is_empty());
        let rows = facts
            .map(|(column, text)| row(column.title.clone(), text.clone()))
            .collect();
        let steps = [("prevline", "Previous"), ("nextline", "Next")];
        let steps = steps.map(|(id, name)| self.step_button(button(id, name, &self.theme), id, cx));
        let tick = main_button("tickline", self.tick_words(line), &self.theme);
        let tick = self.step_button(tick, "tickline", cx);
        let buttons = div().mt(px(10.)).flex().flex_wrap().gap(px(5.));
        let buttons = buttons.child(tick).children(steps).into_any_element();
        vec![pairs(&self.theme, rows), buttons]
    }

    /// What ticking would do now.
    fn tick_words(&self, line: usize) -> String {
        let line = &self.bom.list.lines[line];
        let selected = self.selected_parts();
        let picked = line
            .parts
            .iter()
            .zip(&line.references)
            .filter(|(part, _)| selected.contains(&(**part as usize)));
        let (parts, names): (Vec<u32>, Vec<&String>) = picked.map(|(part, name)| (*part, name)).unzip();
        let what = match names[..] {
            [name] if line.parts.len() > 1 => name,
            _ => "",
        };
        let is_placed = !parts.is_empty() && self.placed().left(&self.design.board, &parts).is_empty();
        let words = if is_placed { "Not placed" } else { "Placed" };
        if what.is_empty() {
            words.to_owned()
        } else {
            format!("{what} {}", words.to_lowercase())
        }
    }

    /// Makes a button run a command. The mouse leaves the keyboard with the drawing, where the keys to go on work.
    fn step_button(&self, button: Stateful<Div>, id: &'static str, cx: &mut Context<Self>) -> Stateful<Div> {
        let about = match id {
            "prevline" => "Previous line",
            "nextline" => "Next line",
            _ => "Tick off the selection and go to the next line",
        };
        button
            .debug_selector(|| id.into())
            .tooltip(tip(&self.theme, about, self.keys.text(id)))
            .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                if !matches!(e, ClickEvent::Keyboard(_)) {
                    this.focus.focus(window, cx);
                }
                this.run(id, window, cx);
            }))
    }

    /// The parts of a line, each with a box to tick, and how many are placed.
    fn line_parts(&self, line: usize, cx: &mut Context<Self>) -> (Vec<AnyElement>, String) {
        let board = &self.design.board;
        let line = &self.bom.list.lines[line];
        let left = self.placed().left(board, &line.parts);
        let selected = self.selected_parts();
        let rows = line.parts.iter().zip(&line.references).take(MOST).map(|(&part, name)| {
            let is_placed = !left.contains(&part);
            let on = selected.len() == 1 && selected[0] == part as usize;
            let small = if is_placed { "Placed" } else { "" };
            let mark = tick_box(
                ("tick part", part as usize),
                format!("{name} is placed"),
                Some(is_placed),
                &self.theme,
            )
            .on_click(cx.listener(move |this, _, _, cx| this.tick_parts(&[part], cx)));
            let name = list_line(
                ("part to place", part as usize),
                name.clone(),
                small,
                on,
                25.,
                &self.theme,
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.focus.focus(window, cx);
                this.select(Selection::Parts(vec![part as usize]), false, cx);
            }));
            div()
                .flex()
                .items_center()
                .gap(px(4.))
                .child(mark)
                .child(div().flex_1().min_w_0().child(name))
                .into_any_element()
        });
        let mut rows: Vec<AnyElement> = rows.collect();
        if line.parts.len() > MOST {
            let more = format!("And {} more, highlighted on the board.", line.parts.len() - MOST);
            rows.push(
                div()
                    .mt(px(6.))
                    .text_color(self.theme.ink3)
                    .child(more)
                    .into_any_element(),
            );
        }
        let all = line.parts.len();
        (rows, format!("{} of {all} placed", all - left.len()))
    }
}

/// How many parts of a line are listed.
const MOST: usize = 200;
