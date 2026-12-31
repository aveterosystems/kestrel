//! The nets that the crosstalk check finds coupling into a line over its whole length, on its own layer and on those
//! with no plane between. A click chooses the finding, which lights up the tracks of both nets that run together.

use ecad_check::drc;
use ecad_model::{LayerId, NetId};
use ecad_rules::ItemId;
use gpui::{AnyElement, Context, Div, Stateful, StatefulInteractiveElement};

use crate::{
    checks::{Kind, Set, finding::Amount},
    design::names::net_short,
    panels::section::list_line,
    simulate::{panel::remark, signals::Signal},
    workspace::Workspace,
};

/// One net that couples into the line.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::simulate) struct Aggressor {
    /// Its place among the board's findings.
    pub at: usize,
    pub net: NetId,
    /// Where it is not on the line's own layer.
    pub layer: Option<LayerId>,
    /// The larger of the near and far end, as a share.
    pub share: f64,
}

impl Workspace {
    /// The rows of the nets that couple into the line, or a word on how to have them.
    pub(super) fn aggressor_rows(&self, signal: Signal, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if !self.design.board.signal_checks.crosstalk {
            let words = "Crosstalk check is off. Turn it on to list every net that couples in.";
            return vec![
                remark(words, &self.theme),
                self.command_link("crosstalk", "Signal checks", cx),
            ];
        }
        let found = self.aggressors(signal);
        if found.is_empty() {
            return vec![remark(
                "No net over the crosstalk limit, on this layer or another.",
                &self.theme,
            )];
        }
        let rows = found.into_iter().map(|a| self.aggressor_line(a, cx)).collect();
        let about = "Whole length, on every layer with no plane between.";
        vec![Self::wide_rows(rows), remark(about, &self.theme)]
    }

    /// The crosstalk findings of the board whose victim is the line or its partner, the strongest first.
    pub(in crate::simulate) fn aggressors(&self, signal: Signal) -> Vec<Aggressor> {
        let Some(findings) = self.checks.of(Set::Board).findings.as_ref() else {
            return vec![];
        };
        let tracks = &self.design.board.tracks;
        let track = |id: Option<&ItemId>| match id {
            Some(ItemId::Track(i)) => tracks.get(*i as usize),
            _ => None,
        };
        let mut found: Vec<Aggressor> = findings
            .all
            .iter()
            .enumerate()
            .filter(|(_, f)| f.kind == Kind::Board(drc::Kind::Crosstalk))
            .filter_map(|(at, f)| {
                let (victim, loud) = (track(f.items.first())?, track(f.items.get(1))?);
                let share = match f.found? {
                    Amount::Share(millionths) => millionths as f64 / 1e6,
                    _ => return None,
                };
                signal.nets().any(|n| n == victim.net).then_some(Aggressor {
                    at,
                    net: loud.net,
                    layer: (loud.layer != victim.layer).then_some(loud.layer),
                    share,
                })
            })
            .collect();
        found.sort_by(|a, b| b.share.total_cmp(&a.share));
        found
    }

    fn aggressor_line(&self, aggressor: Aggressor, cx: &mut Context<Self>) -> Stateful<Div> {
        let mut name = net_short(&self.full_net_name(aggressor.net)).to_string();
        if let Some(layer) = aggressor.layer {
            name = format!("{name}, on {}", self.design.layer_name(layer));
        }
        let share = format!("{:.1} %", aggressor.share * 100.);
        let at = aggressor.at;
        let on = self
            .chosen_finding()
            .is_some_and(|(c, _)| c.set == Set::Board && c.at == at);
        list_line(("aggressor", at), name, share, on, self.row_height(), &self.theme)
            .on_click(cx.listener(move |this, _, _, cx| this.choose_finding(Set::Board, at, cx)))
    }
}
