//! The part that is chosen: what it is, how it looks, whether it fits together, and what can be done with it.

use std::collections::HashMap;

use gpui::{
    AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, Role, Stateful, Styled, Window, div, prelude::*,
    px,
};

use crate::{
    overlays::INSET,
    parts::{
        Choosing,
        chosen::Part,
        view::{choices::Choice, shaped},
    },
    widgets::{button, chooser, field, icon_button, icons, main_button, tip},
    workspace::Workspace,
};

/// With more footprints than this there is a field to search them.
const FEW: usize = 12;

impl Workspace {
    pub(super) fn part_details(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let whole = div()
            .flex()
            .flex_col()
            .min_w_0()
            .min_h_0()
            .pl(px(16.))
            .pr(px(INSET))
            .py(px(14.));
        if self.parts.part.is_none() {
            return whole;
        }
        let heading = self.chosen_heading(cx);
        let stage = self.part_stage(cx);
        let facts = self.part_facts(window, cx);
        let checks = self.part_checks(cx);
        let buttons = self.part_buttons(cx);
        whole
            .children(self.part_banner(cx))
            .children(heading)
            .child(stage)
            .children(facts)
            .children(checks)
            .children(buttons)
    }

    fn chosen_heading(&self, cx: &mut Context<Self>) -> Option<Div> {
        let part = self.parts.part.as_ref()?;
        let theme = &self.theme;
        let (size, high) = (18., 25.);
        let about = match &*part.description {
            "" => "No description".to_owned(),
            text => text.to_owned(),
        };
        let texts = div()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .debug_selector(|| "part name".into())
                    .text_size(px(size))
                    .line_height(px(high))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(part.name().to_owned()),
            )
            .child(div().text_color(theme.ink2).line_clamp(2).child(about));
        Some(
            div()
                .flex()
                .flex_none()
                .items_start()
                .gap(px(10.))
                .child(texts)
                .children(self.parts.import.is_none().then(|| self.star_button(part, cx))),
        )
    }

    fn star_button(&self, part: &Part, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = &self.theme;
        let is_on = self.is_starred(&part.id);
        let (name, body) = if is_on {
            ("Take the star off", icons::STAR_FULL)
        } else {
            ("Star this part", icons::STAR)
        };
        icon_button("star", name, body, false, theme)
            .debug_selector(|| "star part".into())
            .aria_selected(is_on)
            .when(is_on, |s| s.text_color(theme.act))
            .tooltip(tip(theme, name, String::new()))
            .on_click(cx.listener(|this, _, _, cx| this.star_part(cx)))
    }

    /// Its footprint, which can be another one, its size and its library.
    fn part_facts(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let theme = self.theme.clone();
        let part = self.parts.part.as_ref()?;
        let named = part.footprint.as_deref()?;
        let (short, many) = (without_library(named).to_owned(), part.footprints.len() > 1);
        let size = part.body.as_ref().map(|_| {
            let unit = self.unit();
            format!(
                "{} × {}",
                unit.show(part.size.0 as f64, 2),
                unit.full(part.size.1 as f64, 2)
            )
        });
        let library_name = part.library().replace('_', " ");
        let value = if many {
            let shown = chooser("footprint", "Footprint", short, &theme)
                .debug_selector(|| "part footprint".into())
                .w_full()
                .h(px(27.))
                .px(px(9.))
                .justify_between()
                .rounded(px(7.))
                .bg(theme.field)
                .shadow(theme.edge())
                .on_click(cx.listener(|this, _, window, cx| this.toggle_choosing(Choosing::Footprint, window, cx)));
            let is_open = self.parts.choosing == Some(Choosing::Footprint);
            let list = is_open.then(|| self.footprint_choices(window, cx));
            div().relative().child(shown).children(list)
        } else {
            div().truncate().text_color(theme.ink).child(short)
        };
        let label = div().flex_none().text_color(theme.ink3).child("Footprint");
        let library = div().flex_none().max_w(px(150.)).truncate();
        let library = library.text_color(theme.ink3).child(library_name);
        let first = div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(9.))
            .child(label)
            .child(value.flex_1().min_w_0());
        Some(
            div()
                .flex()
                .flex_none()
                .items_center()
                .h(px(27.))
                .gap(px(16.))
                .text_color(theme.ink2)
                .whitespace_nowrap()
                .child(first)
                .children(size.map(|size| div().flex_none().child(size)))
                .child(library),
        )
    }

    /// The footprints it can have, those that hold all the words in the field if there is one.
    fn footprint_choices(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(part) = &self.parts.part else {
            return div().into_any_element();
        };
        let has_field = part.footprints.len() > FEW;
        let ask = self.inputs.part_footprint.read(cx).value().to_lowercase();
        let found = |id: &&String| {
            let name = id.to_lowercase();
            !has_field || ask.split_whitespace().all(|word| name.contains(word))
        };
        let ids: Vec<String> = part.footprints.iter().filter(found).cloned().collect();
        let rows = footprint_lines(&ids, part.footprint.as_deref());
        let top = has_field.then(|| field(&self.inputs.part_footprint, &self.theme, window, cx).mb(px(6.)));
        self.choices(rows, top, true, cx, move |this, n, cx| {
            if let Some(id) = ids.get(n) {
                this.choose_footprint(id.clone(), cx);
            }
        })
    }

    fn part_buttons(&self, cx: &mut Context<Self>) -> Option<Div> {
        let part = self.parts.part.as_ref()?;
        let theme = &self.theme;
        let sheet = web_address(&part.datasheet).map(|address| {
            shaped(button("datasheet", "Datasheet", theme))
                .role(Role::Link)
                .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&address)))
        });
        if let Some(buttons) = self.import_buttons(cx) {
            return Some(row_of_buttons().children(sheet).children(buttons));
        }
        let name = if self.places_in_sheet() {
            "Place in the schematic"
        } else {
            "Place on the board"
        };
        let why = self.why_not_place();
        let place = shaped(main_button("place", name, theme))
            .debug_selector(|| "place part".into())
            .when_some(why, |s, why| s.opacity(0.5).tooltip(tip(theme, why, String::new())))
            .on_click(cx.listener(|this, _, window, cx| this.place_part(window, cx)));
        let edit = part.footprint.clone().map(|name| {
            shaped(button("edit-footprint", "Edit footprint", theme)).on_click(cx.listener(
                move |this, _, window, cx| {
                    this.close_overlay(window, cx);
                    this.edit_footprint(name.clone(), window, cx);
                },
            ))
        });
        let id = part.id.clone();
        let symbol =
            shaped(button("edit-symbol", "Edit symbol", theme)).on_click(cx.listener(move |this, _, window, cx| {
                // The editor takes the window's middle, which the parts library would hide.
                this.close_overlay(window, cx);
                this.edit_symbol(id.clone(), window, cx);
            }));
        Some(
            row_of_buttons()
                .children(sheet)
                .child(symbol)
                .children(edit)
                .child(place),
        )
    }
}

fn row_of_buttons() -> Div {
    div().flex().flex_none().justify_end().gap(px(6.)).mt(px(10.))
}

/// The lines of the list of footprints. The library is only named where more than one has a footprint of that name.
pub(super) fn footprint_lines(ids: &[String], chosen: Option<&str>) -> Vec<Choice> {
    let mut uses = HashMap::new();
    for id in ids {
        *uses.entry(without_library(id)).or_insert(0) += 1;
    }
    let line = |id: &String| {
        let name = without_library(id);
        let library = id.split_once(':').filter(|_| uses[name] > 1);
        Choice {
            name: name.to_owned().into(),
            small: library
                .map_or(String::new(), |(library, _)| library.replace('_', " "))
                .into(),
            is_on: chosen == Some(id),
        }
    };
    ids.iter().map(line).collect()
}

fn without_library(id: &str) -> &str {
    id.split_once(':').map_or(id, |(_, name)| name)
}

/// What a library says is only opened when it is a page on the web, as it could name anything.
fn web_address(text: &str) -> Option<String> {
    let is_page = ["https://", "http://"].iter().any(|start| text.starts_with(start));
    (is_page && !text.contains(char::is_whitespace)).then(|| text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::{footprint_lines, web_address};

    #[test]
    fn only_pages_on_the_web_are_opened() {
        assert!(web_address("https://www.ti.com/lit/gpn/lm358").is_some());
        for other in [
            "",
            "~",
            "file:///etc/passwd",
            "ms-word:x",
            "https://a b",
            "javascript:alert(1)",
        ] {
            assert!(web_address(other).is_none(), "{other}");
        }
    }

    #[test]
    fn footprints_of_one_name_say_which_library_has_them() {
        let ids = ["Package_SO:SO-8", "My_parts:SO-8", "Package_SO:SO-14"].map(String::from);
        let lines = footprint_lines(&ids, Some("My_parts:SO-8"));
        let shown: Vec<_> = lines
            .iter()
            .map(|line| (&*line.name, &*line.small, line.is_on))
            .collect();
        let expected = [
            ("SO-8", "Package SO", false),
            ("SO-8", "My parts", true),
            ("SO-14", "", false),
        ];
        assert_eq!(shown, expected);
    }
}
