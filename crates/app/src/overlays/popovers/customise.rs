//! Changing what the window shows, with the window in sight. One page for each part of it.

use gpui::{AnyElement, App, Context, IntoElement, MouseDownEvent, Styled, Window, div, prelude::*, px};

use crate::{
    layout::{Part, Rect},
    overlays::{OverlayContent, Popover},
    panels::tables::TABS,
    widgets::{heading, quiet, tabs, tick},
    workspace::{View, Workspace},
};

/// The pages, in the order of their tabs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Page {
    #[default]
    Layout,
    Toolbar,
    Tables,
    Properties,
    Foot,
}

const PAGES: [(Page, &str); 5] = [
    (Page::Layout, "Layout"),
    (Page::Toolbar, "Toolbar"),
    (Page::Tables, "Tables"),
    (Page::Properties, "Properties"),
    (Page::Foot, "Foot"),
];

/// The titled parts of the properties, by what is selected. Those with one name go together.
const SECTIONS: [(&str, &[&str]); 5] = [
    (
        "Board",
        &[
            "Routing",
            "Copper by layer",
            "Part names",
            "Rules of missing nets",
            "Parts",
            "Title block",
            "Page",
        ],
    ),
    (
        "Net",
        &[
            "This track",
            "This via",
            "Current",
            "Class and colour",
            "Net rules",
            "Length and vias",
            "Copper areas",
            "Routing options",
            "Signal",
            "Whole net",
            "Pair",
            "Through series parts",
            "Protection",
            "Back drilling",
            "Sheets",
            "Connects",
            "Carries",
            "Rest of the board",
        ],
    ),
    (
        "Part",
        &[
            "Part",
            "Datasheet",
            "Variant",
            "Include in",
            "Position",
            "Heat",
            "Layout needs",
            "Pins",
            "Fabrication",
            "3D model",
            "Library",
        ],
    ),
    (
        "Multiple selection",
        &[
            "Arrange",
            "Layout needs",
            "Class and colour",
            "Net rules",
            "Length and vias",
            "Copper areas",
            "Routing options",
            "On nets",
            "Matching parts",
            "Vias",
            "Protection",
            "Back drilling",
        ],
    ),
    (
        "Heat",
        &[
            "Measured",
            "Chips",
            "Heatsinks",
            "Cables",
            "Surroundings",
            "Outer copper",
            "Method",
        ],
    ),
];

/// Whether a section can be hidden. One that asks for something or that all else hangs on stays.
pub(crate) fn can_be_hidden(section: &str) -> bool {
    SECTIONS.iter().any(|(_, all)| all.contains(&section))
}

/// The items at the foot of the window.
pub(crate) const FOOT: [(&str, &str); 7] = [
    ("checks", "Errors and warnings"),
    ("toroute", "Left to route"),
    ("variant", "Variant"),
    ("pointer", "Pointer position"),
    ("grid", "Grid"),
    ("units", "Units"),
    ("zoom", "Zoom"),
];

/// A right click there opens the page about it.
pub(crate) fn customises(
    page: Page,
    cx: &Context<Workspace>,
) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + use<> {
    let window_of = cx.weak_entity();
    move |e, window, cx| {
        let at = Rect::new(e.position.x.into(), e.position.y.into(), 0., 0.);
        // Fails only once the window has gone.
        let _ = window_of.update(cx, |this, cx| {
            this.open_popover(Popover::Customise(page), Some(at), window, cx);
        });
    }
}

impl Workspace {
    pub(super) fn customise_popover(
        &mut self,
        page: Page,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = self.theme.clone();
        let on = PAGES.iter().position(|p| p.0 == page);
        let head = tabs(
            "pages",
            "Customise",
            PAGES.map(|p| p.1),
            on,
            &theme,
            cx,
            |this, i, _, cx| {
                this.scroll("pop").set_offset(gpui::Point::default());
                if let Some(overlay) = &mut this.overlay {
                    overlay.what = OverlayContent::Popover(Popover::Customise(PAGES[i].0));
                }
                cx.notify();
            },
        );
        let mut out = vec![div().h(px(36.)).mx(px(-10.)).mb(px(8.)).child(head).into_any_element()];
        out.extend(match page {
            Page::Layout => self.layout_page(window, cx),
            Page::Toolbar => self.toolbar_page(cx),
            Page::Tables => {
                let tabs = TABS.map(|(_, name)| (name, name));
                self.part_ticks(Part::Tables, &tabs, cx)
            }
            Page::Properties => {
                let mut groups = SECTIONS;
                if self.view == View::Simulate {
                    // What is in sight comes first.
                    groups.rotate_right(1);
                }
                let sections = groups.iter().flat_map(|(name, all)| {
                    let mut list = vec![heading(*name).into_any_element()];
                    let all: Vec<_> = all.iter().map(|name| (*name, *name)).collect();
                    list.extend(self.part_ticks(Part::Properties, &all, cx));
                    list
                });
                sections.collect()
            }
            Page::Foot => self.part_ticks(Part::Foot, &FOOT, cx),
        });
        if page != Page::Layout {
            out.push(self.stays_in_reach(page, cx));
        }
        out
    }

    /// A switch for each of these, by the name it is kept under and the one it is shown with.
    pub(crate) fn part_ticks(
        &self,
        part: Part,
        all: &[(&'static str, &'static str)],
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let tick = |&(id, name): &(&'static str, &'static str)| {
            let on = self.settings.layout.has(part, id);
            tick(id, name, on, &self.theme)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.settings.layout.leave_out(part, id, on);
                    this.save_settings_soon(cx);
                    cx.notify();
                }))
                .into_any_element()
        };
        all.iter().map(tick).collect()
    }

    /// The last line of a page: that nothing is lost, and a way back.
    fn stays_in_reach(&self, page: Page, cx: &mut Context<Self>) -> AnyElement {
        div()
            .mt(px(10.))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(10.))
            .text_color(self.theme.ink3)
            .child(match page {
                Page::Properties | Page::Foot => "Hidden until you switch it on.",
                _ => "Hidden tools are still in the menus and search.",
            })
            .child(
                quiet("all", "Show all", false, &self.theme).on_click(cx.listener(move |this, _, _, cx| {
                    let layout = &mut this.settings.layout;
                    match page {
                        Page::Layout => {}
                        Page::Toolbar => layout.hidden_tools.clear(),
                        Page::Tables => layout.show_all(Part::Tables),
                        Page::Properties => layout.show_all(Part::Properties),
                        Page::Foot => layout.show_all(Part::Foot),
                    }
                    this.save_settings_soon(cx);
                    cx.notify();
                })),
            )
            .into_any_element()
    }
}
