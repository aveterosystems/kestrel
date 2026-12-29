//! What opens over the window: menus, small windows, the palette and About. Only one is
//! open at a time, but for a menu or the picker of a colour over the window it was opened from.
//!
//! - `view`: drawing the one that is open, where it belongs; `window`: the frame of the small windows
//! - `keyboard`: the keys that work in it
//! - `menu`: a menu, from the menu bar or anywhere else; `menu_view`: drawing it
//! - `context_menus`: what a right click offers
//! - `palette`: searching commands, parts, nets and sheets; `fuzzy`: how well a name matches
//! - `popovers`: the small windows that open under a button
//! - `about`: what this program is
//!
//! The window that updates the board from the schematic is in `board_update`.
//! A page of a datasheet is in `assistant::documents`.
//! The Export window is in `export`, that of the layers and rules in `board_setup`, Settings in
//! `settings_window`, the part browser in `parts`, and the
//! windows that make a part in `making`.

mod about;
mod context_menus;
mod fuzzy;
mod keyboard;
mod menu;
mod menu_view;
mod palette;
mod popovers;
mod view;
mod window;

use std::time::Instant;

use gpui::{Context, FocusHandle, ScrollStrategy, UniformListScrollHandle, Window};

use crate::{layout::Rect, overlays::palette::Found, workspace::Workspace};

pub(crate) use menu::MenuLine;
pub(crate) use palette::FoundKind;
pub(crate) use popovers::{FOOT, Page, Popover, can_be_hidden, customises};
pub(crate) use window::{INSET, room_for_window};

/// What can open over the window.
pub(crate) enum OverlayContent {
    /// The lines, and which menu of the bar they belong to.
    Menu(Vec<Option<MenuLine>>, Option<usize>),
    Popover(Popover),
    /// Everything, or only one kind.
    Palette(Option<FoundKind>),
    About,
    /// The window of `board_update`.
    Update,
    /// The window of `export`.
    Export,
    /// The window of `board_setup`.
    Setup,
    /// The window of `settings_window`.
    Settings,
    /// The window of `parts`.
    Parts,
    /// The windows of `making`.
    Making,
    /// The window of `proposals::new_parts`.
    NewParts,
    /// A page of a document, of `datasheets`.
    Page,
    /// The list of footprints for symbols, also of `parts`.
    Footprints,
}

/// What is open over the window now.
pub(crate) struct Overlay {
    pub(crate) what: OverlayContent,
    at: Rect,
    since: Instant,
    pub closing: Option<Instant>,
    /// Where the keyboard goes back to.
    back: Option<FocusHandle>,
    focus: FocusHandle,
    at_row: Option<usize>,
    /// The line of a menu whose own lines are open beside it, on which side they are, and where the pointer was last.
    branch: Option<menu::Branch>,
    opens_left: bool,
    pointer: gpui::Point<gpui::Pixels>,
    found: Vec<Found>,
    scroll: UniformListScrollHandle,
    /// The window a menu or the picker of a colour was opened from, which is there again once that shuts. The same goes for a page of a datasheet.
    pub(crate) under: Option<Box<Overlay>>,
}

impl Workspace {
    pub(crate) fn open_overlay(&mut self, what: OverlayContent, at: Rect, window: &mut Window, cx: &mut Context<Self>) {
        let menu = matches!(what, OverlayContent::Menu(..));
        let is_page = matches!(what, OverlayContent::Page);
        let is_colour = matches!(what, OverlayContent::Popover(Popover::Colour));
        let stays = |o: &mut Overlay| {
            if is_page {
                // Its figures are held against the page and back.
                return matches!(o.what, OverlayContent::NewParts) && o.closing.is_none();
            }
            let keeps = matches!(
                o.what,
                OverlayContent::Setup
                    | OverlayContent::Settings
                    | OverlayContent::Making
                    | OverlayContent::Popover(
                        Popover::Dxf
                            | Popover::Grid
                            | Popover::LayerColours
                            | Popover::LayoutNeed
                            | Popover::SupplyAreas
                    )
            );
            (menu || is_colour) && o.closing.is_none() && keeps
        };
        let under = self.overlay.take_if(stays).map(Box::new);
        // Going from one straight to the next, the keyboard still returns to where it began.
        let back = match self.overlay.take() {
            Some(o) if o.closing.is_none() => o.back,
            _ => window.focused(cx),
        };
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        self.scrolls.remove("colour");
        if !is_colour {
            self.colouring = None;
            self.scrolls.remove("pop");
        }
        self.scrolls.remove("export");
        if under.is_none() {
            self.scrolls.remove("setup");
            self.scrolls.remove("settings");
        }
        self.overlay = Some(Overlay {
            what,
            at,
            since: Instant::now(),
            closing: None,
            back,
            focus,
            at_row: None,
            branch: None,
            opens_left: false,
            pointer: gpui::Point::default(),
            found: vec![],
            scroll: UniformListScrollHandle::new(),
            under,
        });
        if menu && window.last_input_was_keyboard() {
            self.menu_step(1);
        }
        cx.notify();
    }

    /// Whether the window that updates the board is open and not on its way out.
    pub(crate) fn shows_update(&self) -> bool {
        let open = self.overlay.as_ref().filter(|o| o.closing.is_none());
        open.is_some_and(|o| matches!(o.what, OverlayContent::Update))
    }

    /// Whether the window of `board_setup` is open and not on its way out. It may be under one of its menus.
    pub(crate) fn shows_setup(&self) -> bool {
        let open = self.overlay.as_ref().filter(|o| o.closing.is_none());
        let is_setup = |o: &Overlay| matches!(o.what, OverlayContent::Setup);
        open.is_some_and(|o| is_setup(o) || o.under.as_deref().is_some_and(is_setup))
    }

    /// Whether the keyboard is on what is open itself, and not on one of its buttons.
    pub(crate) fn overlay_has_keyboard(&self, window: &Window) -> bool {
        self.overlay.as_ref().is_some_and(|o| o.focus.is_focused(window))
    }

    pub(crate) fn overlay_scroll(&self) -> UniformListScrollHandle {
        self.overlay.as_ref().map(|o| o.scroll.clone()).unwrap_or_default()
    }

    pub(crate) fn scroll_overlay_to(&self, line: usize, how: ScrollStrategy) {
        if let Some(overlay) = &self.overlay {
            overlay.scroll.scroll_to_item(line, how);
        }
    }

    /// Whether this is open and not on its way out.
    pub(crate) fn shows_export(&self) -> bool {
        let open = self.overlay.as_ref().filter(|o| o.closing.is_none());
        open.is_some_and(|o| matches!(o.what, OverlayContent::Export))
    }

    /// Takes the keyboard back to the Export window when the button that had it goes, so that Enter goes on.
    pub(crate) fn focus_export(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(overlay) = self.overlay.as_ref().filter(|_| self.shows_export()) {
            overlay.focus.focus(window, cx);
        }
    }

    /// Shuts all that is open, a menu and the window under it alike.
    pub(crate) fn close_overlays(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        while self.overlay.as_ref().is_some_and(|o| o.closing.is_none()) {
            self.close_overlay(window, cx);
        }
    }

    pub(crate) fn close_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_capture(cx);
        if let Some(o) = &mut self.overlay
            && o.closing.is_none()
        {
            o.closing = Some(Instant::now());
            let (back, under) = (o.back.take(), o.under.take());
            match (back, &under) {
                (Some(f), _) => f.focus(window, cx),
                (None, Some(under)) => under.focus.focus(window, cx),
                (None, None) => self.focus.focus(window, cx),
            }
            if let Some(under) = under {
                self.colouring = None;
                self.overlay = Some(*under);
            }
            cx.notify();
        }
    }
}
