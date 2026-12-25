//! The titles over the bill of materials. They sort by a click, move by a drag, and get wider by their edge.

use ecad_fab::Column;
use gpui::{
    AnyElement, Context, CursorStyle, Div, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, ParentElement,
    Pixels, Point, Role, Stateful, Styled, canvas, div, prelude::*, px,
};

use crate::{
    layout::TableTab,
    panels::tables::{
        columns::Column as TitleColumn,
        view::{share, title_button},
    },
    widgets::rect,
    workspace::{Drag, Workspace},
};

/// How far one press of an arrow key moves an edge.
const STEP: f32 = 16.;

/// A title or its edge while it is dragged.
pub(crate) enum TitleDrag {
    /// A column carried to another place, and the one it would go in front of.
    Move {
        from: usize,
        title: String,
        to: usize,
    },
    Edge {
        column: Column,
        width: f32,
    },
}

impl Workspace {
    /// The titles over the columns, each as wide as its column.
    pub(crate) fn bom_titles(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.bom.titles.borrow_mut().clear();
        let table = self.table(&self.design, TableTab::Parts);
        let sort = self.settings.bom.now.sort.as_ref();
        let target = self.title_target();
        let columns = table.columns();
        let extra = usize::from(table.bom.is_some_and(|bom| bom.only_doubts));
        let last = self.bom.list.columns.len();
        let first = columns.iter().take(extra).map(|column| self.plain_title(column));
        let one = |(at, column): (usize, &TitleColumn)| {
            let shown = &self.bom.list.columns[at];
            let mine = sort.filter(|(by, _)| shown.is(by)).map(|(_, down)| *down);
            let sorted = shown.column.clone();
            let title = title_button(at, column, mine, &self.theme)
                .on_click(cx.listener(move |this, _, _, cx| this.change_columns(cx, |set| set.sort_by(&sorted))));
            share(column.width)
                .relative()
                .child(self.movable(at, column.title.to_string(), title, cx))
                .child(self.edge(at, cx))
                .when(target == Some(at), |s| s.child(self.landing(false)))
                .when(target == Some(last) && at + 1 == last, |s| s.child(self.landing(true)))
                .into_any_element()
        };
        first.chain(columns.iter().skip(extra).enumerate().map(one)).collect()
    }

    /// The title over the sentences of lines in doubt, which come and go with the filter.
    fn plain_title(&self, column: &TitleColumn) -> AnyElement {
        let title = div()
            .px(px(12.))
            .text_color(self.theme.ink3)
            .child(column.title.clone());
        share(column.width)
            .flex()
            .items_center()
            .child(title)
            .into_any_element()
    }

    /// A title that can be carried, and that tells where it is so that others can be dropped on it.
    fn movable(
        &self,
        at: usize,
        name: String,
        title: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let places = self.bom.titles.clone();
        title
            .debug_selector(|| format!("title {at}"))
            .child(
                canvas(
                    move |b, _, _| _ = places.borrow_mut().insert(at, rect(b)),
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    let title = name.clone();
                    this.grab_title(
                        TitleDrag::Move {
                            from: at,
                            title,
                            to: at,
                        },
                        e.position,
                        cx,
                    );
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    this.column_menu(at, e.position.x, e.position.y, window, cx);
                }),
            )
            .on_key_down(cx.listener(move |this, e: &KeyDownEvent, _, cx| {
                let to = match e.keystroke.key.as_str() {
                    "left" if e.keystroke.modifiers.shift && at > 0 => at - 1,
                    "right" if e.keystroke.modifiers.shift => at + 2,
                    _ => return,
                };
                cx.stop_propagation();
                this.move_column(at, to, cx);
            }))
    }

    /// The edge at the right of a title. It resizes by drag and by the arrow keys, and a double-click puts it back.
    fn edge(&self, at: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let shown = &self.bom.list.columns[at];
        let (column, keyed) = (shown.column.clone(), shown.column.clone());
        let is_held =
            matches!(&self.drag, Some(Drag::Title { what: TitleDrag::Edge { column, .. }, .. }) if shown.is(column));
        let (line, act) = (theme.line, theme.act);
        div()
            .id(("edge", at))
            .debug_selector(|| format!("edge {at}"))
            .role(Role::Splitter)
            .aria_label(format!("Resize {}", shown.title))
            .tab_index(0)
            .group("edge")
            .absolute()
            .right_0()
            .top_0()
            .h_full()
            .w(px(8.))
            .flex()
            .justify_end()
            .items_center()
            .cursor(CursorStyle::ResizeLeftRight)
            .child(
                div()
                    .w(px(2.))
                    .h(px(14.))
                    .rounded(px(1.))
                    // Quiet until the pointer is over the titles.
                    .when(is_held, |s| s.bg(act))
                    .when(!is_held, |s| s.group_hover("titles", move |s| s.bg(line)))
                    .group_hover("edge", move |s| s.bg(act)),
            )
            .focus_visible(move |s| s.bg(act.opacity(0.3)).rounded(px(4.)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    let column = column.clone();
                    if e.click_count == 2 {
                        this.drag = None;
                        this.change_columns(cx, |set| set.resize(&column, None));
                        cx.stop_propagation();
                        return;
                    }
                    // The last column may be wider than it was set to, as it fills what is left.
                    let places = this.bom.titles.borrow();
                    let width = places
                        .get(&at)
                        .map_or_else(|| this.settings.bom.now.width(&column), |r| r.w);
                    drop(places);
                    this.grab_title(TitleDrag::Edge { column, width }, e.position, cx);
                }),
            )
            .on_key_down(cx.listener(move |this, e: &KeyDownEvent, _, cx| {
                let by = match e.keystroke.key.as_str() {
                    "left" => -STEP,
                    "right" => STEP,
                    _ => return,
                };
                cx.stop_propagation();
                let width = this.settings.bom.now.width(&keyed) + by;
                this.change_columns(cx, |set| set.resize(&keyed, Some(width)));
            }))
    }

    /// Where a title that is carried would land.
    fn landing(&self, after: bool) -> Div {
        let bar = div().absolute().top(px(4.)).bottom(px(4.)).w(px(3.)).rounded(px(2.));
        let bar = bar.bg(self.theme.act);
        if after { bar.right(px(-1.)) } else { bar.left(px(-1.)) }
    }

    /// The column that one being carried would go in front of, unless it would stay where it is.
    fn title_target(&self) -> Option<usize> {
        match &self.drag {
            Some(Drag::Title {
                what: TitleDrag::Move { from, to, .. },
                at: Some(_),
                ..
            }) => (*to != *from && *to != *from + 1).then_some(*to),
            _ => None,
        }
    }

    fn grab_title(&mut self, what: TitleDrag, from: Point<Pixels>, cx: &mut Context<Self>) {
        self.drag = Some(Drag::Title { what, from, at: None });
        cx.stop_propagation();
        cx.notify();
    }

    /// Follows the pointer with what is held of a title.
    pub(crate) fn drag_title(&mut self, now: Point<Pixels>) {
        let Some(Drag::Title { what, from, at }) = &mut self.drag else {
            return;
        };
        *at = Some(now);
        match what {
            TitleDrag::Move { to, .. } => {
                let places = self.bom.titles.borrow();
                let before = places.values().filter(|r| r.x + r.w / 2. < f32::from(now.x));
                *to = before.count();
            }
            TitleDrag::Edge { column, width } => {
                let width = *width + f32::from(now.x - from.x);
                self.settings.bom.now.resize(column, Some(width));
            }
        }
    }

    pub(crate) fn drop_title(&mut self, what: TitleDrag, land: bool, cx: &mut Context<Self>) {
        match what {
            TitleDrag::Move { from, to, .. } if land => self.move_column(from, to, cx),
            TitleDrag::Move { .. } => {}
            TitleDrag::Edge { column, width } if !land => {
                self.change_columns(cx, |set| set.resize(&column, Some(width)))
            }
            TitleDrag::Edge { .. } => self.save_settings_soon(cx),
        }
    }
}
