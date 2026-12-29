//! The clearance between every two net classes, or every two kinds of copper. A click on a value makes it a box to type
//! in.

use std::sync::Arc;

use ecad_model::Limit;
use ecad_rules::{Between, CopperKind, Reason, Rules, Sides, limits_in_force};
use gpui::{
    AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, Role, Stateful, Styled, Window, div, prelude::*,
    px,
};

use crate::{
    board_setup::SetupPage,
    checks::capital,
    widgets::{Seg, choice, link, press, seg, tip, wash},
    workspace::Workspace,
};

/// The grid as it was last worked out.
pub(super) struct Grid {
    rules: Arc<Rules>,
    by_object: bool,
    names: Vec<String>,
    /// Each row up to the column of its own name, as the rest would say the same again.
    rows: Vec<Vec<(Sides, Between)>>,
}

/// How wide the names and the values are. All kinds of copper fit in the panel at its usual width, and the names of classes
/// need more room.
const KINDS: [f32; 2] = [42., 51.];
const CLASSES: [f32; 2] = [68., 74.];
/// The room that few classes share, so that their names can be read.
const SHARED: f32 = 182.;
const HIGH: f32 = 27.;

/// The gaps that are the same for the whole board.
const WHOLE: [Limit; 3] = [Limit::HoleToCopper, Limit::HoleToHole, Limit::CopperToEdge];

impl Workspace {
    /// The grid with what belongs to it. `in_setup` is the one in the board setup, which has boxes of its own.
    pub(crate) fn clearances(
        &mut self,
        in_setup: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let rules = match self.rules_now() {
            Ok(rules) => rules,
            Err(why) => return vec![self.rules_note(why)],
        };
        let by_object = self.design_rules.by_object;
        let kinds = vec![choice("By class"), choice("By object")];
        let pick = |this: &mut Self, i: usize, _: &mut Window, cx: &mut Context<Self>| {
            this.leave_rule(cx);
            this.design_rules.by_object = i == 1;
            cx.notify();
        };
        let id = if in_setup { "setupGridOf" } else { "gridOf" };
        let kinds = seg(
            id,
            Seg::Plain,
            kinds,
            Some(usize::from(by_object)),
            &self.theme,
            cx,
            pick,
        );
        let head = div().flex().px(px(14.)).pt(px(4.)).pb(px(8.)).child(kinds);
        let mut body = vec![head.into_any_element(), self.grid_of(in_setup, &rules, window, cx)];
        let wrong = self.design_rules.boxes.first_wrong().map(str::to_owned);
        body.extend(wrong.map(|why| {
            let line = div().px(px(14.)).pt(px(6.)).text_color(self.theme.err);
            line.child(why).into_any_element()
        }));
        body.push(self.whose_clearance(&rules, cx));
        if by_object {
            body.push(self.rules_note("For nets in Default. A net class can ask for more."));
            body.push(self.whole_board(&rules, cx));
        }
        body
    }

    fn grid_of(
        &mut self,
        in_setup: bool,
        rules: &Arc<Rules>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.work_out_grid(rules);
        let Some(grid) = self.design_rules.grid.take() else {
            return div().into_any_element();
        };
        let [wide_name, least] = if grid.by_object { KINDS } else { CLASSES };
        let wide = match grid.by_object {
            true => least,
            false => (SHARED / grid.names.len() as f32).clamp(least, 110.),
        };
        let head = |name: &str| {
            let words = div()
                .min_w_0()
                .truncate()
                .text_color(self.theme.ink3)
                .child(name.to_owned());
            let key = format!("{in_setup} {name}");
            div()
                .id(gpui::SharedString::from(key))
                .tooltip(tip(&self.theme, name.to_owned(), String::new()))
                .child(words)
        };
        let titles = grid.names.iter().map(|name| {
            cell(wide)
                .px(px(9.))
                .flex()
                .justify_end()
                .child(head(name).max_w_full())
        });
        let titles = line().child(div().flex_none().w(px(wide_name))).children(titles);
        let names: Vec<_> = grid
            .names
            .iter()
            .map(|name| head(name).flex_none().w(px(wide_name)).pr(px(6.)))
            .collect();
        let mut rows = vec![];
        for (name, values) in names.into_iter().zip(&grid.rows) {
            let mut row = line().child(name);
            for (sides, between) in values {
                row = row.child(cell(wide).child(self.clearance_cell(in_setup, *sides, *between, window, cx)));
            }
            rows.push(row);
        }
        self.design_rules.grid = Some(grid);
        div()
            .id(if in_setup { "setupGrid" } else { "clearanceGrid" })
            .role(Role::Grid)
            .aria_label("Clearances")
            .overflow_x_scroll()
            .pl(px(14.))
            .pr(px(6.))
            .child(div().flex().flex_col().child(titles).children(rows))
            .into_any_element()
    }

    fn work_out_grid(&mut self, rules: &Arc<Rules>) {
        let by_object = self.design_rules.by_object;
        let known = self.design_rules.grid.as_ref();
        if known.is_some_and(|grid| grid.by_object == by_object && Arc::ptr_eq(&grid.rules, rules)) {
            return;
        }
        let names: Vec<String> = match by_object {
            true => CopperKind::ALL.iter().map(|kind| kind_name(*kind).to_owned()).collect(),
            false => rules
                .board()
                .classes
                .iter()
                .map(|class| class.name.to_string())
                .collect(),
        };
        let sides = |row: usize, column: usize| match by_object {
            true => Sides::Kinds(CopperKind::ALL[row], CopperKind::ALL[column]),
            false => Sides::Classes(row as u32, column as u32),
        };
        let row = |row| {
            (0..=row)
                .map(move |column| sides(row, column))
                .map(|sides| (sides, rules.clearance_between(sides)))
        };
        let rows = (0..names.len()).map(|n| row(n).collect()).collect();
        self.design_rules.grid = Some(Grid {
            rules: rules.clone(),
            by_object,
            names,
            rows,
        });
    }

    /// One value: a box when it is picked, and otherwise words that can be pressed.
    fn clearance_cell(
        &mut self,
        in_setup: bool,
        sides: Sides,
        between: Between,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.design_rules.picked == Some(sides) {
            return self
                .between_box(in_setup, sides, between, window, cx)
                .into_any_element();
        }
        let theme = &self.theme;
        let value = self.unit().show(between.least as f64, 3);
        let name = format!("{}, {value}", self.sides_in_words(sides));
        let button: Stateful<Div> = press(gpui::SharedString::from(format!("{in_setup} {sides:?}")), name, theme)
            .debug_selector(move || format!("{} {sides:?}", if in_setup { "setup" } else { "grid" }))
            .h(px(23.))
            .px(px(8.))
            .justify_end()
            .rounded(px(6.))
            .child(wash(theme.raised, 6.))
            .when(between.is_own, |s| s.font_weight(FontWeight::SEMIBOLD))
            .when(!between.is_own, |s| s.text_color(theme.ink2))
            .child(div().relative().child(value));
        button
            .on_click(cx.listener(move |this, _, window, cx| this.pick_clearance(in_setup, sides, window, cx)))
            .into_any_element()
    }

    /// Who asks for the value that is picked, and the way back to that of the classes.
    fn whose_clearance(&self, rules: &Rules, cx: &mut Context<Self>) -> AnyElement {
        let Some(sides) = self.design_rules.picked else {
            return self.rules_note("Click a value to change it.");
        };
        let between = rules.clearance_between(sides);
        let value = self.unit().full(between.least as f64, 3);
        let who = match between.from {
            _ if between.is_own => "Set for these two.".to_owned(),
            Reason::Class(..) if matches!(sides, Sides::Classes(..)) => "The larger of the two classes.".to_owned(),
            Reason::Board => "The board's least clearance.".to_owned(),
            from => format!("{}.", capital(&rules.explain(from))),
        };
        let clear = between.is_own.then(|| {
            link("classValue", "Use the class value", &self.theme)
                .debug_selector(|| "class value".into())
                .on_click(cx.listener(move |this, _, window, cx| this.clear_clearance(sides, window, cx)))
        });
        div()
            .px(px(14.))
            .py(px(8.))
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .child(format!("{value}, {}", self.sides_in_words(sides))),
            )
            .child(div().text_color(self.theme.ink3).child(who))
            .children(clear.map(|clear| div().flex().child(clear)))
            .into_any_element()
    }

    /// Such as "USB_DIFF to Default".
    pub(super) fn sides_in_words(&self, sides: Sides) -> String {
        let class = |n: u32| {
            let class = self.design.board.classes.get(n as usize);
            class.map_or("Default".to_owned(), |class| class.name.to_string())
        };
        match sides {
            Sides::Classes(a, b) => format!("{} to {}", class(a), class(b)),
            Sides::Kinds(a, b) => format!("{} to {}", kind_name(a), kind_name(b).to_lowercase()),
        }
    }

    /// The gaps that don't depend on the kind of copper, which are limits of the board.
    fn whole_board(&self, rules: &Rules, cx: &mut Context<Self>) -> AnyElement {
        let limits = limits_in_force(&rules.board().limits);
        let row = |limit: Limit| {
            let value = limit.of(&limits).unwrap_or_default();
            let name = div().flex_1().text_color(self.theme.ink3).child(limit.title());
            line().child(name).child(self.unit().full(value as f64, 3))
        };
        let open = link("wholeBoard", "Board limits", &self.theme)
            .on_click(cx.listener(|this, _, window, cx| this.open_setup(Some(SetupPage::Limits), window, cx)));
        div()
            .max_w(px(320.))
            .px(px(14.))
            .pt(px(4.))
            .children(WHOLE.map(row))
            .child(div().flex().pt(px(4.)).child(open))
            .into_any_element()
    }
}

fn line() -> Div {
    div().flex().flex_none().items_center().h(px(HIGH))
}

fn cell(wide: f32) -> Div {
    div().flex_none().w(px(wide)).px(px(1.))
}

fn kind_name(kind: CopperKind) -> &'static str {
    match kind {
        CopperKind::Track => "Track",
        CopperKind::Pad => "Pad",
        CopperKind::Via => "Via",
        CopperKind::Area => "Area",
    }
}
