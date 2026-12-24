//! The page of design rules.

use ecad_model::Nm;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Role, Styled, div, prelude::*, px};

use crate::{
    panels::section::{list_line, scroller},
    widgets::{glide, plate},
    workspace::Workspace,
};

const RULES: [&str; 5] = [
    "Net classes",
    "Between classes",
    "Rule areas",
    "Length and pairs",
    "Board limits",
];

impl Workspace {
    pub(super) fn rules_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme.clone();
        let design = self.design.clone();
        let board = &design.board;
        let unit = self.unit();
        let show = |v: Option<Nm>| v.map_or("–".to_owned(), |v| unit.show(v as f64, 3));
        let areas: Vec<_> = board.zones.iter().filter(|z| z.keepout.is_some()).collect();
        let l = &board.limits;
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
            board.classes.len(),
            0,
            areas.len(),
            0,
            limits.iter().filter(|l| l.1.is_some()).count(),
        ];

        let nav = glide("rulenav", Some(self.rule_tab), plate(&theme, theme.pick, 7., false))
            .role(Role::TabList)
            .aria_label("Rules")
            .flex()
            .flex_col()
            .flex_none()
            .w(px(180.))
            .py(px(8.))
            .pr(px(8.))
            .border_r_1()
            .border_color(theme.line)
            .children(RULES.iter().enumerate().map(|(i, name)| {
                let on = i == self.rule_tab;
                let n = if count[i] > 0 {
                    count[i].to_string()
                } else {
                    String::new()
                };
                list_line(i, *name, n, on, self.row_height(), &theme)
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
                    .text_color(theme.ink3)
                    .child("When rules disagree, an area wins, then a value between two classes, then the class."),
            );

        let note = |text: &'static str| {
            div()
                .px(px(9.))
                .pt(px(8.))
                .max_w(px(520.))
                .text_color(theme.ink3)
                .child(text)
                .into_any_element()
        };
        let grid = |heads: Vec<String>, rows: Vec<Vec<String>>| {
            let line = |cells: Vec<String>, high: f32, head: bool| {
                div()
                    .flex()
                    .items_center()
                    .h(px(high))
                    .when(head, |s| s.text_color(theme.ink3))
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
                let mut sizes = vec![0usize; board.classes.len()];
                for n in &design.facts.net_list {
                    if let Some(s) = board
                        .nets
                        .get(n.0 as usize)
                        .and_then(|n| sizes.get_mut(n.class as usize))
                    {
                        *s += 1;
                    }
                }
                let rows = board.classes.iter().zip(sizes).map(|(c, n)| {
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
                titles.extend(board.classes.iter().map(|c| c.name.to_string()));
                let rows = board.classes.iter().enumerate().map(|(i, a)| {
                    let mut row = vec![a.name.to_string()];
                    row.extend(board.classes.iter().enumerate().map(|(j, c)| {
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
