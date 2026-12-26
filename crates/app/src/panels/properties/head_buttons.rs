//! The buttons under a panel's heading, in one row. Those that do not fit wait under a "…" button at its end, so the
//! heading never takes two rows. What fits is measured as the row is laid out, and the next picture shows it.

use std::{
    cell::RefCell,
    hash::{DefaultHasher, Hash, Hasher},
    rc::Rc,
};

use gpui::{
    Anchor, AnyElement, Bounds, Div, InteractiveElement, IntoElement, ParentElement, Pixels, Stateful,
    StatefulInteractiveElement, Styled, anchored, deferred, div, prelude::FluentBuilder, px,
};

use crate::{
    widgets::{MENU, button, floating},
    workspace::Workspace,
};

/// The room between buttons, and the width of the one that opens the rest.
const GAP: f32 = 5.;
const MORE: f32 = 30.;

/// How the buttons of the heading last drawn fitted, shared with the layout that measures them.
#[derive(Default)]
pub(crate) struct HeadingFit {
    /// Which heading was measured, the widths of its buttons and the room for them.
    key: u64,
    widths: Vec<f32>,
    room: f32,
    /// Whether the buttons that do not fit are open under "…".
    open: bool,
}

/// The fit of headings, which the layout of each picture updates.
pub(crate) type SharedHeadingFit = Rc<RefCell<HeadingFit>>;

/// What measures the heading around the buttons once it is laid out.
type Measure = Box<dyn Fn(Vec<Bounds<Pixels>>, &mut gpui::Window, &mut gpui::App)>;

impl Workspace {
    /// The row of buttons of a heading called `title`, and a listener that measures the heading around it.
    pub(super) fn head_buttons(&self, title: &str, buttons: Vec<Stateful<Div>>) -> (AnyElement, Measure) {
        let key = key_of(title, buttons.len());
        let fit = self.heading_fit.clone();
        let measured = {
            let f = fit.borrow();
            (f.key == key && f.widths.len() == buttons.len()).then(|| (fitting(&f.widths, f.room), f.open))
        };
        let row = div().mt(px(10.)).flex().items_center().gap(px(GAP));
        let row = match measured {
            Some((shown, open)) => self.fitted_row(row, buttons, shown, open),
            None => {
                // Every button once, clipped, to learn how wide each is.
                let widths = fit.clone();
                row.overflow_hidden()
                    .on_children_prepainted(move |b, _, _| {
                        widths.borrow_mut().widths = b.iter().map(|b| f32::from(b.size.width).ceil()).collect();
                    })
                    .children(buttons)
                    .into_any_element()
            }
        };
        let measure = move |bounds: Vec<Bounds<Pixels>>, window: &mut gpui::Window, _: &mut gpui::App| {
            let Some(room) = bounds.last().map(|b| f32::from(b.size.width)) else {
                return;
            };
            let mut f = fit.borrow_mut();
            if f.key != key || f.room != room {
                (f.key, f.room) = (key, room);
                f.open &= measured.is_some();
                window.refresh();
            }
        };
        (row, Box::new(measure))
    }

    /// The buttons that fit, and "…" to open the rest under it.
    fn fitted_row(&self, row: Div, buttons: Vec<Stateful<Div>>, shown: usize, open: bool) -> AnyElement {
        let mut buttons = buttons.into_iter();
        let row = row.children(buttons.by_ref().take(shown));
        if buttons.as_slice().is_empty() {
            return row.into_any_element();
        }
        let (toggle, close) = (self.heading_fit.clone(), self.heading_fit.clone());
        let more = button("head-more", "…", &self.theme)
            .w(px(MORE))
            .px_0()
            .on_click(move |_, window, _| {
                let mut f = toggle.borrow_mut();
                f.open = !f.open;
                window.refresh();
            });
        let rest = floating(&self.theme, MENU)
            .p(px(6.))
            .flex()
            .flex_col()
            .gap(px(GAP))
            .children(buttons)
            .on_mouse_down_out(move |_, window, _| {
                close.borrow_mut().open = false;
                window.refresh();
            });
        let under = div().absolute().right_0().bottom(px(-4.)).child(deferred(
            anchored()
                .anchor(Anchor::TopRight)
                .snap_to_window_with_margin(px(8.))
                .child(rest),
        ));
        row.child(div().relative().child(more).when(open, |s| s.child(under)))
            .into_any_element()
    }
}

/// Which heading this is: its title and how many buttons it has.
fn key_of(title: &str, count: usize) -> u64 {
    let mut hasher = DefaultHasher::new();
    (title, count).hash(&mut hasher);
    hasher.finish()
}

/// How many buttons fit in `room`, keeping room for "…" when not all of them do.
fn fitting(widths: &[f32], room: f32) -> usize {
    let all = widths.iter().sum::<f32>() + GAP * widths.len().saturating_sub(1) as f32;
    if all <= room {
        return widths.len();
    }
    let mut used = MORE;
    widths
        .iter()
        .take_while(|w| {
            used += *w + GAP;
            used <= room
        })
        .count()
}

#[cfg(test)]
mod tests {
    use super::fitting;

    #[test]
    fn what_does_not_fit_leaves_room_for_the_rest_button() {
        assert_eq!(fitting(&[60., 60., 90., 75.], 400.), 4);
        // 60 + 5 + 60 + 5 + 90 + 5 + 30 = 255, over 242.
        assert_eq!(fitting(&[60., 60., 90., 75.], 242.), 2);
        assert_eq!(fitting(&[60., 60., 90., 75.], 300.), 4);
        assert_eq!(fitting(&[60., 60., 90., 75.], 290.), 3);
        assert_eq!(fitting(&[300.], 242.), 0);
        assert_eq!(fitting(&[], 242.), 0);
    }
}
