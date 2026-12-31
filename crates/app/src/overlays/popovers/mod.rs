//! The small windows that open under a button. This file opens them, frames them and holds the rows they share.
//!
//! - `board_view`: what the board shows, and `board_view_3d` what it shows in 3D; `selection_filter`: what a click can select
//! - `customise`: what the window shows; its pages `layout_page`: layouts and panels, and `toolbar_page`: the tools
//! - `numbering`: numbering the parts of the schematic
//! - `appearance`: schemes, and `board_colours` the colours of layers and of all else on the board
//!
//! The one for a colour is in `colouring`, the one for the columns of the bill of materials is in `bom`, those for pasting as an array and for repeating a
//! layout in `editing`, the one for importing a DXF drawing in `dxf_import`, the one for adding a layout need in
//! `layout_needs`, the one for the source of a load in `simulate`, the one for comparing with an earlier version in `compare`, the one for saving a version in
//! `versions`, those for
//! teardrops, stitching, shielding, tidying and thermal spokes in `copper_jobs`, the one for fanning out a part in
//! `fanout`, the one for placing parts in `autoplacing`, that for the silkscreen in `silkscreen`, those for routing and unrouting nets in `autorouting`, the
//! one for the grid in `grids`, and those for blocks in `blocks`.

mod appearance;
mod board_colours;
mod board_view;
mod board_view_3d;
mod customise;
mod layout_page;
mod numbering;
mod selection_filter;
mod toolbar_page;

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, Entity, IntoElement, Role, Styled, Toggled, Window, div, prelude::*, px,
};
use gpui_base::input::InputState;

use crate::{
    layout::Rect,
    overlays::{OverlayContent, view::room_beside},
    widgets::{MENU, button, field, floating, follows, press, quiet, wash},
    workspace::Workspace,
};

pub(crate) use customise::{FOOT, Page, can_be_hidden, customises};

/// The small windows that open under a button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Popover {
    View,
    Filter,
    LayerColours,
    /// A colour for something, which `colouring` holds.
    Colour,
    Customise(Page),
    Numbering,
    Columns,
    /// How to paste what was copied as an array, which `editing` holds.
    Array,
    /// Which parts to lay out like the selected ones, which `editing` holds.
    Repeat,
    /// How to import a DXF drawing, which `dxf_import` holds.
    Dxf,
    /// What to compare the design with, which `compare` holds.
    Compare,
    /// What to call the next version, which `versions` holds.
    Version,
    /// The jobs over much copper, which `copper_jobs` holds.
    SupplyAreas,
    Teardrops,
    Stitch,
    Shield,
    Tidy,
    MatchLengths,
    PadVias,
    Spokes,
    /// Something the layout needs, which `layout_needs` holds.
    LayoutNeed,
    /// Where a load is from, which `simulate` holds.
    Sourcing,
    /// How to fan out the selected part, which `fanout` holds.
    Fanout,
    /// Which parts to place and how close, which `autoplacing` holds.
    Autoplace,
    /// What to write on the silkscreen, which `silkscreen` holds.
    Silkscreen,
    /// Which nets to route and on which layers, which `autorouting` holds.
    Autoroute,
    /// Which nets to take the tracks of, which `autorouting` holds as well.
    Unroute,
    /// The grid and the origins of the board, which `grids` holds.
    Grid,
    /// What to call the block that is saved, and which one to place or lay out from. `blocks` holds both.
    SaveBlock,
    Blocks,
}

/// Wide enough for the five pages of Customise as tabs, and for what is written in words.
fn width(pop: Popover) -> f32 {
    match pop {
        Popover::Customise(_)
        | Popover::Version
        | Popover::Repeat
        | Popover::SaveBlock
        | Popover::Blocks
        | Popover::Silkscreen => 368.,
        // As wide as the styles of net colours are beside each other.
        Popover::View => 296.,
        _ => 252.,
    }
}

impl Workspace {
    pub(crate) fn open_popover(&mut self, pop: Popover, at: Option<Rect>, window: &mut Window, cx: &mut Context<Self>) {
        let mid = f32::from(window.viewport_size().width) / 2. - 126.;
        self.open_overlay(
            OverlayContent::Popover(pop),
            at.unwrap_or(Rect::new(mid, 62., 0., 0.)),
            window,
            cx,
        );
    }

    pub(super) fn popover_view(&mut self, pop: Popover, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let theme = self.theme.clone();
        let list: Vec<AnyElement> = match pop {
            Popover::View => self.board_view_popover(window, cx),
            Popover::Filter => self.selection_filter_popover(cx),
            Popover::LayerColours => self.layer_colours_popover(cx),
            Popover::Colour => self.colour_popover(cx),
            Popover::Customise(page) => self.customise_popover(page, window, cx),
            Popover::Numbering => self.numbering_popover(cx),
            Popover::Columns => self.columns_popover(window, cx),
            Popover::Array => self.array_popover(window, cx),
            Popover::Repeat => self.repeat_popover(cx),
            Popover::Dxf => self.dxf_popover(window, cx),
            Popover::Compare => self.compare_popover(cx),
            Popover::Version => self.version_popover(window, cx),
            Popover::SupplyAreas => self.supply_areas_popover(window, cx),
            Popover::Teardrops => self.teardrops_popover(window, cx),
            Popover::Stitch => self.via_rows_popover(false, window, cx),
            Popover::Shield => self.via_rows_popover(true, window, cx),
            Popover::Tidy => self.tidy_popover(cx),
            Popover::MatchLengths => self.match_lengths_popover(window, cx),
            Popover::PadVias => self.pad_vias_popover(cx),
            Popover::Spokes => self.spokes_popover(cx),
            Popover::LayoutNeed => self.layout_need_popover(window, cx),
            Popover::Sourcing => self.sourcing_popover(window, cx),
            Popover::Fanout => self.fanout_popover(window, cx),
            Popover::Autoplace => self.autoplace_popover(window, cx),
            Popover::Silkscreen => self.silkscreen_popover(window, cx),
            Popover::Autoroute => self.autoroute_popover(window, cx),
            Popover::Grid => self.grid_popover(window, cx),
            Popover::SaveBlock => self.save_block_popover(window, cx),
            Popover::Blocks => self.blocks_popover(window, cx),
            Popover::Unroute => self.unroute_popover(cx),
        };
        let name = match pop {
            Popover::View => "Board display options",
            Popover::Filter => "Selection filter",
            Popover::LayerColours => "Layer colours",
            Popover::Colour => "Colour",
            Popover::Customise(_) => "Customise",
            Popover::Numbering => "Number the parts",
            Popover::Columns => "Columns and presets",
            Popover::Array => "Paste as an array",
            Popover::Repeat => "Repeat this layout",
            Popover::Dxf => "Import a DXF drawing",
            Popover::Compare => "Compare with earlier version",
            Popover::Version => "Save a version",
            Popover::SupplyAreas => "Add supply areas",
            Popover::Teardrops => "Teardrops",
            Popover::Stitch => "Stitch with vias",
            Popover::Shield => "Shield with vias",
            Popover::Tidy => "Tidy tracks",
            Popover::MatchLengths => "Match lengths",
            Popover::PadVias => "Add vias at pads",
            Popover::Spokes => "Add missing thermal spokes",
            Popover::LayoutNeed => "Add a layout need",
            Popover::Sourcing => "Source of a load",
            Popover::Fanout => "Fan out a part",
            Popover::Autoplace => "Place parts automatically",
            Popover::Silkscreen => "Mark up silkscreen",
            Popover::Autoroute => "Route nets",
            Popover::Grid => "Grid and origins",
            Popover::SaveBlock => "Save as a block",
            Popover::Blocks => "Blocks",
            Popover::Unroute => "Unroute nets",
        };
        // It can be open over another, which keeps its place.
        let scroll = if pop == Popover::Colour { "colour" } else { "pop" };
        let at = self.overlay.as_ref().map_or(Rect::default(), |overlay| overlay.at);
        let high = room_beside(at, f32::from(window.viewport_size().height));
        div().child(follows(
            floating(&theme, MENU)
                .id("pop")
                .debug_selector(|| "pop".into())
                .role(Role::Dialog)
                .aria_label(name)
                .w(px(width(pop)))
                .max_h(px(high))
                .overflow_y_scroll()
                .px(px(14.))
                .pt(px(4.))
                .pb(px(14.)),
            &self.scroll(scroll),
            div().children(list),
        ))
    }

    /// Something the user saved under a name, to use again or delete. `on` marks the one in use.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn saved_row(
        &self,
        i: usize,
        what: &str,
        name: String,
        on: bool,
        again: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        more: Option<AnyElement>,
        delete: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> AnyElement {
        let theme = &self.theme;
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                press(("mine", i), format!("Use the {what} {name}"), theme)
                    .flex_1()
                    .min_w_0()
                    .h(px(25.))
                    .px(px(9.))
                    .rounded(px(8.))
                    .hover(|s| s)
                    .when(on, |s| s.bg(theme.raised))
                    .aria_toggled(if on { Toggled::True } else { Toggled::False })
                    .child(wash(theme.raised, 8.))
                    .child(div().relative().min_w_0().truncate().child(name.clone()))
                    .on_click(again),
            )
            .children(more)
            .child(
                quiet(("forget", i), "Delete", false, theme)
                    .aria_label(format!("Delete the {what} {name}"))
                    .on_click(delete),
            )
            .into_any_element()
    }

    /// A box for a name, and a button to save under it.
    pub(crate) fn save_row(
        &self,
        name: &Entity<InputState>,
        word: &'static str,
        save: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        window: &Window,
        cx: &App,
    ) -> AnyElement {
        div()
            .flex()
            .gap(px(4.))
            .mt(px(6.))
            .child(field(name, &self.theme, window, cx).flex_1().min_w_0())
            .child(button("save", word, &self.theme).on_click(save))
            .into_any_element()
    }
}
