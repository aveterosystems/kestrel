//! The panel itself: the tabs and the search in its header, the search field, and the list.

use gpui::{
    AnyElement, Context, Div, IntoElement, KeyDownEvent, ParentElement, Role, Stateful, Styled, Window, div,
    prelude::*, px, uniform_list,
};
use gpui_base::Scrollbar;

use crate::{
    panels::browse::{BrowseKind, BrowseTab},
    widgets::{field, glide_row, icon_button, icons, link, plate, ring, tabs, tip},
    workspace::Workspace,
};

impl BrowseTab {
    /// Where else to look for what was typed.
    pub(super) fn other(self) -> Self {
        match self {
            Self::Parts => Self::Nets,
            Self::Nets | Self::Rules => Self::Parts,
        }
    }
}

impl BrowseKind {
    fn name(self) -> &'static str {
        match self {
            Self::Parts => "Parts",
            Self::Nets => "Nets",
            Self::Rules => "Rules",
            Self::Footprint => "Footprint",
            Self::Symbol => "Symbol",
        }
    }

    /// What the search field asks for.
    fn ask(self) -> &'static str {
        match self {
            Self::Parts => "Find a part",
            Self::Nets => "Find a net",
            Self::Rules => "",
            Self::Footprint => "Find in the footprint",
            Self::Symbol => "Find in the symbol",
        }
    }

    /// What is said of a design without any.
    fn none(self) -> &'static str {
        match self {
            Self::Parts => "No parts.",
            Self::Nets => "No nets.",
            Self::Rules => "",
            Self::Footprint | Self::Symbol => "Nothing drawn yet.",
        }
    }
}

impl Workspace {
    pub(in crate::panels) fn browse_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.browse_kind() == BrowseKind::Rules {
            return self.design_rules_body(window, cx);
        }
        let search = self.browser.searching.then(|| self.search_line(window, cx));
        let is_empty = self.browse_len() == 0;
        let empty = is_empty.then(|| {
            let is_filtered = !self.browse_ask(cx).is_empty();
            let note = if is_filtered {
                "No match."
            } else {
                self.browse_kind().none()
            };
            div().px(px(14.)).py(px(4.)).text_color(self.theme.ink2).child(note)
        });
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .children(search)
            .children(empty)
            .child(self.browse_list(cx))
            .into_any_element()
    }

    /// The search field, and how many the other tab has of what is typed.
    fn search_line(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let kind = self.browse_kind();
        if self.browser.asked != Some(kind) {
            self.browser.asked = Some(kind);
            let input = self.inputs.browse.clone();
            input.update(cx, |i, cx| i.set_placeholder(kind.ask(), window, cx));
        }
        let other = self.browser.tab.other();
        let name = if other == BrowseTab::Nets { "Nets" } else { "Parts" };
        let elsewhere = (self.browser.elsewhere > 0).then(|| {
            link(
                "elsewhere",
                format!("{} in {name}", self.browser.elsewhere),
                &self.theme,
            )
            .debug_selector(|| "elsewhere".into())
            .on_click(cx.listener(move |this, _, window, cx| {
                this.show_browse_tab(other, cx);
                // So that Enter chooses the first, and typing goes on.
                this.inputs.browse.update(cx, |input, cx| input.focus(window, cx));
            }))
        });
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .mx(px(8.))
            .mb(px(6.))
            .child(field(&self.inputs.browse, &self.theme, window, cx).flex_1().min_w_0())
            .children(elsewhere)
    }

    /// The rows, which keys step through as well as the pointer.
    fn browse_list(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = &self.theme;
        let (scroll, high, focus) = (self.browser.scroll.clone(), self.row_height(), ring(theme));
        let current = self.selected_browse_row();
        let list = uniform_list(
            "list",
            self.browse_len(),
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                let lit = this.browse_lit();
                range.filter_map(|i| this.browse_row(i, &lit, current, cx)).collect()
            }),
        )
        .track_scroll(&scroll)
        .size_full();
        div()
            .id("browse")
            .role(Role::ListBox)
            .aria_label(self.browse_kind().name())
            .relative()
            .flex_1()
            .min_h_0()
            // Room for the ring round it while it has the keyboard.
            .mx(px(4.))
            .mb(px(4.))
            .rounded(px(8.))
            .track_focus(&self.browser.focus)
            .tab_index(0)
            .focus_visible(move |s| s.shadow(focus))
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| this.browse_key(e, window, cx)))
            .child(glide_row(
                current,
                high,
                2.,
                scroll.clone(),
                plate(theme, theme.pick, 7., false),
            ))
            .child(list)
            .child(div().absolute().inset_0().child(Scrollbar::vertical(&scroll)))
    }

    /// The tabs in the header, and the button that opens the search field.
    pub(in crate::panels) fn browse_tabs(&mut self, cx: &mut Context<Self>) -> Div {
        let kind = self.browse_kind();
        let (names, on) = match kind {
            BrowseKind::Parts | BrowseKind::Nets | BrowseKind::Rules => {
                (vec!["Parts", "Nets", "Rules"], self.browser.tab as usize)
            }
            // What a library editor holds has one list.
            BrowseKind::Footprint | BrowseKind::Symbol => (vec![kind.name()], 0),
        };
        let pick = |this: &mut Self, i: usize, _: &mut Window, cx: &mut Context<Self>| {
            if !this.in_library_editor() {
                this.show_browse_tab([BrowseTab::Parts, BrowseTab::Nets, BrowseTab::Rules][i], cx);
            }
        };
        let tabs = tabs("lists", "Lists", names, Some(on), &self.theme, cx, pick);
        let search = icon_button("search", "Find", icons::SEARCH, true, &self.theme)
            .debug_selector(|| "browse search".into())
            .aria_expanded(self.browser.searching)
            .when(self.browser.searching, |s| s.bg(self.theme.raised))
            .tooltip(tip(&self.theme, "Find", String::new()))
            .on_click(cx.listener(|this, _, window, cx| match this.browser.searching {
                true => this.close_search(window, cx),
                false => this.open_search(window, cx),
            }));
        div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .child(tabs.flex_1().min_w_0())
            // The rules are few and stand in an order of their own.
            .children((kind != BrowseKind::Rules).then_some(search))
    }

    pub(crate) fn show_browse_tab(&mut self, tab: BrowseTab, cx: &mut Context<Self>) {
        self.browser.tab = tab;
        self.browser.cursor = None;
        self.keep_browse(cx);
        self.list_rows(cx);
        self.show_browse_row();
        self.rules_follow(cx);
    }

    fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.browser.searching = true;
        self.inputs.browse.update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    /// Shuts the search field, and lists everything again.
    pub(crate) fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.browser.searching = false;
        self.inputs
            .browse
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.list_rows(cx);
        self.show_browse_row();
        self.focus.focus(window, cx);
    }
}
