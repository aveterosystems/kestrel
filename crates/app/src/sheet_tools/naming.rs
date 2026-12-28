//! The small box that asks for a name in the drawing, where the thing with that name goes. It asks for the words of
//! a text as well, which can have several lines on a sheet.

use ecad_edit::schematic::SheetItem;
use ecad_model::{Dimension, Label, LayerId, Point, Rect};
use ecad_nets::Item;
use gpui::{
    AnyElement, App, AppContext, Context, Entity, EntityId, InteractiveElement, IntoElement, ParentElement, Role,
    Styled, Window, anchored, deferred, point, px,
};
use gpui_base::input::{InputAccessibility, InputEvent, InputState, TextareaState};

use crate::{
    drawings::DrawingId,
    widgets::{NOTE, field, floating, text_area},
    workspace::{View, Workspace},
};

/// The box while it is open.
pub(crate) struct NameBox {
    typing: Typing,
    /// Where on the sheet or board it stands.
    pub(super) at: Point,
    pub(super) what: Naming,
}

/// Where it is typed.
#[derive(Clone)]
enum Typing {
    Line(Entity<InputState>),
    /// Enter ends it, and Shift+Enter begins another line.
    Lines(Entity<TextareaState>),
}

impl Typing {
    fn id(&self) -> EntityId {
        match self {
            Self::Line(state) => state.entity_id(),
            Self::Lines(state) => state.entity_id(),
        }
    }

    fn words(&self, cx: &App) -> String {
        let words = match self {
            Self::Line(state) => state.read(cx).value(),
            Self::Lines(state) => state.read(cx).value(),
        };
        words.trim().to_owned()
    }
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
    /// A new text on the sheet, in a box that fills an area if there is one.
    Text(Option<Rect>),
    /// What a text on the sheet or a cell of a table says.
    Words(SheetItem),
    /// The title of the block that these things are to stand in, with its notes on the lines below.
    Block(Vec<SheetItem>),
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
            _ if self.is_cell() => "Text, then Tab or Enter",
            Self::Text(_) | Self::Words(_) => "Text, then Enter. Shift+Enter: new line",
            Self::Block(_) => "Title, then Enter. Shift+Enter: notes below",
            Self::BoardText(_) | Self::BoardWords(_) | Self::Leader(_) => "Text, then Enter",
        }
    }
}

impl Naming {
    /// Whether what it asks for can have several lines.
    fn has_lines(&self) -> bool {
        matches!(self, Self::Text(_) | Self::Words(_) | Self::Block(_))
    }

    fn is_cell(&self) -> bool {
        matches!(self, Self::Words(on) if matches!(on.item, Item::Cell(..)))
    }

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
        let typing = if what.has_lines() {
            let state = cx.new(|cx| {
                let mut state = TextareaState::new(window, cx)
                    .auto_grow(2, 10)
                    .submit_on_enter(true)
                    .placeholder(asks);
                let access = InputAccessibility::new(Some(Role::MultilineTextInput));
                state.set_accessibility(access.with_label(Some(asks.into())));
                state.set_value(name, window, cx);
                state.select_all(window, cx);
                state
            });
            state.update(cx, |state, cx| state.focus(window, cx));
            let told =
                |this: &mut Self,
                 state: &Entity<TextareaState>,
                 e: &InputEvent,
                 window: &mut Window,
                 cx: &mut Context<Self>| { this.name_box_told(state.entity_id(), e, window, cx) };
            cx.subscribe_in(&state, window, told).detach();
            Typing::Lines(state)
        } else {
            let state = cx.new(|cx| {
                let mut state = InputState::new(window, cx).placeholder(asks);
                state.set_accessibility(InputAccessibility::new(Some(Role::TextInput)).with_label(Some(asks.into())));
                state.set_value(name, window, cx);
                state.select_all(window, cx);
                state
            });
            state.update(cx, |state, cx| state.focus(window, cx));
            let told =
                |this: &mut Self,
                 state: &Entity<InputState>,
                 e: &InputEvent,
                 window: &mut Window,
                 cx: &mut Context<Self>| { this.name_box_told(state.entity_id(), e, window, cx) };
            cx.subscribe_in(&state, window, told).detach();
            Typing::Line(state)
        };
        // The click that opened it would give the keyboard to the drawing.
        window.prevent_default();
        self.sheet_tools.naming = Some(NameBox { typing, at, what });
        self.pointer.over = None;
        cx.notify();
    }

    /// Enter does what the name was asked for, and so does leaving a box of several lines, which would be a loss.
    fn name_box_told(&mut self, from: EntityId, e: &InputEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name_box) = self.sheet_tools.naming.as_ref().filter(|b| b.typing.id() == from) else {
            return;
        };
        match e {
            InputEvent::PressEnter { shift, .. } if !shift || !name_box.what.has_lines() => {
                self.name_entered(window, cx)
            }
            // Going to another program and back does not close it.
            InputEvent::Blur if window.is_window_active() => {
                self.leave_name_box(window, cx);
            }
            _ => {}
        }
    }

    /// Closes the box as someone goes on with something else. What was typed is kept if it can have several lines.
    /// False when there is no box.
    pub(crate) fn leave_name_box(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match &self.sheet_tools.naming {
            None => return false,
            Some(name_box) if name_box.what.has_lines() => self.name_entered(window, cx),
            Some(_) => {}
        }
        // It is still there if that could not be done.
        self.close_name_box(window, cx);
        true
    }

    /// The leader whose text is being typed.
    pub(crate) fn leader_to_name(&self) -> Option<&Dimension> {
        match &self.sheet_tools.naming.as_ref()?.what {
            Naming::Leader(leader) => Some(leader),
            _ => None,
        }
    }

    /// The thing on a sheet whose words are being typed.
    pub(crate) fn item_typed_in(&self) -> Option<Item> {
        match self.sheet_tools.naming.as_ref()?.what {
            Naming::Words(on) => Some(on.item),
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
        let name = name_box.typing.words(cx);
        // An empty cell is as good as any other.
        let is_nothing = name.is_empty() && !name_box.what.is_cell();
        let is_done = is_nothing
            || match name_box.what.clone() {
                Naming::Label(label) => self.name_net(label, &name, cx),
                Naming::Next(label) => self.carry_label(label, &name, cx),
                Naming::Rename(labels) => self.rename_labels(labels, &name, cx),
                Naming::Sheet(area) => self.add_sheet(area, &name, cx),
                Naming::Pin(child, pin) => self.add_sheet_pin(child, pin, &name, cx),
                Naming::Text(area) => self.add_text(name_box.at, area, &name, cx),
                Naming::Words(text) => self.reword_text(text, &name, cx),
                Naming::Block(items) => self.frame_as_block(&items, &name, cx),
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
        let (wide, typing) = match &name_box.typing {
            Typing::Line(state) => (214., field(state, theme, window, cx)),
            Typing::Lines(state) => (300., text_area(state, theme, window, cx)),
        };
        let body = floating(theme, NOTE).occlude().w(px(wide)).p(px(6.)).child(typing);
        let place = anchored()
            .position(point(px(x), px(y)))
            .offset(point(px(10.), px(12.)))
            .snap_to_window_with_margin(px(8.))
            .child(body);
        Some(deferred(place).into_any_element())
    }
}
