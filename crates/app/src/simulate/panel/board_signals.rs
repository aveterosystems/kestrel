//! The signals of the whole board: what they lose where they change layer, and the list of them all.

use ecad_sim::signals::{LayerChange, Lost, Unknown};
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Stateful, Styled, Window, div, prelude::*};

use crate::{
    design::names::net_short,
    panels::section::list_line,
    simulate::{
        is_ground,
        panel::{FEW, remark},
        signals::{Signal, signal_name},
    },
    widgets::rows::text,
    workspace::Workspace,
};

impl Workspace {
    /// What the review of the board has come to so far.
    pub(super) fn review_heading(&self) -> AnyElement {
        let reviewed = &self.simulation.lines.review;
        if let Some(problem) = reviewed.problems.first() {
            return self.heading("Not reviewed", problem.text.clone(), vec![]);
        }
        let (count, found) = (reviewed.count(), reviewed.worst.len());
        let title = match (reviewed.is_done(), found) {
            (false, 0) if reviewed.left > 0 => "Reviewing…".to_owned(),
            (_, 0) => "Nothing stands out".to_owned(),
            (_, 1) => "1 place to look at".to_owned(),
            (_, found) => format!("{found} places to look at"),
        };
        let about = match (count, reviewed.left) {
            (0, 0) => "No signal on this board changes layer, unless it is a slow one.".to_owned(),
            (count, 0) => match reviewed.count_unknown() {
                0 => format!("All {count} layer changes were worked out. Slow signals are left out."),
                unknown => format!(
                    "Of {count} layer changes, {unknown} could not be worked out and need your own eye. Slow signals are \
                     left out."
                ),
            },
            (count, left) => format!("{count} layer changes so far, the fastest signals first. {left} signals to go."),
        };
        self.heading(title, about, vec![])
    }

    pub(super) fn board_signal_sections(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = vec![];
        out.extend(self.layer_changes(window, cx));
        out.extend(self.passing_section(window, cx));
        out.extend(self.unknown_changes(window, cx));
        out.push(self.signal_list(window, cx));
        out.push(self.class_protocols(window, cx));
        out.push(self.own_protocols(window, cx));
        out
    }

    fn layer_changes(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let count = self.simulation.lines.review.worst.len();
        if count == 0 {
            return None;
        }
        let (_, more) = self.first_few(LAYER_CHANGES, (0..count).collect(), |_| false, cx);
        let rows = self.listed_changes().iter().enumerate();
        let rows = rows.map(|(i, (signal, change))| self.layer_change_line(i, *signal, change, cx));
        let mut body = vec![Self::wide_rows(rows.collect())];
        body.extend(more);
        let about = "The share of the signal's edge that is gone by the time it has passed. Its current comes back on \
                     another plane, and with no ground via close by it has to spread between the two. A ground via \
                     beside the signal's own mends it.";
        body.push(remark(about, &self.theme));
        Some(self.section("Layer changes", "", body, window, cx))
    }

    fn layer_change_line(
        &self,
        i: usize,
        signal: Signal,
        change: &LayerChange,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let name = format!(
            "{}{}",
            signal_name(&self.design, signal),
            self.near_part(change.at, None)
        );
        let small = change.lost.map_or(String::new(), share);
        let at = change.at;
        let lines = &self.simulation.lines;
        let on = lines.chosen == Some(signal) && lines.review.shown == Some(at);
        list_line(("layer change", i), name, small, on, self.row_height(), &self.theme)
            .when(on, |s| s.bg(self.theme.pick))
            .on_click(cx.listener(move |this, _, _, cx| this.show_layer_change(signal, at, cx)))
    }

    /// The layer changes that the panel lists now, the worst first.
    pub(in crate::simulate) fn listed_changes(&self) -> &[(Signal, LayerChange)] {
        let worst = &self.simulation.lines.review.worst;
        let all = self.simulation.all.contains(LAYER_CHANGES);
        &worst[..if all { worst.len() } else { worst.len().min(FEW) }]
    }

    /// Where nothing can be said, and why.
    fn unknown_changes(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let unknown = self.simulation.lines.review.unknown.clone();
        if unknown.is_empty() {
            return None;
        }
        let count = self.simulation.lines.review.count_unknown();
        let supplies = unknown.iter().any(|u| matches!(u.0, Unknown::OtherNet(..)));
        let rows = unknown.into_iter().enumerate().map(|(i, (why, count, signal, at))| {
            list_line(
                ("unknown change", i),
                self.say_unknown(why),
                count.to_string(),
                false,
                self.row_height(),
                &self.theme,
            )
            .on_click(cx.listener(move |this, _, _, cx| this.show_layer_change(signal, at, cx)))
        });
        let mut body = vec![Self::wide_rows(rows.collect())];
        if supplies {
            let about = "Between ground and a supply the current comes back through capacitors, which is not worked \
                         out yet. Look at these yourself: a capacitor between the two nets belongs close by.";
            body.push(remark(about, &self.theme));
        }
        Some(self.section("Not worked out", count.to_string(), body, window, cx))
    }

    pub(super) fn say_unknown(&self, why: Unknown) -> String {
        let name = |net| net_short(&self.full_net_name(net));
        match why {
            Unknown::NoPlane => "No plane beside the via".into(),
            Unknown::Broken(layer) => format!("The plane on {} is broken there", self.design.layer_name(layer)),
            // Ground comes first whichever way the signal goes.
            Unknown::OtherNet(a, b) if is_ground(&self.full_net_name(b)) => format!("From {} to {}", name(b), name(a)),
            Unknown::OtherNet(a, b) => format!("From {} to {}", name(a), name(b)),
            Unknown::TooQuick => "The edge is quicker than 25 ps".into(),
            Unknown::OutOfReach => "Beyond what can be worked out".into(),
        }
    }

    /// What one signal loses at its layer changes, in a few words.
    pub(super) fn own_changes(&self, signal: Signal) -> Option<AnyElement> {
        let changes = self.simulation.lines.review.of(signal)?;
        let count = changes.len();
        let known = || changes.iter().filter_map(|c| c.lost.ok());
        let words = match known().max_by(|a, b| a.most.total_cmp(&b.most)) {
            _ if count == 0 => "None".to_owned(),
            None => format!("{count}, not worked out"),
            Some(worst) if worst.stands_out() => format!("{count}, at worst {}", share(worst)),
            Some(_) if known().count() < count => format!("{count}, some not worked out"),
            Some(_) if count == 1 => "1, under 1 %".to_owned(),
            Some(_) => format!("{count}, each under 1 %"),
        };
        Some(div().child(text(words)).into_any_element())
    }
}

/// Which list is shown in full.
const LAYER_CHANGES: &str = "layer changes";

/// Such as "2.2 to 3.6 %".
fn share(lost: Lost) -> String {
    let [least, most] = [lost.least, lost.most].map(|v| v * 100.);
    if most < 10. {
        format!("{least:.1} to {most:.1} %")
    } else {
        format!("{least:.0} to {most:.0} %")
    }
}
