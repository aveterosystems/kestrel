//! The strip under the board: a tab for each copper layer and each printed layer, then how the other layers are
//! drawn and what else the board shows. It is there whenever the board is, in the same place, so nothing moves.

use ecad_model::LayerKind;
use gpui::{
    AnyElement, Context, Div, IntoElement, MouseButton, ParentElement, Stateful, Styled, Toggled, Window, prelude::*,
    px,
};

use crate::{
    drawings::{
        shows::{OtherLayers, PRINTED_LAYERS},
        strips::{MenuLines, StripTab, strip_tab, tab_width},
    },
    layout::Rect,
    overlays::{MenuLine, OverlayContent, Popover},
    widgets::{Seg, choice, chooser, opens, quiet, seg, tip},
    workspace::Workspace,
};

/// The room taken by what follows the tabs: how the other layers are drawn, the View button and the gaps.
const AFTER_TABS: f32 = 206.;
/// The same when how the other layers are drawn is a menu, in a narrow strip.
const AFTER_TABS_NARROW: f32 = 136.;
/// The same when how the other layers are drawn is in the menu of the tabs that do not fit, in a tiny strip.
const AFTER_TABS_TINY: f32 = 66.;
/// Below this width how the other layers are drawn folds into a menu, to leave room for the tabs.
const NARROW: f32 = 420.;
/// Below this width it goes into the menu of the tabs that do not fit, so the tab in use is never cut off.
const TINY: f32 = 300.;
const OTHERS: [(OtherLayers, &str, &str); 3] = [
    (OtherLayers::Show, "All", "Draw every layer"),
    (OtherLayers::Dim, "Dim", "Dim the other layers"),
    (OtherLayers::Hide, "Only", "Draw only this layer"),
];
/// The space before the first printed layer, which parts them from the copper.
const PART: f32 = 10.;

impl Workspace {
    /// The strip under the drawing in area `pane`.
    pub(super) fn layer_strip(&self, pane: usize, rect: Rect, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let tabs = self.layer_tabs(window, cx);
        let (tiny, narrow) = (rect.w < TINY, rect.w < NARROW);
        let after = if tiny {
            AFTER_TABS_TINY
        } else if narrow {
            AFTER_TABS_NARROW
        } else {
            AFTER_TABS
        };
        let tail = tiny.then_some(other_layers_lines as MenuLines);
        self.strip(("layerstrip", pane), "Layers", rect)
            .child(self.tab_row(
                "morelayers",
                tabs,
                (rect.w - after, Some(self.board_shows.layer)),
                (layer_line, tail),
                cx,
            ))
            .when(!tiny, |s| {
                s.child(if narrow {
                    self.other_layers_menu(cx)
                } else {
                    self.other_layers(cx)
                })
            })
            .child(self.board_view_button(cx))
            .into_any_element()
    }

    /// A tab for each copper layer from the top, then the printed layers.
    fn layer_tabs(&self, window: &Window, cx: &mut Context<Self>) -> Vec<StripTab> {
        let (theme, design) = (&self.theme, &self.design);
        let copper = design.facts.copper.iter().enumerate().map(|(i, l)| {
            let name = design.layer_name(*l).to_owned();
            let on = i == self.board_shows.layer;
            let about = format!("{}. Right-click to hide, hold to see it alone.", design.facts.role[i]);
            let width = tab_width(&name, true, window);
            let tab = strip_tab(
                ("layer", i),
                name,
                Some(self.layer_colour(i)),
                on,
                self.layer_seen(i),
                theme,
            )
            .tooltip(tip(theme, about, String::new()))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| this.hold_layer(i, cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| this.release_layer(i, false, cx)),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.release_layer(i, true, cx)))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _, _, cx| this.toggle_seen(i, cx)),
            );
            StripTab { tab, width }
        });
        let printed = PRINTED_LAYERS.into_iter().enumerate().map(|(k, (id, name))| {
            let seen = self.board_shows.extras.contains(id);
            let first = k == 0;
            // They cannot be worked on, so a click shows or hides them.
            let tab = strip_tab(id, name, Some(self.printed_colour(id)), false, seen, theme)
                .when(first, |s| s.ml(px(PART)))
                .aria_toggled(if seen { Toggled::True } else { Toggled::False })
                .tooltip(tip(theme, "Click to show or hide", String::new()))
                .on_click(cx.listener(move |this, _, _, cx| this.show_extra(id, cx)))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, _, _, cx| this.show_extra(id, cx)),
                );
            let width = tab_width(name, true, window) + if first { PART } else { 0. };
            StripTab { tab, width }
        });
        copper.chain(printed).collect()
    }

    fn layer_seen(&self, i: usize) -> bool {
        self.board_shows.seen.get(i).copied().unwrap_or(true)
    }

    fn toggle_seen(&mut self, i: usize, cx: &mut Context<Self>) {
        if let Some(s) = self.board_shows.seen.get_mut(i) {
            *s = !*s;
        }
        cx.notify();
    }

    fn printed_colour(&self, id: &str) -> gpui::Hsla {
        match id {
            "silk" => self.colour_of_kind(LayerKind::Silk),
            "mask" => self.colour_of_kind(LayerKind::Mask),
            "paste" => self.colour_of_kind(LayerKind::Paste),
            _ => self.theme.ink3,
        }
    }

    /// Whether the layers other than the one being worked on are drawn, dimmed or left out.
    fn other_layers(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let on = OTHERS.iter().position(|o| o.0 == self.board_shows.others);
        let keys = ["lall", "ldim", "lonly"].map(|k| self.keys.text(k));
        let list = OTHERS.iter().zip(keys).map(|((_, name, about), key)| {
            let mut c = choice(*name);
            c.tip = Some(((*about).into(), key));
            c
        });
        seg(
            "others",
            Seg::Plain,
            list.collect(),
            on,
            &self.theme,
            cx,
            move |this, i, _, cx| {
                this.board_shows.others = OTHERS[i].0;
                cx.notify();
            },
        )
        .flex_none()
        .aria_label("Other layers")
    }

    /// The same choice as a menu, which takes less room.
    fn other_layers_menu(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = &self.theme;
        let now = OTHERS
            .iter()
            .find(|o| o.0 == self.board_shows.others)
            .map_or("All", |o| o.1);
        let button = chooser("others", "Other layers", now, theme)
            .flex_none()
            .h(px(26.))
            .px(px(8.));
        opens(button, cx, |this, at, window, cx| {
            let list = other_layers_lines(this);
            this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
        })
    }

    /// Opens the choice of what the board shows.
    fn board_view_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = &self.theme;
        let view = quiet("view", "View", false, theme).flex_none().tooltip(tip(
            theme,
            "What the board shows",
            self.keys.text("viewopts"),
        ));
        opens(view, cx, |this, at, window, cx| {
            this.open_popover(Popover::View, Some(at), window, cx);
        })
    }
}

/// The line in the menu of a layer whose tab does not fit: copper is picked to work on, a printed layer shown or hidden.
fn layer_line(this: &Workspace, k: usize) -> MenuLine {
    let copper = this.design.facts.copper.len();
    match k.checked_sub(copper).and_then(|p| PRINTED_LAYERS.get(p)) {
        Some(&(id, name)) => {
            MenuLine::new(name, move |this, _, cx| this.show_extra(id, cx)).on(this.board_shows.extras.contains(id))
        }
        None => {
            let name = this
                .design
                .facts
                .copper
                .get(k)
                .map_or("", |l| this.design.layer_name(*l));
            MenuLine::new(name.to_owned(), move |this, _, cx| this.set_layer(k, cx)).on(k == this.board_shows.layer)
        }
    }
}

/// The choice of how the layers other than the one in use are drawn, as lines of a menu under a heading.
fn other_layers_lines(this: &Workspace) -> Vec<Option<MenuLine>> {
    let lines = OTHERS.map(|(others, _, about)| {
        let line = MenuLine::new(about, move |this, _, cx| {
            this.board_shows.others = others;
            cx.notify();
        });
        Some(line.on(others == this.board_shows.others))
    });
    std::iter::once(Some(MenuLine::head("Other layers")))
        .chain(lines)
        .collect()
}
