//! The palette: searching everything, or only parts or nets, or choosing the net of a copper area.

use ecad_model::NetId;
use ecad_text::plain;
use gpui::{
    AnyElement, Context, Div, IntoElement, Role, ScrollStrategy, Styled, Window, div, prelude::*, px, uniform_list,
};
use gpui_base::{Scrollbar, input::Input};

use crate::{
    commands::{COMMANDS, Command, index},
    layout::Rect,
    overlays::{Overlay, OverlayContent, fuzzy},
    widgets::{WINDOW, floating, marked},
    workspace::{Selection, View, Workspace},
};

/// What the palette can find.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FoundKind {
    Command,
    Part,
    Net,
    Sheet,
    /// A net for the copper area that is selected or about to be drawn.
    AreaNet,
    /// A net for stitching or shielding vias.
    ViaNet,
}

/// Where a line of the palette leads.
#[derive(Clone, Copy)]
enum Destination {
    Run(&'static str),
    Part(usize),
    Net(NetId),
    Sheet(usize),
    AreaNet(NetId),
    ViaNet(NetId),
}

/// One line of the palette.
#[derive(Clone)]
pub(super) struct Found {
    name: String,
    sub: String,
    keys: String,
    kind: FoundKind,
    go: Destination,
}

impl Workspace {
    pub(crate) fn open_palette(&mut self, kind: Option<FoundKind>, window: &mut Window, cx: &mut Context<Self>) {
        self.open_overlay(OverlayContent::Palette(kind), Rect::default(), window, cx);
        let ask = match kind {
            Some(FoundKind::Part) => "Jump to a part",
            Some(FoundKind::Net) => "Jump to a net",
            Some(FoundKind::AreaNet) => "Choose the net of the copper area",
            Some(FoundKind::ViaNet) => "Choose the net of the vias",
            _ => "Search or run a command",
        };
        self.inputs.palette.clone().update(cx, |i, cx| {
            i.set_value("", window, cx);
            i.set_placeholder(ask, window, cx);
            i.focus(window, cx);
        });
        self.search_palette(cx);
    }

    /// Fills the palette with what matches.
    pub(crate) fn search_palette(&mut self, cx: &mut Context<Self>) {
        let ask = self.inputs.palette.read(cx).value().trim().to_lowercase();
        let Some(Overlay {
            what: OverlayContent::Palette(only),
            ..
        }) = &self.overlay
        else {
            return;
        };
        let mut all = self.findable(*only);
        if !ask.is_empty() {
            all = best_matches(all, &ask);
        }
        all.truncate(40);
        if let Some(over) = &mut self.overlay {
            over.at_row = (!all.is_empty()).then_some(0);
            over.found = all;
            over.scroll.scroll_to_item(0, ScrollStrategy::Top);
        }
        cx.notify();
    }

    /// Everything that can be found, of one kind or of all.
    fn findable(&self, only: Option<FoundKind>) -> Vec<Found> {
        let want = |k: FoundKind| only.is_none_or(|o| o == k);
        let design = &self.design;
        let mut all: Vec<Found> = vec![];
        if want(FoundKind::Command) {
            let is_listed = |c: &&Command| c.ready && !c.hide && self.can_be_reached(c);
            let mut listed: Vec<&Command> = COMMANDS.iter().filter(is_listed).collect();
            // Those of the drawing on show come before those that go over to another.
            listed.sort_by_key(|c| !self.applies_here(c));
            all.extend(listed.into_iter().map(|c| Found {
                name: self.command_title(c.id).to_string(),
                sub: String::new(),
                keys: self.keys.text(c.id),
                kind: FoundKind::Command,
                go: Destination::Run(c.id),
            }));
        }
        if want(FoundKind::Part) {
            all.extend(design.facts.part_list.iter().map(|&i| Found {
                name: design.board.footprints[i].reference().into(),
                sub: design.board.footprints[i].value().into(),
                keys: String::new(),
                kind: FoundKind::Part,
                go: Destination::Part(i),
            }));
        }
        if want(FoundKind::Net) {
            all.extend(design.facts.net_list.iter().map(|&n| {
                let pins = design.net(n).pins.len();
                Found {
                    name: design.net_marked(n),
                    sub: format!("{pins} {}", if pins == 1 { "pin" } else { "pins" }),
                    keys: String::new(),
                    kind: FoundKind::Net,
                    go: Destination::Net(n),
                }
            }));
        }
        if let Some(kind @ (FoundKind::AreaNet | FoundKind::ViaNet)) = only {
            let found = |name: String, net: NetId| Found {
                name,
                sub: String::new(),
                keys: String::new(),
                kind,
                go: if kind == FoundKind::AreaNet {
                    Destination::AreaNet(net)
                } else {
                    Destination::ViaNet(net)
                },
            };
            if kind == FoundKind::AreaNet {
                all.push(found("No net".into(), NetId::NONE));
            }
            all.extend(design.facts.net_list.iter().map(|&n| found(design.net_marked(n), n)));
        }
        if want(FoundKind::Sheet) {
            all.extend(design.facts.sheet_list.iter().map(|l| l.at).map(|i| Found {
                name: design.sheet_name(i).into(),
                sub: String::new(),
                keys: String::new(),
                kind: FoundKind::Sheet,
                go: Destination::Sheet(i),
            }));
        }
        all
    }

    pub(crate) fn run_palette_row(&mut self, row: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(over) = &self.overlay else { return };
        let Some(go) = row.or(over.at_row).and_then(|r| over.found.get(r)).map(|f| f.go) else {
            return;
        };
        self.close_overlay(window, cx);
        match go {
            Destination::Run(id) => self.run(id, window, cx),
            Destination::Part(i) => {
                if self.view == View::Simulate {
                    self.set_view(View::Board, cx);
                }
                self.select(Selection::Parts(vec![i]), false, cx);
            }
            Destination::Net(n) => {
                if self.view == View::Simulate {
                    self.set_view(View::Board, cx);
                }
                self.select(Selection::Net(n), false, cx);
            }
            Destination::Sheet(i) => {
                self.show_sheet(i, cx);
            }
            Destination::AreaNet(n) => self.give_area_net(n, cx),
            Destination::ViaNet(n) => self.give_via_net(n, window, cx),
        }
        cx.notify();
    }

    pub(super) fn palette_view(&mut self, cx: &mut Context<Self>) -> Div {
        let theme = self.theme.clone();
        let Some(over) = &self.overlay else { return div() };
        let (count, scroll) = (over.found.len(), over.scroll.clone());
        let high = (count.max(1) as f32 * 32. + 14.).min(416.);
        let input = Input::new(&self.inputs.palette);
        floating(&theme, WINDOW)
            .w(px(580.))
            .max_w_full()
            .overflow_hidden()
            .child(
                div()
                    .h(px(50.))
                    .px(px(20.))
                    .flex()
                    .items_center()
                    .text_size(px(15.))
                    .line_height(px(21.))
                    .border_b_1()
                    .border_color(theme.line)
                    .child(input),
            )
            .child(
                div()
                    .relative()
                    .h(px(high))
                    .px(px(7.))
                    .id("results")
                    .role(Role::ListBox)
                    .aria_label("Results")
                    .when(count == 0, |s| {
                        s.child(
                            div()
                                .h(px(32.))
                                .mt(px(7.))
                                .px(px(13.))
                                .flex()
                                .items_center()
                                .child("No match"),
                        )
                    })
                    .when(count > 0, |s| {
                        s.child(
                            uniform_list(
                                "found",
                                count,
                                cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                                    range.filter_map(|i| this.palette_row(i, cx)).collect()
                                }),
                            )
                            .track_scroll(&scroll)
                            .py(px(7.))
                            .size_full(),
                        )
                        .child(div().absolute().inset_0().child(Scrollbar::vertical(&scroll)))
                    }),
            )
    }

    fn palette_row(&self, i: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = &self.theme;
        let over = self.overlay.as_ref()?;
        let found = over.found.get(i)?;
        let on = over.at_row == Some(i);
        let small = |s: String| div().flex_none().text_size(px(12.)).text_color(theme.ink3).child(s);
        let kind = match found.kind {
            FoundKind::Command => "Command",
            FoundKind::Part => "Part",
            FoundKind::Sheet => "Sheet",
            FoundKind::Net | FoundKind::AreaNet | FoundKind::ViaNet => "Net",
        };
        Some(
            div()
                .id(i)
                .role(Role::ListBoxOption)
                .aria_label(plain(&found.name))
                .aria_selected(on)
                .flex()
                .items_center()
                .gap(px(12.))
                .w_full()
                .h(px(32.))
                .px(px(13.))
                .rounded(px(8.))
                .cursor_pointer()
                .when(on, |s| s.bg(theme.pick).text_color(theme.pick_ink))
                .on_mouse_move(cx.listener(move |this, _, _, cx| {
                    if let Some(o) = &mut this.overlay
                        && o.at_row != Some(i)
                    {
                        o.at_row = Some(i);
                        cx.notify();
                    }
                }))
                .on_click(cx.listener(move |this, _, window, cx| this.run_palette_row(Some(i), window, cx)))
                .child(div().flex_1().min_w_0().truncate().child(marked(found.name.clone())))
                .when(!found.sub.is_empty(), |s| s.child(small(found.sub.clone())))
                .when(!found.keys.is_empty(), |s| {
                    s.child(div().flex_none().text_color(theme.ink3).child(found.keys.clone()))
                })
                .child(small(kind.into()))
                .into_any_element(),
        )
    }
}

/// What matches, with the best first.
fn best_matches(all: Vec<Found>, ask: &str) -> Vec<Found> {
    let mut scored: Vec<(i32, Found)> = all
        .into_iter()
        .filter_map(|f| {
            let lower = f.name.to_lowercase();
            let name = fuzzy::score(&plain(&lower), ask).max(fuzzy::score(&lower, ask));
            // A part found by its value, or a command by other words, counts for less than one found by name.
            let other = match f.go {
                _ if f.kind == FoundKind::Part => f.sub.to_lowercase(),
                Destination::Run(id) => index(id).map_or("", |i| COMMANDS[i].also).to_owned(),
                _ => String::new(),
            };
            let sub = (!other.is_empty()).then(|| fuzzy::score(&other, ask));
            Some((name.max(sub.flatten().map(|s| s - 5))?, f))
        })
        .collect();
    scored.sort_by(|(a, x), (b, y)| b.cmp(a).then(x.name.len().cmp(&y.name.len())));
    scored.into_iter().map(|(_, f)| f).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn the_steps_of_a_job_are_listed_only_during_the_job(cx: &mut gpui::TestAppContext) {
        let (view, cx) = crate::workspace::tests::open(crate::example::design(), cx);
        view.update_in(cx, |this, window, cx| {
            this.run("vboard", window, cx);
            let all = this.findable(Some(FoundKind::Command));
            let lists = |id: &str| all.iter().any(|f| matches!(f.go, Destination::Run(run) if run == id));
            assert!(
                !["turn", "spacingless", "fp-pad", "sym-pin", "tickline"]
                    .into_iter()
                    .any(lists)
            );
            assert!(["route", "wire", "fit"].into_iter().all(lists));
            // The board is on show, so its commands come first.
            let place = |id: &str| {
                all.iter()
                    .position(|f| matches!(f.go, Destination::Run(run) if run == id))
            };
            assert!(place("route") < place("wire"));
        });
    }
}
