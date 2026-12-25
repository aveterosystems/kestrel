//! One row of the browser, which row holds the selection, and what choosing a row does.

use ecad_edit::Item;
use ecad_model::NetId;
use gpui::{
    AnyElement, ClickEvent, Context, MouseButton, MouseDownEvent, ParentElement, Role, Styled, Window, div, prelude::*,
    px,
};

use crate::{
    design::names::net_marked,
    panels::{browse::BrowseKind, section::list_line},
    workspace::{Selection, Workspace},
};

impl Workspace {
    /// The name of a row and what its second column says.
    pub(super) fn browse_row_text(&self, kind: BrowseKind, i: u32) -> Option<(String, String)> {
        let (design, i) = (&self.design, i as usize);
        let board = &design.board;
        Some(match kind {
            BrowseKind::Parts => {
                let f = &board.footprints[*design.facts.part_list.get(i)?];
                (f.reference().to_owned(), f.value().to_owned())
            }
            BrowseKind::Classes => {
                let nets = self.class_nets(i as u32).len();
                (board.classes.get(i)?.name.to_string(), nets.to_string())
            }
            BrowseKind::Pairs => {
                let (plus, minus) = self.pair_nets(i as u32)?;
                let apart = self
                    .net_length(plus)
                    .zip(self.net_length(minus))
                    .map(|(a, b)| (a - b).abs());
                let pair = self.browser.pairs.get(i)?.as_ref()?;
                let name = net_marked(pair.name.trim_end_matches(['_', '-']));
                (
                    name,
                    apart.map_or_else(String::new, |d| format!("Δ {}", self.unit().show(d, 2))),
                )
            }
            BrowseKind::Signals => {
                let signal = self.browser.signals.get(i)?;
                let long = self.signal_length(signal);
                (
                    self.plainest_net(signal),
                    long.map_or_else(String::new, |l| self.unit().show(l, 1)),
                )
            }
            BrowseKind::Rules => {
                let name = self.browser.rules.get(i)?.clone();
                let broken = self.broken_by(&name).map_or(0, |found| found.len());
                (name, if broken > 0 { broken.to_string() } else { String::new() })
            }
            BrowseKind::Areas => {
                let zone = board.zones.get(i)?;
                let name = zone
                    .name
                    .as_deref()
                    .map_or_else(|| design.net_marked(zone.net), str::to_owned);
                let layers: Vec<_> = zone.layers.iter().collect();
                let small = match layers[..] {
                    [one] => design.layer_name(one).to_owned(),
                    _ => format!("{} layers", layers.len()),
                };
                (name, small)
            }
            BrowseKind::Holes => {
                let hole = self.browser.holes.get(i)?;
                let (w, h) = hole.size;
                let unit = self.unit();
                let size = if w == h {
                    unit.full(w as f64, 2)
                } else {
                    format!("{} × {}", unit.show(w as f64, 2), unit.full(h as f64, 2))
                };
                (size, hole.count.to_string())
            }
            BrowseKind::Footprint => return self.footprint_row_text(*self.footprint_rows().get(i)?),
        })
    }

    /// The row at `row` of the list.
    pub(super) fn browse_row(&self, row: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let i = *self.browser.rows.get(row)?;
        let kind = self.browser.kind;
        let (name, small) = self.browse_row_text(kind, i)?;
        let on = self.browse_row_on(kind, i);
        // The sliding highlight marks the first of a selection; the rest mark themselves.
        let more = on && self.selected_browse_row() != Some(row);
        let theme = &self.theme;
        let line = list_line(("browse", row), name, small, on, self.row_height(), theme)
            .role(Role::ListBoxOption)
            .tab_stop(false)
            .when(more, |s| s.bg(theme.pick))
            .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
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
            );
        Some(div().px(px(6.)).child(line).into_any_element())
    }

    /// The row of the browser that holds the selection, or the class or pair chosen.
    pub(crate) fn selected_browse_row(&self) -> Option<usize> {
        let kind = self.browser.kind;
        self.browser
            .rows
            .iter()
            .position(|&i| self.browse_row_on(kind, i) && self.is_first_on(kind, i))
    }

    pub(super) fn choose_browse_row(&mut self, row: usize, add: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(&i) = self.browser.rows.get(row) else { return };
        self.browser.focus.focus(window, cx);
        let facts = &self.design.facts;
        match self.browser.kind {
            BrowseKind::Parts => {
                let p = facts.part_list[i as usize];
                if add {
                    self.toggle_part(p, cx);
                } else {
                    self.select(Selection::Parts(vec![p]), true, cx);
                }
            }
            BrowseKind::Classes | BrowseKind::Pairs | BrowseKind::Signals | BrowseKind::Rules => {
                self.browser.chosen = Some(i)
            }
            BrowseKind::Areas => self.select(Selection::Things(vec![Item::Zone(i)]), true, cx),
            BrowseKind::Holes => {
                let items = self.browser.holes[i as usize].items.clone();
                self.select(Selection::Things(items), true, cx);
            }
            BrowseKind::Footprint => {
                if let Some(&item) = self.footprint_rows().get(i as usize) {
                    self.choose_footprint_row(item, add, cx);
                }
            }
        }
        cx.notify();
    }

    /// Whether row `i` is lit: it is selected, or it is the class or pair chosen.
    fn browse_row_on(&self, kind: BrowseKind, i: u32) -> bool {
        let facts = &self.design.facts;
        match kind {
            BrowseKind::Parts => facts
                .part_list
                .get(i as usize)
                .is_some_and(|p| self.selected_parts().contains(p)),
            BrowseKind::Classes | BrowseKind::Pairs | BrowseKind::Signals | BrowseKind::Rules => {
                self.browser.chosen == Some(i)
            }
            BrowseKind::Areas => self.selection == Selection::Things(vec![Item::Zone(i)]),
            BrowseKind::Holes => self
                .browser
                .holes
                .get(i as usize)
                .is_some_and(|h| self.selection == Selection::Things(h.items.clone())),
            BrowseKind::Footprint => self
                .footprint_rows()
                .get(i as usize)
                .is_some_and(|&t| self.footprint_row_on(t).0),
        }
    }

    /// Of several parts lit, only the first selected carries the sliding highlight.
    fn is_first_on(&self, kind: BrowseKind, i: u32) -> bool {
        match kind {
            BrowseKind::Parts => self.selected_parts().first() == self.design.facts.part_list.get(i as usize),
            BrowseKind::Footprint => self
                .footprint_rows()
                .get(i as usize)
                .is_some_and(|&t| self.footprint_row_on(t).1),
            _ => true,
        }
    }

    pub(super) fn net_length(&self, n: NetId) -> Option<f64> {
        let long = self.connections.as_ref()?.length_of(n).total();
        (long > 0).then_some(long as f64)
    }
}
