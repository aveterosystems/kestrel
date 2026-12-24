//! The boxes in the properties panel that a figure of the selection is typed in.
//!
//! A box shows what the board says until someone types in it. Enter, or leaving the box, makes the change, which is
//! one step. What cannot be read or done is said under the box, and changes nothing.

use std::{collections::BTreeMap, time::Instant};

use ecad_edit::{AreaSetting, Command, Item, Setting};
use ecad_model::{Board, Point, Zone};
use gpui::{Context, Div, Entity, Focusable, ParentElement, Role, Styled, Window, div, prelude::*, px};
use gpui_base::input::{InputAccessibility, InputEvent, InputState};

use super::amount;
use crate::{
    settings::Unit,
    widgets::{field, progress},
    workspace::{Selection, Workspace},
};

/// What a box is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Figure {
    X,
    Y,
    Angle,
    Width,
    ViaSize,
    ViaHole,
    Clearance,
    SmallestWidth,
    SpokeGap,
    SpokeWidth,
    Priority,
}

/// The boxes that have been on show, each with what is in it.
#[derive(Default)]
pub(crate) struct Boxes(BTreeMap<Figure, Typed>);

struct Typed {
    state: Entity<InputState>,
    /// What the board said when it was last filled in.
    shown: String,
    /// What that was about: the state of the board, and what was selected.
    about: (u64, Selection),
    /// Why what was typed cannot be done, and when that was said.
    wrong: Option<(Instant, String)>,
}

#[cfg(test)]
impl Boxes {
    pub(super) fn state(&self, figure: Figure) -> Entity<InputState> {
        self.0[&figure].state.clone()
    }

    pub(super) fn wrong(&self, figure: Figure) -> Option<&str> {
        self.0.get(&figure)?.wrong.as_ref().map(|w| &*w.1)
    }
}

impl Figure {
    fn name(self) -> &'static str {
        match self {
            Self::X => "X",
            Self::Y => "Y",
            Self::Angle => "Angle",
            Self::Width => "Width",
            Self::ViaSize => "Diameter",
            Self::ViaHole => "Hole",
            Self::Clearance => "Clearance",
            Self::SmallestWidth => "Smallest width",
            Self::SpokeGap => "Gap round pads",
            Self::SpokeWidth => "Spoke width",
            Self::Priority => "Priority",
        }
    }

    /// What it is of one thing, in nanometres or degrees. `None` of what has no such figure.
    fn of(self, board: &Board, item: Item) -> Option<f64> {
        let at = |p: Point| if self == Self::X { p.x } else { p.y } as f64;
        match (self, item) {
            (Self::X | Self::Y, Item::Footprint(n)) => Some(at(board.footprints.get(n as usize)?.place.at)),
            (Self::X | Self::Y, Item::Via(n)) => Some(at(board.vias.get(n as usize)?.at)),
            (Self::X | Self::Y, Item::Text(n)) => Some(at(board.texts.get(n as usize)?.at)),
            (Self::Angle, Item::Footprint(n)) => Some(board.footprints.get(n as usize)?.place.angle),
            (Self::Angle, Item::Text(n)) => Some(board.texts.get(n as usize)?.angle),
            (Self::Width, Item::Track(n)) => Some(board.tracks.get(n as usize)?.width as f64),
            (Self::Width, Item::Shape(n)) => Some(board.shapes.get(n as usize)?.width as f64),
            (Self::ViaSize, Item::Via(n)) => Some(board.vias.get(n as usize)?.size as f64),
            (Self::ViaHole, Item::Via(n)) => Some(board.vias.get(n as usize)?.drill as f64),
            (_, Item::Zone(n)) => self.of_area(board.zones.get(n as usize)?),
            _ => None,
        }
    }

    fn of_area(self, area: &Zone) -> Option<f64> {
        Some(match self {
            Self::Clearance => area.clearance as f64,
            Self::SmallestWidth => area.min_width as f64,
            Self::SpokeGap => area.spoke_gap as f64,
            Self::SpokeWidth => area.spoke_width as f64,
            Self::Priority => f64::from(area.priority),
            _ => return None,
        })
    }

    fn show(self, value: f64, unit: Unit) -> String {
        match self {
            Self::Priority => format!("{value}"),
            Self::Angle => format!("{}", (value * 100.).round() / 100.),
            _ => unit.show(value, 3),
        }
    }

    fn read(self, typed: &str, unit: Unit) -> Result<Setting, &'static str> {
        let length = || amount::length(typed, unit);
        Ok(match self {
            Self::X => Setting::X(length()?),
            Self::Y => Setting::Y(length()?),
            Self::Angle => Setting::Angle(amount::angle(typed)?),
            Self::Width => Setting::Width(length()?),
            Self::ViaSize => Setting::ViaSize(length()?),
            Self::ViaHole => Setting::ViaDrill(length()?),
            Self::Clearance => Setting::Area(AreaSetting::Clearance(length()?)),
            Self::SmallestWidth => Setting::Area(AreaSetting::SmallestWidth(length()?)),
            Self::SpokeGap => Setting::Area(AreaSetting::SpokeGap(length()?)),
            Self::SpokeWidth => Setting::Area(AreaSetting::SpokeWidth(length()?)),
            Self::Priority => {
                let number = typed.parse().map_err(|_| "A priority is a whole number from 0.")?;
                Setting::Area(AreaSetting::Priority(number))
            }
        })
    }
}

impl Workspace {
    /// Boxes side by side, each under its name.
    pub(crate) fn figure_boxes(&mut self, figures: &[Figure], window: &mut Window, cx: &mut Context<Self>) -> Div {
        let boxes: Vec<Div> = figures.iter().map(|&f| self.figure_box(f, window, cx)).collect();
        let theme = &self.theme;
        let wrong = figures.iter().find_map(|f| self.editing.boxes.0.get(f)?.wrong.as_ref());
        div()
            .child(
                div()
                    .flex()
                    .gap(px(6.))
                    .children(figures.iter().zip(boxes).map(|(figure, body)| {
                        let name = div().text_size(px(12.)).text_color(theme.ink3).mb(px(1.));
                        div().flex_1().min_w_0().child(name.child(figure.name())).child(body)
                    })),
            )
            .children(wrong.map(|(_, why)| div().mt(px(4.)).text_color(theme.err).child(why.clone())))
    }

    /// The box for one figure of the selection.
    fn figure_box(&mut self, figure: Figure, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let value = self.figure_of_selection(figure);
        let shown = value.flatten().map_or(String::new(), |v| figure.show(v, self.unit()));
        let about = (self.editing.revision, self.selection.clone());
        if !self.editing.boxes.0.contains_key(&figure) {
            let made = Typed {
                state: self.new_figure_box(figure, window, cx),
                shown: String::new(),
                about: about.clone(),
                wrong: None,
            };
            self.editing.boxes.0.insert(figure, made);
        }
        let Some(typed) = self.editing.boxes.0.get_mut(&figure) else {
            return div();
        };
        let focused = typed.state.focus_handle(cx).is_focused(window);
        // Someone is typing there, unless it is about something else by now.
        if !focused || typed.about != about {
            if typed.shown != shown || typed.state.read(cx).value().as_ref() != shown {
                typed.state.update(cx, |s, cx| s.set_value(shown.clone(), window, cx));
            }
            (typed.shown, typed.about, typed.wrong) = (shown, about, None);
        }
        let shaken = typed.wrong.as_ref().map(|(at, _)| progress(*at, 300, window, cx));
        let theme = &self.theme;
        field(&typed.state, theme, window, cx)
            .relative()
            .when_some(shaken, |s, p| {
                let off = 4. * (1. - p) * (p * std::f32::consts::TAU * 3.).sin();
                s.border_color(theme.err).left(px(off))
            })
    }

    fn new_figure_box(&self, figure: Figure, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        let state = cx.new(|cx| {
            let mut state = InputState::new(window, cx).placeholder("Mixed");
            state.set_accessibility(
                InputAccessibility::new(Some(Role::TextInput)).with_label(Some(figure.name().into())),
            );
            state
        });
        cx.subscribe_in(&state, window, move |this, _, e: &InputEvent, window, cx| match e {
            InputEvent::PressEnter { .. } => this.figure_entered(figure, false, window, cx),
            InputEvent::Blur => this.figure_entered(figure, true, window, cx),
            _ => {}
        })
        .detach();
        state
    }

    /// What a figure is of all that is selected and has it. `Some(None)` when they differ. What is carried is where it
    /// is now.
    fn figure_of_selection(&self, figure: Figure) -> Option<Option<f64>> {
        let things = self.selection.things();
        let carried = self.editing.carried.as_ref().filter(|c| !c.is_new());
        let (board, by) = match carried {
            Some(c) => (c.board(self.editing.history.board()), c.by),
            None => (&self.design.board, Point::ZERO),
        };
        let mut all = things.into_iter().filter_map(|i| figure.of(board, i));
        let first = all.next()?;
        let by = match figure {
            Figure::X => by.x,
            Figure::Y => by.y,
            _ => 0,
        };
        Some(all.all(|v| v == first).then_some(first + by as f64))
    }

    /// Makes the change that was typed.
    fn figure_entered(&mut self, figure: Figure, leaving: bool, window: &mut Window, cx: &mut Context<Self>) {
        let unit = self.unit();
        let Some(typed) = self.editing.boxes.0.get(&figure) else {
            return;
        };
        let words = typed.state.read(cx).value().trim().to_owned();
        let shown = typed.shown.clone();
        // The numbers of what it was about hold only as long as nothing else has changed the board.
        let holds = typed.about.0 == self.editing.revision && self.editing.carried.is_none();
        let about = typed.about.1.clone();
        if words == shown || !holds {
            return self.fill_figure_box(figure, shown, window, cx);
        }
        let command = figure.read(&words, unit).map_err(str::to_owned).and_then(|to| {
            let items = about.things();
            let command = Command::Set { items, to };
            command.on(self.editing.history.board()).map_err(|e| e.to_string())?;
            Ok(command)
        });
        match command {
            Ok(command) => {
                self.edit(&command, cx);
                let now = self.figure_of_selection(figure).flatten();
                let now = now.map_or(String::new(), |v| figure.show(v, unit));
                self.fill_figure_box(figure, now, window, cx);
            }
            Err(why) if leaving => {
                self.flash(format!("{why} {} stays as it was.", figure.name()), cx);
                self.fill_figure_box(figure, shown, window, cx);
            }
            Err(why) => {
                if let Some(typed) = self.editing.boxes.0.get_mut(&figure) {
                    typed.wrong = Some((Instant::now(), why));
                }
            }
        }
        cx.notify();
    }

    fn fill_figure_box(&mut self, figure: Figure, words: String, window: &mut Window, cx: &mut Context<Self>) {
        let about = (self.editing.revision, self.selection.clone());
        if let Some(typed) = self.editing.boxes.0.get_mut(&figure) {
            typed.state.update(cx, |s, cx| s.set_value(words.clone(), window, cx));
            (typed.shown, typed.about, typed.wrong) = (words, about, None);
        }
    }

    /// Puts back what was typed and not entered.
    pub(crate) fn forget_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for typed in self.editing.boxes.0.values_mut() {
            typed
                .state
                .update(cx, |s, cx| s.set_value(typed.shown.clone(), window, cx));
            typed.wrong = None;
        }
    }
}
