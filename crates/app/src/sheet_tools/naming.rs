//! The small box that asks for a name in the drawing, where the thing with that name goes. On the board it asks for the
//! words of a text.

use ecad_edit::schematic::SheetItem;
use ecad_model::{Dimension, Label, LayerId, Point, Rect};
use gpui::{
    AnyElement, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement, Role, Styled, Window,
    anchored, deferred, point, px,
};
use gpui_base::input::{InputAccessibility, InputEvent, InputState};

use crate::{
    drawings::DrawingId,
    widgets::{NOTE, field, floating},
    workspace::{View, Workspace},
};

/// The box while it is open.
pub(crate) struct NameBox {
    state: Entity<InputState>,
    /// Where on the sheet or board it stands.
    pub(super) at: Point,
    pub(super) what: Naming,
}

/// What gets the name.
#[derive(Clone, Debug)]
pub(crate) enum Naming {
    /// A new label in its place.
    Label(Label),
    /// The label that follows the pointer next.
    Next(Label),
    /// All labels that say the same.
    Rename(Vec<SheetItem>),
    /// A child sheet that fills an area.
    Sheet(Rect),
    /// A pin on the child sheet at this place in the list of the sheet.
    Pin(u32, Label),
    Text,
    /// A new text on the board, on a layer.
    BoardText(LayerId),
    /// What a text on the board says.
    BoardWords(ecad_edit::Item),
    /// What a new leader on the board says.
    Leader(Box<Dimension>),
}

impl Naming {
    /// What the box is for, which stands in it while it is empty.
    fn asks(&self) -> &'static str {
        match self {
            Self::Label(_) | Self::Next(_) | Self::Rename(_) => "Net name, then Enter",
            Self::Sheet(_) => "Sheet name, then Enter",
            Self::Pin(..) => "Pin name, then Enter",
            Self::Text | Self::BoardText(_) | Self::BoardWords(_) | Self::Leader(_) => "Text, then Enter",
        }
    }
}

impl Naming {
    fn is_on_board(&self) -> bool {
        matches!(self, Self::BoardText(_) | Self::BoardWords(_) | Self::Leader(_))
    }
}

impl Workspace {
    /// Opens the box at a place on the sheet or board, with a name to type over.
    pub(crate) fn ask_name(
        &mut self,
        at: Point,
        name: &str,
        what: Naming,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (asks, name) = (what.asks(), name.to_owned());
        let state = cx.new(|cx| {
            let mut state = InputState::new(window, cx).placeholder(asks);
            state.set_accessibility(InputAccessibility::new(Some(Role::TextInput)).with_label(Some(asks.into())));
            state.set_value(name, window, cx);
            state.select_all(window, cx);
            state
        });
        state.update(cx, |state, cx| state.focus(window, cx));
        // The click that opened it would give the keyboard to the drawing.
        window.prevent_default();
        cx.subscribe_in(&state, window, |this, state, e: &InputEvent, window, cx| {
            let is_open = this.sheet_tools.naming.as_ref().is_some_and(|b| b.state == *state);
            match e {
                InputEvent::PressEnter { .. } if is_open => this.name_entered(window, cx),
                // Going to another program and back does not close it.
                InputEvent::Blur if is_open && window.is_window_active() => {
                    this.sheet_tools.naming = None;
                    cx.notify();
                }
                _ => {}
            }
        })
        .detach();
        self.sheet_tools.naming = Some(NameBox { state, at, what });
        self.pointer.over = None;
        cx.notify();
    }

    /// The leader whose text is being typed.
    pub(crate) fn leader_to_name(&self) -> Option<&Dimension> {
        match &self.sheet_tools.naming.as_ref()?.what {
            Naming::Leader(leader) => Some(leader),
            _ => None,
        }
    }

    /// Closes the box without doing anything. False when there is none.
    pub(crate) fn close_name_box(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(name_box) = self.sheet_tools.naming.take() else {
            return false;
        };
        self.panes_focus[usize::from(name_box.what.is_on_board())].focus(window, cx);
        cx.notify();
        true
    }

    /// Does what the name was asked for. The box stays when that cannot be done.
    fn name_entered(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name_box) = self.sheet_tools.naming.take() else {
            return;
        };
        let name = name_box.state.read(cx).value().trim().to_owned();
        let is_done = name.is_empty()
            || match name_box.what.clone() {
                Naming::Label(label) => self.name_net(label, &name, cx),
                Naming::Next(label) => self.carry_label(label, &name, cx),
                Naming::Rename(labels) => self.rename_labels(labels, &name, cx),
                Naming::Sheet(area) => self.add_sheet(area, &name, cx),
                Naming::Pin(child, pin) => self.add_sheet_pin(child, pin, &name, cx),
                Naming::Text => self.add_text(name_box.at, &name, cx),
                Naming::BoardText(layer) => self.add_board_text(name_box.at, layer, &name, cx),
                Naming::BoardWords(item) => self.reword_board_text(item, &name, cx),
                Naming::Leader(leader) => self.add_leader(*leader, &name, cx),
            };
        if is_done {
            self.panes_focus[usize::from(name_box.what.is_on_board())].focus(window, cx);
        } else {
            self.sheet_tools.naming = Some(name_box);
        }
        cx.notify();
    }

    /// The box over the drawing.
    pub(crate) fn name_box_view(&self, window: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        let name_box = self.sheet_tools.naming.as_ref()?;
        let (eye, rect) = if name_box.what.is_on_board() {
            (
                self.eye_of(DrawingId::Board, cx)?,
                self.sliding.drawn.panes[self.pane_of(DrawingId::Board)],
            )
        } else {
            let shows_sheet = matches!(self.view, View::Schematic | View::Split);
            (
                self.eye_of(DrawingId::Sheet, cx).filter(|_| shows_sheet)?,
                self.sliding.drawn.panes[0],
            )
        };
        let [x, y] = eye.on_canvas(name_box.at);
        let (x, y) = (rect.x + x as f32, rect.y + y as f32);
        let theme = &self.theme;
        let body =
            floating(theme, NOTE)
                .occlude()
                .w(px(214.))
                .p(px(6.))
                .child(field(&name_box.state, theme, window, cx));
        let place = anchored()
            .position(point(px(x), px(y)))
            .offset(point(px(10.), px(12.)))
            .snap_to_window_with_margin(px(8.))
            .child(body);
        Some(deferred(place).into_any_element())
    }
}
