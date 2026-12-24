//! The browser: lists of nets, parts and sheets to choose from.

use gpui::{
    AnyElement, Context, Div, FocusHandle, FontWeight, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    ParentElement, Role, ScrollStrategy, Stateful, Styled, UniformListScrollHandle, Window, div, prelude::*, px,
    uniform_list,
};
use gpui_base::Scrollbar;

use crate::{
    design::facts::SheetLine,
    panels::{
        section::{list_line, scroller},
        tables::view::step,
    },
    widgets::{field, glide, glide_row, plate, press, ring, underline},
    workspace::{Selection, View, Workspace},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrowseList {
    Nets,
    Parts,
    Sheets,
}

/// The state of the browser.
pub struct Browser {
    pub list: BrowseList,
    /// The nets or parts that match what was typed, by number.
    pub rows: Vec<u32>,
    pub scroll: UniformListScrollHandle,
    pub focus: FocusHandle,
}

impl Browser {
    pub fn new(cx: &mut Context<Workspace>) -> Self {
        Self {
            list: BrowseList::Nets,
            rows: vec![],
            scroll: UniformListScrollHandle::new(),
            focus: cx.focus_handle(),
        }
    }
}

impl Workspace {
    pub(super) fn browse_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme.clone();
        if self.browser.list == BrowseList::Sheets {
            let rows = self.sheet_rows(cx);
            let scroll = self.scroll("browse");
            return scroller("sheets", &scroll, div().px(px(6.)).pb(px(6.)).children(rows)).into_any_element();
        }
        let n = self.browser.rows.len();
        let (scroll, high, focus) = (self.browser.scroll.clone(), self.row_height(), ring(&t));
        let list = uniform_list(
            "list",
            n,
            cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                range.filter_map(|i| this.browse_row(i, cx)).collect()
            }),
        )
        .track_scroll(&scroll)
        .size_full()
        .pb(px(6.));
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(
                field(&self.inputs.browse, &t, window, cx)
                    .flex_none()
                    .mx(px(8.))
                    .mb(px(6.)),
            )
            .when(n == 0, |s| {
                s.child(div().px(px(14.)).py(px(10.)).text_color(t.ink2).child("No match."))
            })
            .child(
                div()
                    .id("browse")
                    .role(Role::ListBox)
                    .aria_label(if self.browser.list == BrowseList::Nets {
                        "Nets"
                    } else {
                        "Parts"
                    })
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .rounded(px(8.))
                    .track_focus(&self.browser.focus)
                    .tab_index(0)
                    .focus_visible(move |s| s.shadow(focus))
                    .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                        let Some(to) = step(this.selected_browse_row(), this.browser.rows.len(), e) else {
                            return;
                        };
                        cx.stop_propagation();
                        this.browser.scroll.scroll_to_item(to, ScrollStrategy::Nearest);
                        this.choose_browse_row(to, false, window, cx);
                    }))
                    .child(glide_row(
                        self.selected_browse_row(),
                        high,
                        6.,
                        scroll.clone(),
                        plate(&t, t.pick, 7., false),
                    ))
                    .child(list)
                    .child(div().absolute().inset_0().child(Scrollbar::vertical(&scroll))),
            )
            .into_any_element()
    }

    pub(super) fn browse_tabs(&mut self, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme.clone();
        let lists = [
            (BrowseList::Nets, "Nets"),
            (BrowseList::Parts, "Parts"),
            (BrowseList::Sheets, "Sheets"),
        ];
        let n = if self.view == View::Schematic { 2 } else { 3 };
        let on = lists.iter().position(|l| l.0 == self.browser.list);
        glide("lists", on, underline(&t))
            .role(Role::TabList)
            .aria_label("Lists")
            .flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .children(lists.into_iter().take(n).enumerate().map(|(i, (list, name))| {
                let over = t.ink;
                press(i, name, &t)
                    .role(Role::Tab)
                    .aria_selected(on == Some(i))
                    .h_full()
                    .px(px(10.))
                    .text_color(if on == Some(i) { t.ink } else { t.ink3 })
                    .when(on == Some(i), |s| s.font_weight(FontWeight::MEDIUM))
                    .hover(move |s| s.text_color(over))
                    .child(name)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.browser.list = list;
                        let ask = if list == BrowseList::Parts {
                            "Filter parts"
                        } else {
                            "Filter nets"
                        };
                        this.inputs
                            .browse
                            .clone()
                            .update(cx, |i, cx| i.set_placeholder(ask, window, cx));
                        this.fill_browser(cx);
                    }))
            }))
    }

    fn browse_row(&self, row: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let i = *self.browser.rows.get(row)? as usize;
        let d = &self.design;
        let (name, small, on, id) = match self.browser.list {
            BrowseList::Nets => {
                let n = *d.facts.net_list.get(i)?;
                let long = d.net(n).length;
                let small = if long > 0. {
                    self.unit().show(long, 1)
                } else {
                    String::new()
                };
                (d.net_name(n), small, self.selected_net() == Some(n), ("net", i))
            }
            _ => {
                let p = *d.facts.part_list.get(i)?;
                let f = &d.board.footprints[p];
                let on = self.selected_parts().contains(&p);
                (f.reference().to_owned(), f.value().to_owned(), on, ("part", i))
            }
        };
        // The sliding highlight marks the first of a selection; the rest mark themselves.
        let more = on && self.selected_browse_row() != Some(row);
        let t = &self.theme;
        Some(
            div()
                .px(px(6.))
                .child(
                    list_line(id, name, small, on, self.row_height(), t)
                        .role(Role::ListBoxOption)
                        .tab_stop(false)
                        .when(more, |s| s.bg(t.pick))
                        .on_click(cx.listener(move |this, e: &gpui::ClickEvent, window, cx| {
                            let m = e.modifiers();
                            this.choose_browse_row(row, m.shift || m.platform || m.control, window, cx);
                        }))
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                                this.choose_browse_row(row, false, window, cx);
                                let list = match (this.selected_net(), this.selected_parts().first().copied()) {
                                    (Some(n), _) => this.net_menu(n),
                                    (_, Some(p)) => this.part_menu(p),
                                    _ => return,
                                };
                                this.open_menu_at(list, e.position.x.into(), e.position.y.into(), window, cx);
                            }),
                        ),
                )
                .into_any_element(),
        )
    }

    pub(super) fn sheet_rows(&self, cx: &mut Context<Self>) -> Vec<Stateful<Div>> {
        let t = &self.theme;
        let d = &self.design;
        d.facts
            .sheet_list
            .iter()
            .map(|&SheetLine { at: i, deep, parts }| {
                let n = if parts > 0 { parts.to_string() } else { String::new() };
                let on = i == self.sheet;
                list_line(("sheet", i), d.sheet_name(i).to_owned(), n, on, self.row_height(), t)
                    .pl(px(12. + 12. * deep.min(8) as f32))
                    .when(on, |s| s.bg(t.pick))
                    .on_click(cx.listener(move |this, _, _, cx| this.show_sheet(i, cx)))
            })
            .collect()
    }

    /// Works out which nets or parts the browser lists.
    pub fn fill_browser(&mut self, cx: &mut Context<Self>) {
        let ask = self.inputs.browse.read(cx).value().trim().to_lowercase();
        let d = &self.design;
        let all = |n: usize, has: &dyn Fn(usize) -> bool| -> Vec<u32> {
            (0..n).filter(|i| ask.is_empty() || has(*i)).map(|i| i as u32).collect()
        };
        self.browser.rows = match self.browser.list {
            BrowseList::Nets => all(d.facts.net_list.len(), &|i| {
                d.net_name(d.facts.net_list[i]).to_lowercase().contains(&ask)
            }),
            BrowseList::Parts => all(d.facts.part_list.len(), &|i| {
                let f = &d.board.footprints[d.facts.part_list[i]];
                format!("{} {}", f.reference(), f.value()).to_lowercase().contains(&ask)
            }),
            BrowseList::Sheets => d.facts.sheet_list.iter().map(|l| l.at as u32).collect(),
        };
        cx.notify();
    }

    /// The row of the browser that holds the selection.
    pub fn selected_browse_row(&self) -> Option<usize> {
        let f = &self.design.facts;
        let at = |want: &dyn Fn(usize) -> bool| self.browser.rows.iter().position(|r| want(*r as usize));
        match self.browser.list {
            BrowseList::Nets => {
                let n = self.selected_net()?;
                at(&|i| f.net_list[i] == n)
            }
            BrowseList::Parts => {
                let p = self.selected_parts().first()?;
                at(&|i| f.part_list[i] == *p)
            }
            BrowseList::Sheets => at(&|i| i == self.sheet),
        }
    }

    pub fn choose_browse_row(&mut self, row: usize, add: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(&i) = self.browser.rows.get(row) else { return };
        self.browser.focus.focus(window, cx);
        let f = &self.design.facts;
        match self.browser.list {
            BrowseList::Nets => self.select(Selection::Net(f.net_list[i as usize]), true, cx),
            BrowseList::Parts => {
                let p = f.part_list[i as usize];
                if add {
                    self.toggle_part(p, cx);
                } else {
                    self.select(Selection::Parts(vec![p]), true, cx);
                }
            }
            BrowseList::Sheets => self.show_sheet(i as usize, cx),
        }
        cx.notify();
    }
}
