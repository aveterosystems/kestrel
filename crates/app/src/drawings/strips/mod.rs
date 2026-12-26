//! The strip under each drawing: a tab for each part of what it shows, always in the same place. Tabs that do not
//! fit go in a menu at the end of the row, so the row never scrolls or cuts a name in half.
//!
//! - `layers`: under the board, a tab for each layer, how the others are drawn, and what the board shows
//! - `sheets`: under the schematic, a tab for each sheet
//! - `solo_layer`: a copper layer held down shows alone

mod layers;
mod sheets;
mod solo_layer;

use gpui::{
    AnyElement, BoxShadow, Context, Div, Hsla, ParentElement, Role, SharedString, Stateful, Styled, TextRun, Window,
    div, font, prelude::*, px,
};

pub(crate) use solo_layer::SoloLayer;

use crate::{
    layout::Rect,
    overlays::{MenuLine, OverlayContent},
    theme::Theme,
    widgets::{chooser, opens, place, press, swatch},
    workspace::Workspace,
};

/// A tab's width besides its name and swatch: its padding and edge.
const TAB_FRAME: f32 = 20.;
/// A swatch and the gap after it.
const SWATCH: f32 = 14.;
/// The width of the button that opens the rest.
const MORE: f32 = 56.;

/// The line in the menu of the tab at an index.
pub(super) type TabLine = fn(&Workspace, usize) -> MenuLine;
/// Lines that always end the menu of a strip.
pub(super) type MenuLines = fn(&Workspace) -> Vec<Option<MenuLine>>;

/// One tab, with the room it needs.
pub(super) struct StripTab {
    pub tab: Stateful<Div>,
    /// The width of its name and swatch, for working out what fits.
    pub width: f32,
}

/// A tab's width: its name as the window draws it, and its swatch if it has one.
pub(super) fn tab_width(name: &str, swatch: bool, window: &Window) -> f32 {
    let run = TextRun {
        len: name.len(),
        font: font("Geist"),
        ..Default::default()
    };
    let line = window
        .text_system()
        .shape_line(name.to_owned().into(), px(12.5), &[run], None);
    // Rounded up, so a tab is never cut off by a fraction of a pixel.
    TAB_FRAME + f32::from(line.width).ceil() + if swatch { SWATCH } else { 0. }
}

/// Which tabs show in `room`: as many as fit from the first, keeping room for the button that opens the rest, with
/// `keep` always among them in place of the last.
pub(super) fn showing(widths: &[f32], room: f32, keep: Option<usize>) -> Vec<usize> {
    let mut shown: Vec<usize> = (0..fitting(widths, room)).collect();
    if let Some(k) = keep.filter(|k| *k < widths.len() && !shown.contains(k)) {
        shown.pop();
        shown.push(k);
    }
    shown
}

/// How many of the tabs fit in `room`, keeping room for the button that opens the rest when not all of them do.
fn fitting(widths: &[f32], room: f32) -> usize {
    if widths.iter().sum::<f32>() <= room {
        return widths.len();
    }
    let mut used = MORE;
    widths
        .iter()
        .take_while(|w| {
            used += *w;
            used <= room
        })
        .count()
}

impl Workspace {
    /// Puts the strips under the drawings: the sheets under the schematic and the layers under the board.
    pub(crate) fn strips(
        &self,
        feet: [Rect; 2],
        schematic_first: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut out = vec![];
        for (i, rect) in feet.into_iter().enumerate() {
            if rect.w < 1. || rect.h < 1. {
                continue;
            }
            out.push(if i == 0 && schematic_first {
                self.sheet_strip(rect, window, cx)
            } else if self.in_footprint() {
                self.footprint_strip(rect)
            } else if self.in_symbol() {
                self.symbol_strip(rect)
            } else {
                self.layer_strip(i, rect, window, cx)
            });
        }
        out
    }

    /// The ground of a strip under a drawing, rounded where it meets a corner of the middle panel.
    pub(crate) fn strip(&self, id: impl Into<gpui::ElementId>, label: &'static str, rect: Rect) -> Stateful<Div> {
        let corners = self.strip_corners(rect);
        place(rect)
            .id(id)
            .role(Role::Toolbar)
            .aria_label(label)
            .rounded_bl(corners.bottom_left)
            .rounded_br(corners.bottom_right)
            .border_t_1()
            .border_color(self.theme.line)
            .flex()
            .items_center()
            .gap(px(6.))
            .px(px(6.))
    }

    /// The tabs that fit in `room`, with the one in use, then a button with the number of the rest, which lists
    /// them in a menu. `menu` gives the line of the tab at an index, and `tail` any lines that always end the menu,
    /// in which case the button is always there.
    pub(super) fn tab_row(
        &self,
        id: &'static str,
        tabs: Vec<StripTab>,
        (room, in_use): (f32, Option<usize>),
        (menu, tail): (TabLine, Option<MenuLines>),
        cx: &mut Context<Self>,
    ) -> Div {
        let widths: Vec<f32> = tabs.iter().map(|t| t.width).collect();
        let shown = showing(&widths, room, in_use);
        let rest: Vec<usize> = (0..tabs.len()).filter(|k| !shown.contains(k)).collect();
        let more = (!rest.is_empty() || tail.is_some()).then(|| {
            let count = if rest.is_empty() {
                "More".into()
            } else {
                format!("+{}", rest.len())
            };
            let button = chooser(id, "More", count, &self.theme)
                .flex_none()
                .h(px(26.))
                .px(px(8.))
                .text_color(self.theme.ink2);
            opens(button, cx, move |this, at, window, cx| {
                let mut list: Vec<_> = rest.iter().map(|k| Some(menu(this, *k))).collect();
                if let Some(tail) = tail {
                    if !list.is_empty() {
                        list.push(None);
                    }
                    list.extend(tail(this));
                }
                this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
            })
        });
        let shown = tabs.into_iter().enumerate().filter(|(k, _)| shown.contains(k));
        // Only the tabs are cut off when even the one in use does not fit, never the button.
        let row = div().min_w_0().flex().items_center().gap(px(2.)).overflow_hidden();
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(2.))
            .child(row.children(shown.map(|(_, t)| t.tab)))
            .children(more)
    }
}

/// One tab: its colour if it has one and its name, lit while it is the one in use and faint while it is hidden.
pub(super) fn strip_tab(
    id: impl Into<gpui::ElementId>,
    name: impl Into<SharedString>,
    colour: Option<Hsla>,
    on: bool,
    seen: bool,
    theme: &Theme,
) -> Stateful<Div> {
    let name = name.into();
    press(id, name.clone(), theme)
        .aria_selected(on)
        .flex_none()
        .h(px(26.))
        .px(px(9.))
        .gap(px(6.))
        .rounded(px(6.))
        .text_color(if on { theme.ink } else { theme.ink2 })
        // Edged like the other tabs in use, so it stands out on a light strip too; clear when off, so nothing moves.
        .border_1()
        .border_color(if on { theme.line } else { gpui::transparent_black() })
        .when(on, |s| s.bg(theme.thumb))
        .when(on && !theme.dark, |s| {
            s.shadow(vec![
                BoxShadow::new(px(0.), px(1.), theme.ink.opacity(0.16)).blur_radius(px(3.)),
            ])
        })
        .when(!seen, |s| s.opacity(0.45))
        .children(colour.map(swatch))
        .child(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tab_in_use_always_shows_in_place_of_the_last_that_fits() {
        assert_eq!(showing(&[50.; 4], 160., Some(3)), [0, 3]);
        assert_eq!(showing(&[50.; 4], 160., Some(0)), [0, 1]);
        assert_eq!(showing(&[50.; 4], 10., Some(3)), [3]);
        assert_eq!(showing(&[50., 50.], 100., Some(1)), [0, 1]);
    }

    #[test]
    fn all_fit_without_a_button_and_otherwise_the_button_takes_its_room() {
        assert_eq!(fitting(&[50., 50.], 100.), 2);
        assert_eq!(fitting(&[50., 50., 50.], 149.), 1);
        assert_eq!(fitting(&[50.; 4], 160.), 2);
        assert_eq!(fitting(&[50.], 10.), 0);
        assert_eq!(fitting(&[], 0.), 0);
    }
}
