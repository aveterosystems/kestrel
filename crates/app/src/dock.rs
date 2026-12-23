//! The tables panel: long sortable lists, and the rules.

use std::{collections::BTreeMap, sync::Arc};

use gpui::{
    AnyElement, Context, Div, FontWeight, IntoElement, KeyDownEvent, ParentElement, Role, ScrollStrategy, Styled, Task,
    UniformListScrollHandle, Window, div, prelude::*, px, relative, uniform_list,
};
use gpui_base::Scrollbar;

use ecad_model::Nm;

use crate::{
    design::Design,
    layout::{Dock, Panel},
    panels::{list_line, scroller},
    settings::Unit,
    tables::{TABS, Table, Tone},
    widgets::{field, glide, icon_button, icons, plate, press, quiet, ring, swatch, tip, underline, wash},
    workspace::{Pick, Workspace},
};

/// Longer tables than this are put in order away from the interface.
const LONG: usize = 5000;

type Stamp = (Dock, bool, Option<(usize, bool)>, String, Unit, u32);

#[derive(Default)]
pub struct DockView {
    pub grouped: bool,
    /// The column each table is sorted by, and whether it runs downwards.
    sort: BTreeMap<Dock, (usize, bool)>,
    asks: BTreeMap<Dock, String>,
    pub rows: Arc<Vec<u32>>,
    stamp: Option<Stamp>,
    task: Option<Task<()>>,
    scroll: UniformListScrollHandle,
}

impl DockView {
    pub fn ask(&self, dock: Dock) -> String {
        self.asks.get(&dock).cloned().unwrap_or_default()
    }

    pub fn scroll_to(&self, at: gpui::Point<gpui::Pixels>) {
        self.scroll.0.borrow().base_handle.set_offset(at);
    }

    fn sorted(&self, dock: Dock) -> Option<(usize, bool)> {
        let first = matches!(dock, Dock::Nets) || (dock == Dock::Parts && !self.grouped);
        self.sort.get(&dock).copied().or(first.then_some((0, false)))
    }
}

const RULES: [&str; 5] = [
    "Net classes",
    "Between classes",
    "Rule areas",
    "Length and pairs",
    "Board limits",
];

impl Workspace {
    fn table<'a>(&self, design: &'a Design, dock: Dock) -> Table<'a> {
        Table {
            design,
            dock,
            grouped: self.dock.grouped,
            unit: self.unit(),
        }
    }

    pub fn dock_ask(&mut self, ask: String) {
        if let Some(d) = self.set.layout.dock {
            self.dock.asks.insert(d, ask);
        }
    }

    pub fn dock_csv(&self) -> Option<String> {
        let table = self.table(&self.design, self.set.layout.dock?);
        (!table.columns().is_empty()).then(|| table.csv(&self.dock.rows))
    }

    pub fn dock_name(&self) -> &'static str {
        match self.set.layout.dock {
            Some(Dock::Nets) => "nets",
            Some(Dock::Tracks) => "tracks",
            Some(Dock::Stack) => "layer-stack",
            Some(Dock::Vias) => "vias",
            _ => "parts",
        }
    }

    /// Puts the rows in order again when anything they depend on has changed.
    fn order_rows(&mut self, dock: Dock, cx: &mut Context<Self>) {
        let (sort, ask) = (self.dock.sorted(dock), self.dock.ask(dock));
        let stamp = (dock, self.dock.grouped, sort, ask.clone(), self.unit(), self.edition);
        if self.dock.stamp.as_ref() == Some(&stamp) {
            return;
        }
        let same = self
            .dock
            .stamp
            .as_ref()
            .is_some_and(|s| (s.0, s.1, s.5) == (stamp.0, stamp.1, stamp.5));
        self.dock.stamp = Some(stamp);
        if !same {
            self.dock.rows = Arc::default();
            self.dock.scroll.scroll_to_item(0, ScrollStrategy::Top);
        }
        let (grouped, unit) = (self.dock.grouped, self.unit());
        if self.table(&self.design, dock).len() <= LONG {
            self.dock.task = None;
            self.dock.rows = Arc::new(self.table(&self.design, dock).order(sort, &ask));
            return;
        }
        let design = self.design.clone();
        let work = cx.background_spawn(async move {
            let table = Table {
                design: &design,
                dock,
                grouped,
                unit,
            };
            table.order(sort, &ask)
        });
        self.dock.task = Some(cx.spawn(async move |this, cx| {
            let rows = work.await;
            let _ = this.update(cx, |this, cx| {
                this.dock.rows = Arc::new(rows);
                cx.notify();
            });
        }));
    }

    fn row_on(&self, dock: Dock, row: usize) -> bool {
        let f = &self.design.facts;
        match (dock, &self.pick) {
            (Dock::Nets, _) => f.net_list.get(row).copied() == self.picked_net() && self.picked_net().is_some(),
            (Dock::Parts, Pick::Parts(p)) if self.dock.grouped => {
                f.bom.get(row).is_some_and(|g| g.parts.iter().all(|x| p.contains(x)))
            }
            (Dock::Parts, Pick::Parts(p)) => f.part_list.get(row).is_some_and(|x| p.contains(x)),
            (Dock::Tracks, Pick::Tracks(t)) => t.contains(&row),
            (Dock::Vias, Pick::Vias(v)) => v.contains(&row),
            (Dock::Stack, _) => {
                let at = self.design.board.stackup.get(row).map(|s| s.kind);
                let on = f
                    .copper
                    .get(self.shows.layer)
                    .copied()
                    .map(ecad_model::StackKind::Copper);
                at.is_some() && at == on
            }
            _ => false,
        }
    }

    fn pick_row(&mut self, dock: Dock, row: usize, add: bool, cx: &mut Context<Self>) {
        let d = self.design.clone();
        let f = &d.facts;
        match dock {
            Dock::Nets => {
                if let Some(&n) = f.net_list.get(row) {
                    self.select(Pick::Net(n), false, cx);
                }
            }
            Dock::Parts if self.dock.grouped => {
                if let Some(g) = f.bom.get(row) {
                    self.select(Pick::Parts(g.parts.clone()), false, cx);
                }
            }
            Dock::Parts => match f.part_list.get(row) {
                Some(&p) if add => self.toggle_part(p, cx),
                Some(&p) => self.select(Pick::Parts(vec![p]), false, cx),
                None => {}
            },
            Dock::Tracks => {
                if let Some(l) = d.board.tracks.get(row).and_then(|t| d.copper_at(t.layer)) {
                    self.set_layer(l, cx);
                }
                self.select(Pick::Tracks(vec![row]), false, cx);
            }
            Dock::Vias => self.select(Pick::Vias(vec![row]), false, cx),
            Dock::Stack => {
                let kind = d.board.stackup.get(row).map(|s| s.kind);
                if let Some(ecad_model::StackKind::Copper(l)) = kind
                    && let Some(i) = d.copper_at(l)
                {
                    self.set_layer(i, cx);
                }
            }
            Dock::Drc | Dock::Erc | Dock::Rules => {}
        }
    }

    pub fn tables_head(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t = self.t.clone();
        let dock = self.set.layout.dock;
        let on = TABS.iter().position(|x| Some(x.0) == dock);
        let tabs = glide("docktabs", on, underline(&t))
            .role(Role::TabList)
            .aria_label("Tables")
            .flex()
            .flex_none()
            .h_full()
            .children(TABS.iter().enumerate().map(|(i, (d, name))| {
                let (d, over) = (*d, t.ink);
                press(i, *name, &t)
                    .role(Role::Tab)
                    .aria_selected(on == Some(i))
                    .h_full()
                    .px(px(10.))
                    .text_color(if on == Some(i) { t.ink } else { t.ink3 })
                    .when(on == Some(i), |s| s.font_weight(FontWeight::MEDIUM))
                    .hover(move |s| s.text_color(over))
                    .child(*name)
                    .on_click(cx.listener(move |this, _, window, cx| this.show_dock(d, window, cx)))
            }));
        let scroll = self.scroll("docktabs");
        let mut out = vec![
            div()
                .id("tabscroll")
                .track_scroll(&scroll)
                .flex_1()
                .min_w_0()
                .h_full()
                .overflow_x_scroll()
                .child(tabs)
                .into_any_element(),
        ];
        let table = dock.is_some_and(|d| !self.table(&self.design, d).columns().is_empty());
        if table {
            out.push(
                field(&self.inputs.dock, &t, window, cx)
                    .w(px(120.))
                    .flex_none()
                    .into_any_element(),
            );
        }
        if dock == Some(Dock::Parts) {
            out.push(
                quiet("group", "Group", self.dock.grouped, &t)
                    .aria_toggled(if self.dock.grouped {
                        gpui::Toggled::True
                    } else {
                        gpui::Toggled::False
                    })
                    .tooltip(tip(&t, "One row for each value and footprint", String::new()))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.dock.grouped = !this.dock.grouped;
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
        out
    }

    pub fn tables_close(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        icon_button("closedock", "Close tables", icons::CLOSE, true, &self.t)
            .opacity(0.55)
            .group_hover("panel", |s| s.opacity(1.))
            .on_click(cx.listener(|this, _, _, cx| this.relay(cx, |l| l.show(Panel::Tables, false))))
    }

    pub fn tables_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let t = self.t.clone();
        let Some(dock) = self.set.layout.dock else {
            return div().into_any_element();
        };
        let empty = |text: &'static str| div().px(px(14.)).py(px(10.)).text_color(t.ink2).child(text);
        match dock {
            Dock::Rules => return self.rules_body(cx),
            Dock::Drc | Dock::Erc => {
                return empty("No checks have been run. The checker is not connected yet.").into_any_element();
            }
            _ => {}
        }
        self.order_rows(dock, cx);
        let table = self.table(&self.design, dock);
        let sort = self.dock.sorted(dock);
        let columns = table.columns();
        let n = self.dock.rows.len();
        let head = div()
            .id("columns")
            .flex()
            .flex_none()
            .h(px(28.))
            .role(Role::Row)
            .children(columns.iter().enumerate().map(|(i, c)| {
                let mine = sort.filter(|s| s.0 == i);
                let arrow = mine.map_or("", |s| if s.1 { " ↓" } else { " ↑" });
                let over = t.ink;
                share(c.width).child(
                    press(("column", i), format!("Sort by {}", c.title), &t)
                        .role(Role::ColumnHeader)
                        .w_full()
                        .h(px(28.))
                        .px(px(12.))
                        .when(c.right, |s| s.justify_end())
                        .rounded(px(6.))
                        .text_color(if mine.is_some() { t.ink } else { t.ink3 })
                        .hover(move |s| s.text_color(over))
                        .child(div().min_w_0().truncate().child(format!("{}{arrow}", c.title)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let was = this.dock.sorted(dock);
                            let down = was.is_some_and(|w| w.0 == i && !w.1);
                            this.dock.sort.insert(dock, (i, down));
                            cx.notify();
                        })),
                )
            }));
        let busy = self.dock.task.is_some() && n == 0 && self.dock.ask(dock).is_empty();
        let focus = ring(&t);
        let list = uniform_list(
            "rows",
            n,
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                range.filter_map(|i| this.table_row(dock, i, cx)).collect()
            }),
        )
        .track_scroll(&self.dock.scroll)
        .size_full();
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(
                div().id("across").size_full().overflow_x_scroll().child(
                    div()
                        .h_full()
                        .w_full()
                        .min_w(px(if columns.len() > 7 { 620. } else { 420. }))
                        .px(px(6.))
                        .pb(px(6.))
                        .flex()
                        .flex_col()
                        .child(head)
                        .when(n == 0, |s| {
                            s.child(empty(if busy {
                                "Working…"
                            } else {
                                "No rows match the filter."
                            }))
                        })
                        .child(
                            div()
                                .id("table")
                                .role(Role::Grid)
                                .aria_label("Rows")
                                .track_focus(&self.dock_focus)
                                .tab_index(0)
                                .flex_1()
                                .min_h_0()
                                .rounded(px(8.))
                                .focus_visible(move |s| s.shadow(focus))
                                .on_key_down(cx.listener(move |this, e: &KeyDownEvent, _, cx| {
                                    let n = this.dock.rows.len();
                                    let at = this.dock.rows.iter().position(|r| this.row_on(dock, *r as usize));
                                    let Some(to) = step(at, n, e) else { return };
                                    cx.stop_propagation();
                                    this.dock.scroll.scroll_to_item(to, ScrollStrategy::Nearest);
                                    let row = this.dock.rows[to] as usize;
                                    this.pick_row(dock, row, false, cx);
                                }))
                                .child(list),
                        ),
                ),
            )
            .child(
                div()
                    .absolute()
                    .top(px(28.))
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .child(Scrollbar::vertical(&self.dock.scroll)),
            )
            .into_any_element()
    }

    fn table_row(&self, dock: Dock, i: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let row = *self.dock.rows.get(i)? as usize;
        let t = &self.t;
        let table = self.table(&self.design, dock);
        let on = self.row_on(dock, row);
        let cells = table.columns().iter().enumerate().map(|(c, column)| {
            let cell = table.cell(row, c);
            let ink = match cell.tone {
                Tone::Plain => None,
                Tone::Muted => Some(t.ink3),
                Tone::Bad => Some(t.err),
            };
            share(column.width)
                .px(px(12.))
                .flex()
                .items_center()
                .gap(px(6.))
                .when(column.right, |s| s.justify_end())
                .when_some(ink, |s, ink| s.text_color(ink))
                .children(cell.swatches.iter().map(|l| swatch(self.colour_of(*l))))
                .child(div().min_w_0().truncate().child(cell.text))
        });
        Some(
            div()
                .id(row)
                .role(Role::Row)
                .aria_selected(on)
                .relative()
                .w_full()
                .h(px(self.row()))
                .flex()
                .items_center()
                .rounded(px(8.))
                .hover(|s| s)
                .when(on, |s| s.bg(t.pick).text_color(t.pick_ink))
                .when(!on, |s| s.child(wash(t.raised, 8.)))
                .children(cells)
                .on_click(cx.listener(move |this, e: &gpui::ClickEvent, window, cx| {
                    this.dock_focus.focus(window, cx);
                    let m = e.modifiers();
                    this.pick_row(dock, row, m.shift || m.platform || m.control, cx);
                }))
                .into_any_element(),
        )
    }

    // ---- rules ----

    fn rules_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let t = self.t.clone();
        let d = self.design.clone();
        let b = &d.board;
        let u = self.unit();
        let show = |v: Option<Nm>| v.map_or("–".to_owned(), |v| u.show(v as f64, 3));
        let areas: Vec<_> = b.zones.iter().filter(|z| z.keepout.is_some()).collect();
        let l = &b.limits;
        let limits = [
            ("Clearance", l.clearance),
            ("Track width", l.track_width),
            ("Via size", l.via_size),
            ("Copper ring", l.annular_ring),
            ("Hole", l.hole),
            ("Hole to hole", l.hole_to_hole),
            ("Hole to copper", l.hole_clearance),
            ("Copper to edge", l.edge_clearance),
        ];
        let count = [
            b.classes.len(),
            0,
            areas.len(),
            0,
            limits.iter().filter(|l| l.1.is_some()).count(),
        ];

        let nav = glide("rulenav", Some(self.rule_tab), plate(&t, t.pick, 7., false))
            .role(Role::TabList)
            .aria_label("Rules")
            .flex()
            .flex_col()
            .flex_none()
            .w(px(180.))
            .py(px(8.))
            .pr(px(8.))
            .border_r_1()
            .border_color(t.line)
            .children(RULES.iter().enumerate().map(|(i, name)| {
                let on = i == self.rule_tab;
                let n = if count[i] > 0 {
                    count[i].to_string()
                } else {
                    String::new()
                };
                list_line(i, *name, n, on, self.row(), &t)
                    .role(Role::Tab)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.rule_tab = i;
                        cx.notify();
                    }))
            }))
            .child(
                div()
                    .px(px(9.))
                    .pt(px(8.))
                    .text_color(t.ink3)
                    .child("When rules disagree, an area wins, then a value between two classes, then the class."),
            );

        let note = |text: &'static str| {
            div()
                .px(px(9.))
                .pt(px(8.))
                .max_w(px(520.))
                .text_color(t.ink3)
                .child(text)
                .into_any_element()
        };
        let grid = |heads: Vec<String>, rows: Vec<Vec<String>>| {
            let line = |cells: Vec<String>, high: f32, head: bool| {
                div()
                    .flex()
                    .items_center()
                    .h(px(high))
                    .when(head, |s| s.text_color(t.ink3))
                    .children(cells.into_iter().enumerate().map(|(i, c)| {
                        div()
                            .px(px(if i == 0 { 9. } else { 6. }))
                            .w(px(if i == 0 { 150. } else { 74. }))
                            .flex_none()
                            .truncate()
                            .when(i > 0, |s| s.text_right())
                            .child(c)
                    }))
            };
            div()
                .id("grid")
                .role(Role::Grid)
                .child(line(heads, 28., true))
                .children(rows.into_iter().map(|r| line(r, 32., false)))
                .into_any_element()
        };
        let heads = |list: &[&str]| list.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let body: Vec<AnyElement> = match self.rule_tab {
            0 => {
                let mut sizes = vec![0usize; b.classes.len()];
                for n in &d.facts.net_list {
                    if let Some(s) = b.nets.get(n.0 as usize).and_then(|n| sizes.get_mut(n.class as usize)) {
                        *s += 1;
                    }
                }
                let rows = b.classes.iter().zip(sizes).map(|(c, n)| {
                    let mut row = vec![c.name.to_string(), n.to_string()];
                    let own = [
                        c.clearance,
                        c.track_width,
                        c.via_size,
                        c.via_drill,
                        c.pair_width,
                        c.pair_gap,
                    ];
                    row.extend(own.map(show));
                    row
                });
                let titles = [
                    "Name",
                    "Nets",
                    "Clearance",
                    "Track",
                    "Via",
                    "Via hole",
                    "Pair track",
                    "Pair gap",
                ];
                vec![
                    grid(heads(&titles), rows.collect()),
                    note("These come from the design. Changing them here is not built yet."),
                ]
            }
            1 => {
                let mut titles = vec![String::new()];
                titles.extend(b.classes.iter().map(|c| c.name.to_string()));
                let rows = b.classes.iter().enumerate().map(|(i, a)| {
                    let mut row = vec![a.name.to_string()];
                    row.extend(b.classes.iter().enumerate().map(|(j, c)| {
                        if j > i {
                            String::new()
                        } else {
                            show(a.clearance.max(c.clearance))
                        }
                    }));
                    row
                });
                vec![
                    grid(titles, rows.collect()),
                    note("Each number is the larger clearance of the two classes. Setting your own is not built yet."),
                ]
            }
            2 if areas.is_empty() => vec![note("This design has no rule areas.")],
            2 => {
                let rows = areas.iter().map(|z| {
                    let k = z.keepout.unwrap_or_default();
                    let no = |v| if v { "No".to_owned() } else { "Allowed".to_owned() };
                    let name = z.name.as_deref().unwrap_or("Unnamed").to_owned();
                    vec![
                        name,
                        no(k.tracks),
                        no(k.vias),
                        no(k.pads),
                        no(k.copper),
                        no(k.footprints),
                    ]
                });
                vec![grid(
                    heads(&["Name", "Tracks", "Vias", "Pads", "Areas", "Parts"]),
                    rows.collect(),
                )]
            }
            3 => vec![note(
                "Length targets and pair matching are not read from the design yet.",
            )],
            _ => {
                let rows = limits.iter().map(|(n, v)| vec![(*n).to_owned(), show(*v)]);
                vec![
                    grid(heads(&["Limit", "Value"]), rows.collect()),
                    note("What your board maker can produce. A dash means the design does not say."),
                ]
            }
        };
        let scroll = self.scroll("rules");
        scroller(
            "rules",
            &scroll,
            div().px(px(6.)).pb(px(6.)).flex().gap(px(14.)).child(nav).child(
                div()
                    .id("rulebox")
                    .flex_1()
                    .min_w_0()
                    .overflow_x_scroll()
                    .pt(px(2.))
                    .pb(px(10.))
                    .children(body),
            ),
        )
        .into_any_element()
    }
}

/// Where a list goes on this key, or `None` if the key means nothing to it.
pub fn step(at: Option<usize>, n: usize, e: &KeyDownEvent) -> Option<usize> {
    if n == 0 || e.keystroke.modifiers.modified() {
        return None;
    }
    let last = n - 1;
    Some(match (e.keystroke.key.as_str(), at) {
        ("down" | "up", None) | ("home", _) => 0,
        ("down", Some(i)) => (i + 1).min(last),
        ("up", Some(i)) => i.saturating_sub(1),
        ("pagedown", i) => (i.unwrap_or(0) + 10).min(last),
        ("pageup", i) => i.unwrap_or(0).saturating_sub(10),
        ("end", _) => last,
        _ => return None,
    })
}

fn share(width: Option<f32>) -> Div {
    match width {
        Some(w) => div().flex_none().min_w_0().w(relative(w / 100.)),
        None => div().flex_1().min_w_0(),
    }
}
