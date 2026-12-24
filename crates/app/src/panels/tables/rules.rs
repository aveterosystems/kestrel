//! The page of design rules.

use ecad_model::{Board, NetClass, Nm, Zone};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Role, Styled, div, prelude::*, px};

use crate::{
    design::Design,
    panels::section::{list_line, scroller},
    settings::Unit,
    theme::Theme,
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
        let limits = limits(&design.board);
        let areas: Vec<&Zone> = design
            .board
            .zones
            .iter()
            .filter(|z| z.keepout.is_some())
            .map(|z| &**z)
            .collect();
        let count = [
            design.board.classes.len(),
            0,
            areas.len(),
            0,
            limits.iter().filter(|l| l.1.is_some()).count(),
        ];
        let page = Page {
            theme: &theme,
            unit: self.unit(),
        };
        let body = match self.rule_tab {
            0 => page.classes(&design),
            1 => page.between_classes(&design.board.classes),
            2 => page.areas(&areas),
            3 => vec![page.note("Length targets and pair matching are not read from the design yet.")],
            _ => page.limits(&limits),
        };
        let nav = self.rules_list(count, cx);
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

    /// The kinds of rule, with how many there are of each.
    fn rules_list(&self, count: [usize; 5], cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        glide("rulenav", Some(self.rule_tab), plate(theme, theme.pick, 7., false))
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
                list_line(i, *name, n, on, self.row_height(), theme)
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
            )
    }
}

fn limits(board: &Board) -> [(&'static str, Option<Nm>); 8] {
    let limits = &board.limits;
    [
        ("Clearance", limits.clearance),
        ("Track width", limits.track_width),
        ("Via size", limits.via_size),
        ("Copper ring", limits.annular_ring),
        ("Hole", limits.hole),
        ("Hole to hole", limits.hole_to_hole),
        ("Hole to copper", limits.hole_clearance),
        ("Copper to edge", limits.edge_clearance),
    ]
}

/// Draws one page of rules.
struct Page<'a> {
    theme: &'a Theme,
    unit: Unit,
}

impl Page<'_> {
    fn classes(&self, design: &Design) -> Vec<AnyElement> {
        let board = &design.board;
        let mut sizes = vec![0usize; board.classes.len()];
        for id in &design.facts.net_list {
            let class = board.nets.get(id.0 as usize).map(|net| net.class as usize);
            if let Some(size) = class.and_then(|c| sizes.get_mut(c)) {
                *size += 1;
            }
        }
        let rows = board.classes.iter().zip(sizes).map(|(class, nets)| {
            let mut row = vec![class.name.to_string(), nets.to_string()];
            let own = [
                class.clearance,
                class.track_width,
                class.via_size,
                class.via_drill,
                class.pair_width,
                class.pair_gap,
            ];
            row.extend(own.map(|v| self.show(v)));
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
            self.grid(&titles, rows.collect()),
            self.note("These come from the design. Changing them here is not built yet."),
        ]
    }

    fn between_classes(&self, classes: &[NetClass]) -> Vec<AnyElement> {
        let mut titles = vec![""];
        titles.extend(classes.iter().map(|c| &*c.name));
        let rows = classes.iter().enumerate().map(|(i, a)| {
            let mut row = vec![a.name.to_string()];
            row.extend(classes.iter().enumerate().map(|(j, b)| {
                if j > i {
                    String::new()
                } else {
                    self.show(a.clearance.max(b.clearance))
                }
            }));
            row
        });
        vec![
            self.grid(&titles, rows.collect()),
            self.note("Each number is the larger clearance of the two classes. Setting your own is not built yet."),
        ]
    }

    fn areas(&self, areas: &[&Zone]) -> Vec<AnyElement> {
        if areas.is_empty() {
            return vec![self.note("This design has no rule areas.")];
        }
        let rows = areas.iter().map(|area| {
            let keepout = area.keepout.unwrap_or_default();
            let no = |v| if v { "No".to_owned() } else { "Allowed".to_owned() };
            vec![
                area.name.as_deref().unwrap_or("Unnamed").to_owned(),
                no(keepout.tracks),
                no(keepout.vias),
                no(keepout.pads),
                no(keepout.copper),
                no(keepout.footprints),
            ]
        });
        vec![self.grid(&["Name", "Tracks", "Vias", "Pads", "Areas", "Parts"], rows.collect())]
    }

    fn limits(&self, limits: &[(&str, Option<Nm>)]) -> Vec<AnyElement> {
        let rows = limits.iter().map(|(name, v)| vec![(*name).to_owned(), self.show(*v)]);
        vec![
            self.grid(&["Limit", "Value"], rows.collect()),
            self.note("What your board maker can produce. A dash means the design does not say."),
        ]
    }

    fn show(&self, v: Option<Nm>) -> String {
        v.map_or("–".to_owned(), |v| self.unit.show(v as f64, 3))
    }

    fn note(&self, text: &'static str) -> AnyElement {
        div()
            .px(px(9.))
            .pt(px(8.))
            .max_w(px(520.))
            .text_color(self.theme.ink3)
            .child(text)
            .into_any_element()
    }

    fn grid(&self, titles: &[&str], rows: Vec<Vec<String>>) -> AnyElement {
        let titles = titles.iter().map(|s| (*s).to_owned()).collect();
        let line = |cells: Vec<String>, high: f32, head: bool| {
            div()
                .flex()
                .items_center()
                .h(px(high))
                .when(head, |s| s.text_color(self.theme.ink3))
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
            .child(line(titles, 28., true))
            .children(rows.into_iter().map(|r| line(r, 32., false)))
            .into_any_element()
    }
}
