//! The colours of solder mask and silkscreen. They are part of the board's stack, so that its maker gets them too.

use std::sync::Arc;

use ecad_edit::{Command, StackEdit};
use ecad_model::{LayerKind, Side};
use ecad_render::three::{COVERS, cover_colour};
use gpui::{AnyElement, Context, IntoElement, div, prelude::*, px, rgb};

use super::Coloured;
use crate::{
    drawings::card::shown,
    theme::to_hex,
    widgets::{heading, press, tick, tip},
    workspace::Workspace,
};

const KINDS: [(LayerKind, &str); 2] = [(LayerKind::Mask, "Mask colour"), (LayerKind::Silk, "Silkscreen colour")];

impl Workspace {
    /// The colours that makers have for both, for one side or for both sides.
    pub(crate) fn cover_colours(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let is_apart = self.board_3d.options.apart || self.covers_differ();
        let mut out = vec![];
        for (kind, title) in KINDS {
            out.push(heading(title).into_any_element());
            if is_apart {
                out.push(self.cover_colour_row(kind, Some(Side::Top), cx));
                out.push(self.cover_colour_row(kind, Some(Side::Bottom), cx));
            } else {
                out.push(self.cover_colour_row(kind, None, cx));
            }
        }
        let apart = tick("coversapart", "Top and bottom apart", is_apart, &self.theme)
            .debug_selector(|| "coversapart".into())
            .on_click(cx.listener(move |this, _, _, cx| this.set_covers_apart(!is_apart, cx)));
        out.push(apart.into_any_element());
        out
    }

    fn cover_colour_row(&self, kind: LayerKind, side: Option<Side>, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let own = self.cover_in_file(kind, side.unwrap_or(Side::Top));
        let of = format!(
            "{} {}",
            word(kind),
            side.map_or("both", |side| if side == Side::Top { "top" } else { "bottom" })
        );
        let dots = COVERS.map(|(name, colour)| {
            let on = own.as_deref().is_some_and(|own| own.eq_ignore_ascii_case(name));
            let id = format!("{of} {name}");
            press(gpui::SharedString::from(id.clone()), name, theme)
                .debug_selector(move || id)
                .aria_selected(on)
                .size(px(22.))
                .rounded(px(11.))
                .bg(rgb(colour))
                .border_1()
                .border_color(theme.line)
                .when(on, |s| s.border_2().border_color(theme.act))
                .tooltip(tip(theme, name, String::new()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.end_nudging();
                    this.board_3d.options.mask = true;
                    let colour = (!on).then(|| name.into());
                    this.edit(&cover_edit(kind, side, colour), cx);
                }))
        });
        let mixed = own.filter(|own| own.starts_with('#'));
        let shown = mixed.map(|_| self.cover_shown(kind, side.unwrap_or(Side::Top)));
        let id = format!("{of} own");
        let other = self
            .colour_opener(
                gpui::SharedString::from(id.clone()),
                "Other colour",
                Coloured::Cover(kind, side),
                shown,
                cx,
            )
            .debug_selector(move || id)
            .tooltip(tip(theme, "Other colour", String::new()));
        let name = side.map(|side| {
            let name = if side == Side::Top { "Top" } else { "Bottom" };
            div().flex_none().w(px(42.)).text_color(theme.ink2).child(name)
        });
        let row = div().flex().items_center().gap(px(6.)).py(px(4.));
        row.children(name).children(dots).child(other).into_any_element()
    }

    /// What the board's file says of a colour, if anything.
    pub(super) fn cover_in_file(&self, kind: LayerKind, side: Side) -> Option<Arc<str>> {
        let board = &self.design.board;
        let layer = board
            .layers
            .iter()
            .find(|layer| layer.kind == kind && layer.side == side)?;
        let sheet = board.stackup.iter().find(|sheet| sheet.name == layer.name)?;
        sheet.colour.clone()
    }

    /// The colour it has in 3D.
    pub(super) fn cover_shown(&self, kind: LayerKind, side: Side) -> u32 {
        to_hex(shown(cover_colour(&self.design.board, kind, side)))
    }

    fn covers_differ(&self) -> bool {
        let differs = |kind| self.cover_in_file(kind, Side::Top) != self.cover_in_file(kind, Side::Bottom);
        KINDS.into_iter().any(|(kind, _)| differs(kind))
    }

    /// Has both sides chosen one by one, or gives the bottom what the top has.
    fn set_covers_apart(&mut self, apart: bool, cx: &mut Context<Self>) {
        self.board_3d.options.apart = apart;
        if !apart && self.covers_differ() {
            let same = KINDS.map(|(kind, _)| cover_edit(kind, None, self.cover_in_file(kind, Side::Top)));
            self.edit_all(&same, cx);
        }
        cx.notify();
    }
}

fn word(kind: LayerKind) -> &'static str {
    if kind == LayerKind::Mask { "mask" } else { "silkscreen" }
}

pub(super) fn cover_edit(kind: LayerKind, side: Option<Side>, colour: Option<Arc<str>>) -> Command {
    Command::Stack(StackEdit::Colour { kind, side, colour })
}

/// A colour of the user's own as KiCad writes it. It lets copper show through the mask as much as KiCad does.
pub(super) fn own_cover(kind: LayerKind, colour: u32) -> Arc<str> {
    let alpha = if kind == LayerKind::Mask { 0xd4 } else { 0xff };
    format!("#{colour:06X}{alpha:02X}").into()
}
