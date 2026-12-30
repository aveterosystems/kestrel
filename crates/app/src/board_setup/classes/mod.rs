//! The page of net classes: their names, values and colours, new ones and those taken away.
//!
//! - this file: the page and its lines
//! - `typing`: the boxes in them, and what is typed there

#[cfg(test)]
mod tests;
mod typing;

use std::sync::Arc;

use ecad_edit::NetEdit;
use ecad_model::{ClassSettings, NetClass, Nm};
use gpui::{
    AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, Role, SharedString, Styled, Window, div,
    prelude::*, px,
};

use super::grid::{Page, line};
use crate::{
    colouring::Coloured,
    editing::typed::TypedBoxes,
    figures::{self, ClassLengths, Length},
    panels::section::scroller,
    settings_window::WIDE,
    widgets::{button, icon_button, icons, tip},
    workspace::Workspace,
};

/// What a box is for, in the order they stand.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ClassBox {
    Name,
    Clearance,
    Track,
    Via,
    ViaDrill,
    PairTrack,
    PairGap,
}

/// The boxes of the page, each with the number of its class.
#[derive(Default)]
pub(crate) struct ClassesPage {
    boxes: TypedBoxes<(u32, ClassBox)>,
    /// The class the drawing is of: the one the pointer was over last.
    drawn: u32,
}

impl ClassBox {
    const LENGTHS: [Self; 6] = [
        Self::Clearance,
        Self::Track,
        Self::Via,
        Self::ViaDrill,
        Self::PairTrack,
        Self::PairGap,
    ];

    fn title(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Clearance => "Clearance",
            Self::Track => "Track",
            Self::Via => "Via",
            Self::ViaDrill => "Via drill",
            Self::PairTrack => "Pair track",
            Self::PairGap => "Pair gap",
        }
    }

    /// Where a class keeps the length. `None` for its name.
    fn slot(self, class: &mut NetClass) -> Option<&mut Option<Nm>> {
        match self {
            Self::Name => None,
            Self::Clearance => Some(&mut class.clearance),
            Self::Track => Some(&mut class.track_width),
            Self::Via => Some(&mut class.via_size),
            Self::ViaDrill => Some(&mut class.via_drill),
            Self::PairTrack => Some(&mut class.pair_width),
            Self::PairGap => Some(&mut class.pair_gap),
        }
    }
}

impl Workspace {
    pub(super) fn classes_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let scroll = self.scroll("setup");
        let mut titles = vec![ClassBox::Name.title(), "Nets"];
        titles.extend(ClassBox::LENGTHS.map(ClassBox::title));
        titles.extend(["Copper", "Wires", ""]);
        let mut table = div().id("grid").role(Role::Grid).px(px(9.));
        table = table.child(line(titles, 1).text_color(self.theme.ink3));
        for class in self.classes_in_order() {
            let id = class.id;
            let row = line(self.class_line(&class, window, cx), 1)
                .id(("class", id as usize))
                .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                    if *over && this.classes_page.drawn != id {
                        this.classes_page.drawn = id;
                        cx.notify();
                    }
                }));
            table = table.child(row);
        }
        let mut body = vec![table.into_any_element()];
        if let Some(why) = self.classes_page.boxes.first_wrong() {
            let why = div()
                .px(px(9.))
                .pt(px(8.))
                .text_color(self.theme.err)
                .child(why.to_owned());
            body.push(why.into_any_element());
        }
        let add = button("addclass", "Add class", &self.theme)
            .debug_selector(|| "addclass".into())
            .on_click(cx.listener(|this, _, window, cx| this.add_class(window, cx)));
        body.push(div().flex().px(px(9.)).pt(px(8.)).child(add).into_any_element());
        let page = self.page();
        let notes = [
            page.note(format!(
                "Lengths in {}. A dash takes the value of the Default class.",
                page.unit.name()
            )),
            page.note(
                "Type an impedance under Track or Pair track, such as 90 Ω, to work the widths out from the stackup.",
            ),
            page.note("Copper and Wires are the colours its nets are shown in on the board and the schematic."),
            page.note("A net in several classes takes each value from the first class here that has it."),
            page.note("Priority: rule area, then class-to-class value, then net class."),
        ];
        let below = div().flex().flex_wrap().gap(px(16.)).px(px(9.)).pt(px(16.));
        let below = below
            .child(self.drawn_class())
            .child(div().flex_1().min_w(px(300.)).children(notes));
        body.push(below.into_any_element());
        let list = div().id("page").overflow_x_scroll().pl(px(16.)).pr(px(24.)).pb(px(16.));
        scroller("setupPage", &scroll, list.children(body))
    }

    /// The class that was pointed at last, with its values, or those of the default class where it has none.
    fn drawn_class(&self) -> AnyElement {
        let classes = &self.design.board.net_settings.classes;
        let find = |id: u32| classes.iter().find(|class| class.id == id);
        let usual = find(0);
        let class = find(self.classes_page.drawn).or(usual);
        let length = |what: ClassBox| {
            let own = |class: &ClassSettings| *what.slot(&mut class.values.clone())?;
            let nm = class.and_then(own).or_else(|| usual.and_then(own));
            Length {
                nm: nm.unwrap_or(0),
                words: self.page().show(nm).into(),
            }
        };
        let lengths = ClassLengths {
            clearance: length(ClassBox::Clearance),
            track: length(ClassBox::Track),
            via: length(ClassBox::Via),
            drill: length(ClassBox::ViaDrill),
            pair_track: length(ClassBox::PairTrack),
            pair_gap: length(ClassBox::PairGap),
        };
        let name = class.map_or("Default".to_owned(), |class| class.values.name.to_string());
        div()
            .flex_none()
            .child(div().pb(px(6.)).font_weight(FontWeight::MEDIUM).child(name))
            .child(figures::net_class(&self.inks(), &lengths).show(WIDE))
            .into_any_element()
    }

    fn page(&self) -> Page<'_> {
        Page {
            theme: &self.theme,
            unit: self.unit(),
        }
    }

    /// The first to count comes first, and the default class, which every net falls back on, last.
    fn classes_in_order(&self) -> Vec<ClassSettings> {
        let mut classes = self.design.board.net_settings.classes.clone();
        classes.sort_by_key(|class| (class.id == 0, class.priority, class.values.name.clone()));
        classes
    }

    fn class_line(&mut self, class: &ClassSettings, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let name = class.values.name.clone();
        let is_default = class.id == 0;
        let first = if is_default {
            div().child(name.to_string())
        } else {
            self.class_box(class, ClassBox::Name, window, cx)
        };
        let nets = self.nets_in(&name).to_string();
        let mut cells = vec![first.into_any_element(), nets.into_any_element()];
        for length in ClassBox::LENGTHS {
            let field = self.class_box(class, length, window, cx);
            let over = move |this: &mut Self, over: &bool, _: &mut Window, cx: &mut Context<Self>| {
                this.point_at_setting(length.title(), *over, cx);
            };
            let cell = div().id(length.title()).on_hover(cx.listener(over));
            cells.push(cell.child(field).into_any_element());
        }
        // KiCad shows no colour of the default class, so there is none to choose.
        if is_default {
            cells.extend([0; 3].map(|_| div().into_any_element()));
            return cells;
        }
        let colours = [
            (Coloured::ClassOnBoard(class.id), class.board_colour, "board"),
            (Coloured::ClassOnSheets(class.id), class.sheet_colour, "schematic"),
        ];
        for (what, colour, place) in colours {
            let id = format!("{name} {place} colour");
            let opener = self.colour_opener(SharedString::from(id.clone()), id.clone(), what, colour, cx);
            let opener = opener.debug_selector(move || id);
            cells.push(div().flex().justify_end().child(opener).into_any_element());
        }
        cells.push(self.class_remover(&name, cx));
        cells
    }

    fn class_remover(&self, name: &Arc<str>, cx: &mut Context<Self>) -> AnyElement {
        let id = format!("Remove {name}");
        let gone = name.clone();
        let remove = icon_button(
            SharedString::from(id.clone()),
            id.clone(),
            icons::CLOSE,
            true,
            &self.theme,
        )
        .tooltip(tip(&self.theme, "Remove class", String::new()))
        .debug_selector(move || id)
        .on_click(cx.listener(move |this, _, _, cx| {
            if this.change_classes(NetEdit::RemoveClass(gone.clone()), cx).is_some() {
                this.say_labels(&gone, cx);
            }
        }));
        div().flex().justify_end().child(remove).into_any_element()
    }

    /// How many nets are in a class, alone or with others.
    fn nets_in(&self, class: &str) -> usize {
        let board = &self.design.board;
        let of = |class: &NetClass| class.name.clone();
        let names: Vec<Arc<str>> = board.classes.iter().map(of).collect();
        let is_in: Vec<bool> = names
            .iter()
            .map(|name| **name == *class || name.split(", ").any(|part| part == class))
            .collect();
        let nets = self.design.facts.net_list.iter();
        let nets = nets.filter_map(|id| board.nets.get(id.0 as usize));
        nets.filter(|net| is_in.get(net.class as usize) == Some(&true)).count()
    }
}
