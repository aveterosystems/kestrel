//! Asking for something of the layout by hand: any sort of need that the list can hold, for parts and pins by name.
//!
//! Which boxes each sort has is in `sorts`.

use ecad_actions::{
    Action, Saying,
    needs::{Sort, ask, within},
};
use ecad_model::{Nm, Point, Rect as Area};
use ecad_needs::{Kind, Need, Origin, Sure};
use gpui::{AnyElement, AppContext, Context, Entity, IntoElement, Styled, Subscription, Window, div, prelude::*, px};
use gpui_base::input::{InputEvent, InputState};

use super::sorts::Boxes;
use crate::{
    editing::amount,
    layout::Rect,
    overlays::{MenuLine, OverlayContent, Popover},
    widgets::{boxed_chooser, field, heading, main_button, opens, refusal, rows::named},
    workspace::Workspace,
};

/// What is typed in the popover: the names, the other name where a sort takes one by itself, the length and the reason.
pub(super) struct Adding {
    sort: Sort,
    pub typed: [Entity<InputState>; 4],
    /// Why it can't be added as it is.
    pub refused: Option<String>,
    _entered: [Subscription; 4],
}

impl Workspace {
    /// Opens the popover, with the selected part filled in.
    pub(crate) fn ask_for_layout_need(&mut self, at: Option<Rect>, window: &mut Window, cx: &mut Context<Self>) {
        self.choose_need_sort(Sort::Near, Default::default(), window, cx);
        self.open_popover(Popover::LayoutNeed, at, window, cx);
        self.go_to_first_empty(window, cx);
    }

    /// Takes the boxes of a sort, with what has been typed in them so far. The selected parts stand where nothing has.
    pub(super) fn choose_need_sort(
        &mut self,
        sort: Sort,
        mut words: [String; 4],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let boxes = Boxes::of(sort);
        if words[0].is_empty() {
            words[0] = self.names_of_selected(boxes.takes_many);
        }
        let hints = [
            boxes.first.1,
            boxes.second.map_or("", |(_, hint)| hint),
            boxes.length.map_or("", |(_, hint)| hint),
            "Optional",
        ];
        let typed = [0, 1, 2, 3].map(|n| {
            let words = std::mem::take(&mut words[n]);
            cx.new(|cx| InputState::new(window, cx).placeholder(hints[n]).default_value(words))
        });
        let entered = typed.each_ref().map(|input| {
            cx.subscribe_in(input, window, |this, _, e: &InputEvent, window, cx| {
                if matches!(e, InputEvent::PressEnter { .. }) {
                    this.add_layout_need(window, cx);
                }
            })
        });
        self.layout_needs.adding = Some(Adding {
            sort,
            typed,
            refused: None,
            _entered: entered,
        });
        cx.notify();
    }

    /// The references of the selected parts, for a sort that takes many, or for one that takes a single part.
    fn names_of_selected(&self, takes_many: bool) -> String {
        let parts = self.selected_parts();
        if parts.len() > 1 && !takes_many {
            return String::new();
        }
        let parts = parts.iter().filter_map(|&n| self.design.board.footprints.get(n));
        parts.map(|part| part.reference()).collect::<Vec<_>>().join(" ")
    }

    fn go_to_first_empty(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(adding) = &self.layout_needs.adding {
            let is_filled = !adding.typed[0].read(cx).value().is_empty();
            let has_second = Boxes::of(adding.sort).second.is_some();
            let first = adding.typed[usize::from(is_filled && has_second)].clone();
            first.update(cx, |input, cx| input.focus(window, cx));
        }
    }

    pub(crate) fn layout_need_popover(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(adding) = &self.layout_needs.adding else {
            return vec![];
        };
        let (theme, boxes) = (&self.theme, Boxes::of(adding.sort));
        let names = [
            Some(boxes.first.0),
            boxes.second.map(|(name, _)| name),
            boxes.length.map(|(name, _)| name),
            Some("Reason"),
        ];
        let row = |(name, input): (Option<&'static str>, &Entity<InputState>)| {
            let name = name?;
            let typed = field(input, theme, window, cx).debug_selector(move || name.into());
            let row = named(theme, name, div().pr(px(6.)).child(typed)).mb(px(6.));
            Some(row.into_any_element())
        };
        let typed: Vec<_> = names.into_iter().zip(&adding.typed).filter_map(row).collect();
        let sort = div().mb(px(8.)).child(self.need_sort_chooser(adding.sort, cx));
        let mut rows = vec![heading("Add a layout need").into_any_element(), sort.into_any_element()];
        rows.extend(typed);
        rows.extend(refusal(adding.refused.as_deref(), theme).map(IntoElement::into_any_element));
        let add = main_button("addneed", "Add", theme)
            .debug_selector(|| "addneed".into())
            .w_full()
            .mt(px(8.))
            .on_click(cx.listener(|this, _, window, cx| this.add_layout_need(window, cx)));
        rows.push(add.into_any_element());
        rows
    }

    fn need_sort_chooser(&self, now: Sort, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let button = boxed_chooser("needsort", "What is needed", Boxes::of(now).name, &self.theme)
            .debug_selector(|| "needsort".into());
        opens(button, cx, move |this, at, window, cx| {
            let line = |(_, sort): (&str, Sort)| {
                let line = MenuLine::new(Boxes::of(sort).name, move |this, window, cx| {
                    let words = this.words_of_need(cx);
                    this.choose_need_sort(sort, words, window, cx);
                    this.go_to_first_empty(window, cx);
                });
                Some(line.on(sort == now))
            };
            let list = Sort::ALL.into_iter().map(line).collect();
            this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
        })
    }

    fn words_of_need(&self, cx: &Context<Self>) -> [String; 4] {
        let adding = self.layout_needs.adding.as_ref();
        adding.map_or_else(Default::default, |adding| {
            adding
                .typed
                .each_ref()
                .map(|input| input.read(cx).value().trim().to_owned())
        })
    }

    /// Adds what is typed, or says beneath it why that can't be.
    pub(super) fn add_layout_need(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sort) = self.layout_needs.adding.as_ref().map(|adding| adding.sort) else {
            return;
        };
        match self.need_as_typed(sort, self.words_of_need(cx)) {
            Ok(need) => {
                self.close_overlay(window, cx);
                self.act(Action::SetLayoutNeeds(vec![Saying::Needed(need)]), cx);
            }
            Err(why) => {
                if let Some(adding) = &mut self.layout_needs.adding {
                    adding.refused = Some(why);
                }
                cx.notify();
            }
        }
    }

    fn need_as_typed(&self, sort: Sort, [first, second, length, reason]: [String; 4]) -> Result<Need, String> {
        let boxes = Boxes::of(sort);
        let mut names: Vec<&str> = match boxes.takes_many {
            true => first.split([' ', ',']).filter(|name| !name.is_empty()).collect(),
            false => Some(&*first).filter(|name| !name.is_empty()).into_iter().collect(),
        };
        if names.is_empty() || second.is_empty() && matches!(sort, Sort::Near | Sort::Within) {
            return Err(boxes.missing.into());
        }
        // What was typed for another sort doesn't count.
        let has_second = boxes.second.is_some() && sort != Sort::Within;
        names.extend(Some(&*second).filter(|name| has_second && !name.is_empty()));
        let length = match boxes.length {
            Some((name, _)) => self.length_of_need(name, &length)?,
            None => None,
        };
        if sort == Sort::Apart && length.is_none() {
            return Err("Enter how far apart they have to be at least.".into());
        }
        let board = &self.design.board;
        Ok(Need {
            kind: Kind::Other,
            ask: match sort {
                Sort::Within => within(board, &names, self.area_of_need(&second)?, true)?,
                _ => ask(board, sort, &names, length)?,
            },
            reason,
            sure: Sure::Certain,
            origin: Origin::User,
        })
    }

    /// Two corners, measured from where all places are.
    fn area_of_need(&self, typed: &str) -> Result<Area, String> {
        let figures = typed.split([' ', ',']).filter(|figure| !figure.is_empty());
        let figures: Vec<Nm> = figures
            .map(|figure| amount::length(figure, self.unit()))
            .collect::<Result<_, _>>()?;
        let [left, top, right, bottom] = figures[..] else {
            return Err("Enter two corners as four figures: left, top, right, bottom.".into());
        };
        let area = Area::around([Point::new(left, top), Point::new(right, bottom)].map(|at| at + self.measured_from()));
        match left == right || top == bottom {
            true => Err("The room needs a width and a height.".into()),
            false => Ok(area),
        }
    }

    fn length_of_need(&self, name: &str, typed: &str) -> Result<Option<Nm>, String> {
        if typed.is_empty() {
            return Ok(None);
        }
        match amount::length(typed, self.unit())? {
            limit if limit > 0 => Ok(Some(limit)),
            _ => Err(format!("{name} has to be above 0.")),
        }
    }
}
