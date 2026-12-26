//! The impedance of a line and whether it is good, in one figure and a sentence.

use gpui::{AnyElement, Context, Div, Stateful, StatefulInteractiveElement};

use crate::{
    drawings::shows::OtherLayers,
    simulate::{
        panel::signals::plain,
        signals::{Judged, Signal, signal_name},
    },
    widgets::icons,
    workspace::Workspace,
};

impl Workspace {
    /// The impedance and whether it is good, or why there is none.
    pub(super) fn signal_heading(&self, cx: &mut Context<Self>) -> AnyElement {
        let lines = &self.simulation.lines;
        let Some(signal) = lines.chosen else {
            return self.heading(
                "Signals",
                "No net on this board has tracks that could be a line.",
                vec![],
            );
        };
        let name = signal_name(&self.design, signal);
        if let Some(problem) = lines.problems.first() {
            return self.heading(name, problem.text.clone(), vec![]);
        }
        if lines.found.is_none() {
            return self.heading(name, format!("{}…", lines.step.unwrap_or("Starting")), vec![]);
        }
        let judged = &lines.judged;
        let title = match judged.usual {
            Some(z) => format!("{z:.1} Ω"),
            None if judged.missing > 0. => "No return path".to_owned(),
            None => "No impedance".to_owned(),
        };
        let kind = if signal.partner.is_some() { ", differential" } else { "" };
        let mut about = format!("{name}{kind}. {}", self.signal_verdict(signal, judged));
        let mut buttons: Vec<Stateful<Div>> = vec![];
        if !self.board_3d.shown {
            buttons.extend(self.head_commands(&[("d3", "See in 3D")], cx));
        } else if self.line_hides_inside() {
            about.push_str(" Its tracks are inside the board.");
            let only = self.head_button("only", "Show only its layer", icons::action("only", false));
            buttons.push(only.on_click(cx.listener(|this, _, _, cx| {
                this.show_only_its_layer();
                cx.notify();
            })));
        }
        self.heading(title, about, buttons)
    }

    /// Whether most of the line's length is under the outer layers of the board in 3D.
    pub(in crate::simulate) fn line_hides_inside(&self) -> bool {
        if self.board_shows.others == OtherLayers::Hide {
            return false;
        }
        let copper = &self.design.facts.copper;
        let outside = [copper.first(), copper.last()];
        let (mut hidden, mut all) = (0., 0.);
        let along = self.simulation.lines.found.iter().flat_map(|f| &f.along);
        for piece in along.flat_map(|a| &a.1.pieces) {
            let length = ((piece.to.x - piece.from.x) as f64).hypot((piece.to.y - piece.from.y) as f64);
            all += length;
            if !outside.contains(&Some(&piece.layer)) {
                hidden += length;
            }
        }
        hidden > all / 2.
    }

    /// Hides every layer but the one the line is cut on. Commands for layers would leave the results.
    pub(in crate::simulate) fn show_only_its_layer(&mut self) {
        let layer = self.simulation.lines.look.as_ref().map(|l| l.piece.layer);
        if let Some(i) = self.design.facts.copper.iter().position(|l| Some(*l) == layer) {
            self.board_shows.layer = i;
            self.board_shows.others = OtherLayers::Hide;
        }
    }

    /// Whether the line is as it should be, in a sentence.
    fn signal_verdict(&self, signal: Signal, judged: &Judged) -> String {
        if judged.missing > 0. {
            let length = self.unit().full(judged.missing, 2);
            return format!("{length} of its tracks have no copper that brings the current back.");
        }
        let Some(target) = self.target_of(signal) else {
            return "Half of its length is above this and half below.".into();
        };
        let wanted = format!("{} Ω ± {} %", target.ohms, plain(target.tolerance * 100.));
        match judged.met.filter(|_| judged.usual.is_some()) {
            None => "None of it could be worked out.".into(),
            Some([low, high]) => {
                let edge = plain((self.rise_of(signal) * 1e12).round());
                format!("An edge of {edge} ps meets {low:.1} to {high:.1} Ω. The target is {wanted}.")
            }
        }
    }
}
