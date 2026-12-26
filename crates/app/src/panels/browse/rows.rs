//! One row of the panel: a heading with its count, or a part or net with what it is.

use ecad_model::NetId;
use gpui::{
    AnyElement, ClickEvent, Context, Div, FontWeight, IntoElement, MouseButton, MouseDownEvent, ParentElement, Role,
    Stateful, Styled, Window, div, prelude::*, px, relative,
};

use crate::{
    panels::{
        browse::{
            BrowseTab,
            groups::{Entry, Of, Row},
        },
        section::{list_line, list_row},
    },
    theme::hex,
    widgets::{icon, icons, marked, press, tip},
    workspace::{View, Workspace},
};

/// How far the names in a group stand from its edge. The caret of a heading is before it, and so is the place for the
/// colour of a net.
const STEP: f32 = 16.;

impl Workspace {
    /// The row at `row`. `lit` are the parts or nets that are selected, and `current` is the row with the highlight.
    pub(super) fn browse_row(
        &self,
        row: usize,
        lit: &[u32],
        current: Option<usize>,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (line, on) = match self.browser.rows.get(row) {
            None => self.thing_line(row, current)?,
            Some(&entry @ Row::Entry { line, .. }) => {
                let deep = 1 + usize::from(line.is_some());
                let entry = self.browse_entry(entry)?;
                let on = lit.contains(&entry.id);
                (self.entry_line(row, entry, deep, on), on)
            }
            Some(&heading) => (self.heading_line(row, heading, current == Some(row), cx)?, false),
        };
        let is_heading = !matches!(self.browser.rows.get(row), None | Some(Row::Entry { .. }));
        let line = line
            .role(Role::ListBoxOption)
            .tab_stop(false)
            // The highlight marks the first of a selection; the rest mark themselves.
            .when(on && current != Some(row), |s| s.bg(self.theme.pick))
            .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                let m = e.modifiers();
                this.choose_browse_row(row, m.shift || m.platform || m.control, window, cx);
                if is_heading {
                    this.fold_heading(row, None, cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, window, cx| this.browse_menu(row, e.position, window, cx)),
            );
        Some(div().px(px(2.)).child(line).into_any_element())
    }

    /// A row of what the part in a library editor holds.
    fn thing_line(&self, row: usize, _: Option<usize>) -> Option<(Stateful<Div>, bool)> {
        let thing = *self.browser.things.get(row)? as usize;
        let (name, what) = self.library_row_text(thing)?;
        let on = self.library_row_on(thing).0;
        let line = list_line(("browse", row), name, what, on, self.row_height(), &self.theme);
        Some((line, on))
    }

    fn entry_line(&self, row: usize, entry: &Entry, deep: usize, on: bool) -> Stateful<Div> {
        let theme = &self.theme;
        let faint = if on { theme.ink2 } else { theme.ink3 };
        let about = div().relative().truncate();
        let about = match entry.value.is_empty() {
            true => about.min_w_0(),
            false => about.flex_none().max_w(relative(0.6)),
        };
        let value = div().relative().flex_1().min_w_0().truncate().text_right();
        let is_net = self.browser.tab == BrowseTab::Nets;
        let colour = is_net.then(|| self.colour_of_net(NetId(entry.id))).flatten();
        list_row(("browse", row), &entry.name, on, self.row_height(), theme)
            .pl(px(8. + STEP * deep as f32))
            .pr(px(8.))
            .children(colour.map(|colour| {
                let dot = div().absolute().left(px(STEP * deep as f32 - 7.)).size(px(8.));
                dot.rounded_full().bg(hex(colour))
            }))
            .child(
                div()
                    .relative()
                    // What it is gives way to the name.
                    .flex_none()
                    .max_w(relative(0.8))
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(marked(entry.name.clone())),
            )
            .when(!entry.about.is_empty(), |s| {
                s.child(about.text_color(faint).child(marked(entry.about.clone())))
            })
            .when(!entry.value.is_empty(), |s| {
                s.child(value.text_color(faint).child(marked(entry.value.clone())))
            })
    }

    /// The colour of a net on the board: its own, or else that of its class.
    pub(crate) fn colour_of_net(&self, net: NetId) -> Option<u32> {
        let board = &self.design.board;
        let net = board.nets.get(net.0 as usize)?;
        let class = board.classes.get(net.class as usize).map_or("", |class| &*class.name);
        board.net_settings.board_colour(&net.name, class)
    }

    fn heading_line(&self, row: usize, heading: Row, on: bool, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let theme = &self.theme;
        let groups = &self.browser.groups[self.browser.tab as usize];
        let (name, about, of, count, deep) = match heading {
            Row::Group { at, count } => {
                let group = groups.get(at)?;
                (&*group.name, group.about.clone(), group.of, count, 1)
            }
            Row::Line { at, line, count } => (
                groups.get(at)?.lines.get(line)?.name,
                String::new(),
                Of::Parts,
                count,
                2,
            ),
            Row::Entry { .. } => return None,
        };
        let key = self.heading_key(heading)?;
        let is_open = !self.inputs.browse.read(cx).value().trim().is_empty() || self.is_group_open(key);
        let caret = if is_open { icons::CARET } else { icons::CARET_SHUT };
        let place = div().absolute().left(px(STEP * deep as f32 - 11.));
        let caret = place.child(icon(caret).size(px(14.)));
        let weight = if deep == 1 {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        };
        let is_filter = self.tables.only.as_ref().is_some_and(|only| only.key == key);
        let is_shown = self.shows_schematic() && of == Of::Sheet(self.sheet);
        let line = list_row(("browse", row), name, on, self.row_height(), theme)
            .group("heading")
            .pl(px(8. + STEP * deep as f32))
            .pr(px(8.))
            .aria_expanded(is_open)
            // The sheet on show has a bar at its edge, as what is selected may be on another.
            .when(is_shown, |s| {
                let bar = div().absolute().left(px(1.)).w(px(3.)).h(px(13.)).rounded(px(2.));
                s.child(bar.bg(theme.act))
            })
            .when(count > 0, |s| s.child(caret.text_color(theme.ink3)))
            .child(self.heading_name(row, name, of, cx).font_weight(weight))
            .when(!about.is_empty(), |s| {
                let about = div().child(marked(about));
                s.child(about.relative().min_w_0().truncate().text_color(theme.ink3))
            })
            .child(div().flex_1())
            .when(of == Of::Nets, |s| {
                let mark = div().relative().flex_none().text_color(theme.ink3);
                s.child(
                    mark.when(!is_filter, |s| s.opacity(0.).group_hover("heading", |s| s.opacity(1.)))
                        .child(icon(icons::TABLE).size(px(15.))),
                )
            })
            .when(count > 0, |s| {
                s.child(
                    div()
                        .relative()
                        .flex_none()
                        .text_color(if on { theme.pick_ink } else { theme.ink3 })
                        .child(count.to_string()),
                )
            });
        Some(line)
    }

    /// The name of a heading, which leads to its sheet or to the table. The rest of the row folds it.
    fn heading_name(&self, row: usize, name: &str, of: Of, cx: &mut Context<Self>) -> Stateful<Div> {
        let label = name.to_owned();
        let words = div().min_w_0().truncate().child(marked(label.clone()));
        let leads = match of {
            Of::Sheet(_) => "Open sheet",
            Of::Nets => "Show in the table",
            Of::Parts => return div().id("name").relative().min_w_0().child(words),
        };
        press("name", label, &self.theme)
            .debug_selector(|| format!("heading {name}"))
            .tab_stop(false)
            .flex_shrink_1()
            .min_w_0()
            .hover(|s| s.underline())
            .tooltip(tip(&self.theme, leads, String::new()))
            .child(words)
            .on_click(cx.listener(move |this, _, window: &mut Window, cx| {
                cx.stop_propagation();
                this.browser.focus.focus(window, cx);
                this.open_heading(row, window, cx);
            }))
    }

    /// Whether a sheet is on show.
    fn shows_schematic(&self) -> bool {
        match self.view {
            View::Schematic => true,
            View::Split => !self.settings.layout.twin,
            _ => false,
        }
    }
}
