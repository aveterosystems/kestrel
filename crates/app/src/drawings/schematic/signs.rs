//! What the user chose of what the sheets show of their nets, and what the rules of the board ask of pairs, which stands
//! beside their wires.

use std::sync::Arc;

use ecad_model::Board;
use ecad_render::{PairRule, PairRules, SheetStyle};
use gpui::Context;
use serde::{Deserialize, Serialize};

use crate::{drawings::net_colours, workspace::Workspace};

/// What the sheets show of their nets. It is kept from one start to the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Signs {
    /// Supplies and grounds have colours of their own and stronger wires.
    pub power: bool,
    /// Labels say where on the other sheets their net goes on.
    pub elsewhere: bool,
    /// The width and the gap of a pair stand beside its wires.
    pub pairs: bool,
    /// The whole net under the pointer stands out.
    pub traces_nets: bool,
}

impl Default for Signs {
    fn default() -> Self {
        Self {
            power: true,
            elsewhere: true,
            pairs: true,
            traces_nets: true,
        }
    }
}

impl Workspace {
    /// Changes what the sheets show of their nets, draws them that way and keeps it.
    pub(crate) fn sign(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Signs)) {
        change(&mut self.settings.signs);
        self.sheet_style_changed(cx);
    }
}

/// Takes over what a style shows of a board: the colours of its nets and what its rules ask of pairs.
pub(crate) fn follow_board(style: &mut SheetStyle, board: &Board) {
    if let Some(colours) = &mut style.net_colours {
        *colours = net_colours::of_sheets(&board.net_settings);
    }
    if let Some(rules) = &mut style.pairs {
        *rules = PairRules {
            of: Arc::new(pairs_of(board)),
            ..rules.clone()
        };
    }
}

/// The pairs whose class asks for a width or a gap. Those of the default class are left out, as it has figures for all
/// nets whether anybody thought of them or not.
fn pairs_of(board: &Board) -> Vec<PairRule> {
    let halves = ecad_rules::pairs(board);
    let positive = board.nets.iter().zip(&halves);
    let rule = |(net, half): (&ecad_model::Net, &Option<ecad_rules::Pair>)| {
        let half = half.as_ref().filter(|half| half.is_positive)?;
        let class = board.classes.get(net.class as usize).filter(|_| net.class != 0)?;
        let other = board.nets.get(half.other.0 as usize)?;
        let (width, gap) = (class.pair_width.or(class.track_width), class.pair_gap);
        (width.is_some() || gap.is_some()).then(|| PairRule {
            nets: [net.name.clone(), other.name.clone()],
            class: class.name.clone(),
            width,
            gap,
        })
    };
    positive.filter_map(rule).collect()
}

#[cfg(test)]
mod tests {
    use ecad_model::{Net, NetClass};

    use super::*;

    #[test]
    fn only_pairs_of_a_class_with_figures_are_told() {
        let net = |name: &str, class| Net {
            name: name.into(),
            class,
        };
        let class = |name: &str, pair_gap| NetClass {
            name: name.into(),
            track_width: Some(250_000),
            pair_gap,
            ..Default::default()
        };
        let board = Board {
            nets: vec![
                net("", 0),
                net("/USB_P", 1),
                net("/USB_N", 1),
                net("/A+", 0),
                net("/A-", 0),
                net("/B+", 1),
            ]
            .into(),
            classes: vec![class("Default", Some(200_000)), class("USB", Some(150_000))].into(),
            ..Default::default()
        };
        let told = pairs_of(&board);
        assert_eq!(told.len(), 1);
        assert_eq!(told[0].nets, ["/USB_P".into(), "/USB_N".into()]);
        assert_eq!((told[0].width, told[0].gap), (Some(250_000), Some(150_000)));
    }
}
