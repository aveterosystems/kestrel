//! Turning the names of parts on and off, group by group or one by one.

use gpui::{AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px};

use crate::{
    panels::section::list_row,
    part_names::{all_or_none, groups::NamesBy},
    widgets::{Seg, chip, choice, mixed_switch, seg, tick},
    workspace::Workspace,
};

impl Workspace {
    /// The section of the board's properties.
    pub(crate) fn part_names_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.design.facts.part_list.is_empty() {
            return None;
        }
        let shown = self.board_shows.extras.contains("refs");
        let all = tick("names-shown", "Show on the board", shown, &self.theme)
            .on_click(cx.listener(|this, _, _, cx| this.show_extra("refs", cx)))
            .into_any_element();
        let mut body = vec![all];
        if shown {
            body.push(self.names_by(cx));
            body.extend((0..self.part_names.groups.len()).map(|n| self.names_group(n, cx)));
        }
        Some(self.section("Part names", "", body, window, cx))
    }

    fn names_by(&self, cx: &mut Context<Self>) -> AnyElement {
        let names = NamesBy::ALL.map(|(_, name)| choice(name)).into();
        let on = NamesBy::ALL.iter().position(|(by, _)| *by == self.part_names.by);
        let by = seg("names-by", Seg::Wide, names, on, &self.theme, cx, |this, i, _, cx| {
            this.part_names.by = NamesBy::ALL[i].0;
            this.part_names.open = None;
            this.fill_part_names();
            cx.notify();
        });
        div()
            .py(px(5.))
            .child(by.aria_label("Part names by"))
            .into_any_element()
    }

    /// A group with a switch for all of its names, and its parts below it while it is open.
    fn names_group(&self, n: usize, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let group = &self.part_names.groups[n];
        let parts = group.parts.iter().map(|&part| &self.design.board.footprints[part]);
        let shown = parts.clone().filter(|part| self.part_names.shows(part)).count();
        let is_on = all_or_none(parts.map(|part| self.part_names.shows(part)));
        let is_open = self.part_names.open.as_ref() == Some(&group.name);
        let name = group.name.clone();
        let row = list_row(("names-group", n), &name, false, self.row_height(), theme)
            .debug_selector(|| format!("names {name}"))
            .aria_expanded(is_open)
            .flex_1()
            .min_w_0()
            .child(div().relative().flex_1().min_w_0().truncate().child(name.clone()))
            .child(
                div()
                    .relative()
                    .flex_none()
                    .text_size(px(11.5))
                    .text_color(theme.ink3)
                    .child(format!("{shown} of {}", group.parts.len())),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                let name = this.part_names.groups.get(n).map(|group| group.name.clone());
                this.part_names.open = name.filter(|_| !is_open);
                cx.notify();
            }));
        let knob = mixed_switch(("names-switch", n), format!("Names in {name}"), is_on, theme)
            .debug_selector(|| format!("names switch {name}"))
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(parts) = this.part_names.groups.get(n).map(|group| group.parts.clone()) {
                    this.turn_names(&parts, cx);
                }
            }));
        let line = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .ml(px(-9.))
            .child(row)
            .child(knob);
        let parts = is_open.then(|| self.names_of_group(n, cx));
        div().child(line).children(parts).into_any_element()
    }

    fn names_of_group(&self, n: usize, cx: &mut Context<Self>) -> AnyElement {
        let chips = self.part_names.groups[n].parts.iter().map(|&part| {
            let footprint = &self.design.board.footprints[part];
            let name = footprint.reference().to_owned();
            chip(
                SharedString::from(format!("name of {name}")),
                name.clone(),
                Some(self.part_names.shows(footprint)),
                &self.theme,
            )
            .debug_selector(|| format!("name of {name}"))
            .flex_none()
            .px(px(7.))
            .on_click(cx.listener(move |this, _, _, cx| this.turn_names(&[part], cx)))
        });
        div()
            .flex()
            .flex_wrap()
            .gap(px(4.))
            .pt(px(3.))
            .pb(px(8.))
            .children(chips)
            .into_any_element()
    }
}
