//! The ground of the board: how whole it is in one figure, what runs on its layer, the cuts in it and the return
//! currents that go round them.

use ecad_check::ground::{Ground, Return, wide_clearance};
use ecad_model::{MM, NetId, Nm, Point};
use gpui::{AnyElement, Context, Div, Stateful, Styled, Window, prelude::*};

use crate::{
    design::names::net_short,
    panels::section::list_line,
    simulate::{
        ResultKind,
        figures::show,
        ground::{Shown, WAYS_BACK},
        panel::remark,
    },
    widgets::rows::{pairs, row},
    workspace::{View, Workspace},
};

impl Workspace {
    pub(super) fn ground_heading(&self) -> AnyElement {
        let Some(ground) = &self.simulation.ground.found else {
            return self.heading("Looking at the ground…", "", vec![]);
        };
        let layers = self.ground_layer_names(ground);
        let (title, about) = match (ground.layers.is_empty(), ground.is_filled) {
            (true, _) => (
                "No ground layer".to_owned(),
                "Add a ground area over most of one layer.".to_owned(),
            ),
            (_, false) => (
                "Not filled".to_owned(),
                format!("Fill the ground area on {layers} to see its cuts."),
            ),
            _ if is_whole(ground) => (
                "Whole".to_owned(),
                format!("Nothing in the way of currents on {layers}."),
            ),
            _ => (
                longer(ground),
                format!("Ways through the ground on {layers}, against straight ones on average."),
            ),
        };
        self.heading(title, about, vec![])
    }

    pub(super) fn ground_sections(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(ground) = self.simulation.ground.found.clone() else {
            return vec![];
        };
        let mut out = vec![];
        out.extend(self.ways_back(&ground, window, cx));
        out.extend(self.ground_cuts(&ground, window, cx));
        out.extend(self.ground_runs(&ground, window, cx));
        if ground.is_filled {
            let facts = vec![
                row("Limit", "None published. Compare layouts"),
                row("Signals", "Return right under the track"),
                row("Supplies", "Return straight from part to part"),
                row("Source", "Texas Instruments SCAA082A"),
            ];
            let body = vec![pairs(&self.theme, facts)];
            out.push(self.section("Method", "", body, window, cx));
        }
        out
    }

    fn ways_back(&mut self, ground: &Ground, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let count = ground.returns.len();
        if count == 0 {
            return None;
        }
        let (_, more) = self.first_few(WAYS_BACK, (0..count).collect(), |_| false, cx);
        let listed = self.listed_ways_back().iter().enumerate();
        let rows = listed.map(|(n, back)| {
            let name = format!("{}  {}", n + 1, self.net_near(&[back.net], back.detours[0].at));
            self.ground_line(Shown::Return(n), name, self.further(back), cx)
        });
        let mut body = vec![Self::wide_rows(rows.collect())];
        body.extend(more);
        body.push(remark(
            "How much further the return current goes round cuts. Numbered on the board, worst first.",
            &self.theme,
        ));
        if let Some(clearance) = wide_clearance(&self.design.board) {
            let about = format!(
                "The ground area keeps {} from other nets, which cuts it between vias close together. Try {}.",
                self.unit().full(clearance as f64, 1),
                self.unit().full(MM as f64 / 5.0, 1)
            );
            body.push(remark(about, &self.theme));
        }
        let all = format!("+{}", self.unit().full(ground.extra() as f64, 1));
        Some(self.section("Ways back", all, body, window, cx))
    }

    fn ground_cuts(&mut self, ground: &Ground, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if ground.cuts.is_empty() {
            return None;
        }
        let (few, more) = self.first_few("ground cuts", (0..ground.cuts.len()).collect(), |_| false, cx);
        let rows = few.into_iter().map(|n| {
            let cut = &ground.cuts[n];
            let name = self.net_near(&cut.nets, middle(cut.ends));
            self.ground_line(Shown::Cut(n), name, self.unit().full(cut.length as f64, 1), cx)
        });
        let mut body = vec![Self::wide_rows(rows.collect())];
        body.extend(more);
        Some(self.section("Cuts", ground.cuts.len().to_string(), body, window, cx))
    }

    fn ground_runs(&mut self, ground: &Ground, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if ground.runs.is_empty() {
            return None;
        }
        let (few, more) = self.first_few("ground runs", (0..ground.runs.len()).collect(), |_| false, cx);
        let rows = few.into_iter().map(|n| {
            let run = &ground.runs[n];
            let name = self.net_near(&[run.net], middle(run.ends));
            self.ground_line(Shown::Run(n), name, self.unit().full(run.length as f64, 1), cx)
        });
        let mut body = vec![Self::wide_rows(rows.collect())];
        body.extend(more);
        let long: Nm = ground.runs.iter().map(|run| run.length).sum();
        let note = self.unit().full(long as f64, 1);
        Some(self.section("Tracks in the ground", note, body, window, cx))
    }

    fn ground_line(&self, what: Shown, name: String, small: String, cx: &mut Context<Self>) -> Stateful<Div> {
        let ground = &self.simulation.ground;
        let on = ground.shown == Some(what);
        let id = match what {
            Shown::Run(n) => ("ground run", n),
            Shown::Cut(n) => ("ground cut", n),
            Shown::Return(n) => ("way back", n),
        };
        list_line(id, name, small, on, self.row_height(), &self.theme)
            .when(on, |s| s.bg(self.theme.pick))
            .when(ground.is_old, |s| s.opacity(0.5))
            .on_click(cx.listener(move |this, _, _, cx| this.show_on_ground(what, cx)))
    }

    /// In the health of the board, once it has a ground layer with copper.
    pub(super) fn ground_health(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let found = &self.simulation.ground;
        let small = self.ground_in_short()?;
        let on = self.view == View::Simulate && self.result_kind == ResultKind::Ground;
        let line = list_line("ground", "Ground layer", small, on, self.row_height(), &self.theme);
        let line = line.when(found.is_old, |s| s.opacity(0.5));
        Some(line.on_click(cx.listener(|this, _, _, cx| this.simulate(ResultKind::Ground, cx))))
    }

    /// The one figure, for a ground layer with copper.
    pub(super) fn ground_in_short(&self) -> Option<String> {
        let ground = self
            .simulation
            .ground
            .found
            .as_ref()
            .filter(|ground| ground.is_filled)?;
        Some(match is_whole(ground) {
            true => "whole".to_owned(),
            false => longer(ground),
        })
    }

    fn further(&self, back: &Return) -> String {
        match back.is_cut_off() {
            true => "No way back".to_owned(),
            false => format!("+{}", self.unit().full(back.extra() as f64, 1)),
        }
    }

    /// Such as "MB_IN1, +5V near U2".
    fn net_near(&self, nets: &[NetId], at: Point) -> String {
        const MOST: usize = 2;
        let names: Vec<String> = nets
            .iter()
            .take(MOST)
            .map(|net| net_short(&self.full_net_name(*net)))
            .collect();
        let names = match (names.is_empty(), nets.len() > MOST) {
            (true, _) => "Opening".to_owned(),
            (_, true) => format!("{}…", names.join(", ")),
            _ => names.join(", "),
        };
        format!("{names}{}", self.near_part(at, None))
    }

    fn ground_layer_names(&self, ground: &Ground) -> String {
        let names: Vec<&str> = ground
            .layers
            .iter()
            .map(|layer| self.design.layer_name(*layer))
            .collect();
        names.join(", ")
    }
}

/// Whether the figure would be 0.0 % and no current goes round anything.
fn is_whole(ground: &Ground) -> bool {
    ground.longer < 0.0005 && ground.returns.is_empty()
}

/// Such as "10.3 % longer".
fn longer(ground: &Ground) -> String {
    show(ResultKind::Ground, ground.longer * 100.)
}

fn middle([a, b]: [Point; 2]) -> Point {
    Point::new((a.x + b.x) / 2, (a.y + b.y) / 2)
}
