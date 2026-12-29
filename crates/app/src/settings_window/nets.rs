//! How nets are drawn on the board: in which style they have their colours, and how one of them stands out.

use gpui::Context;

use super::{
    Group, Row,
    rows::{Of, sliding},
};
use crate::{
    drawings::seeing::{RESTS, Seeing, Style},
    figures,
    widgets::slider,
    workspace::Workspace,
};

/// Whether styles are kept from afar.
const FROM_AFAR: [(bool, &str); 2] = [(false, "Turn solid"), (true, "Keep the style")];

impl Workspace {
    pub(super) fn net_settings(&self, cx: &mut Context<Self>) -> [Group; 3] {
        let (now, usual) = (self.settings.seeing, Seeing::default());
        let style = self.tile_row(
            ("netStyle", "Style"),
            &Style::ALL,
            figures::net_style,
            Of {
                now: now.net_style,
                usual: usual.net_style,
                set: |this, style, cx| this.see(cx, |seeing| seeing.net_style = style),
            },
            cx,
        );
        let afar = self.seg_row(
            ("netFar", "When zoomed out"),
            &FROM_AFAR,
            Of {
                now: now.keeps_style,
                usual: usual.keeps_style,
                set: |this, keeps, cx| this.see(cx, |seeing| seeing.keeps_style = keeps),
            },
            cx,
        );
        let traces = self.switch_row(
            "Outline the whole net under the pointer",
            Of {
                now: now.traces_nets,
                usual: usual.traces_nets,
                set: |this, traces, cx| this.see(cx, |seeing| seeing.traces_nets = traces),
            },
            cx,
        );
        let rest = self.seg_row(
            ("netRest", "Beside a selected net"),
            &RESTS,
            Of {
                now: now.grey_rest,
                usual: usual.grey_rest,
                set: |this, grey, cx| this.see(cx, |seeing| seeing.grey_rest = grey),
            },
            cx,
        );
        let strength = slider(
            "rest",
            "Dimming of the rest",
            now.rest,
            true,
            &self.theme,
            cx,
            |this, v, _, cx| {
                this.see(cx, |seeing| seeing.rest = v);
            },
        );
        let strength = Row::new("Dimming of the rest", sliding(strength)).reset(
            now.rest != usual.rest,
            cx.listener(move |this, _, _, cx| this.see(cx, |seeing| seeing.rest = usual.rest)),
        );
        let inks = self.inks();
        let mut chosen = vec![rest.found_by("mask highlight"), strength.found_by("mask fade opacity")];
        chosen.push(traces.found_by("highlight hover trace"));
        [
            Group::new("Net colour style", vec![style.found_by("pattern")]),
            Group::new("Net colours from afar", vec![afar.found_by("far net colour style")])
                .drawn(figures::from_afar(&inks, now.keeps_style)),
            Group::new("Selected net", chosen).drawn(figures::selected_net(
                &inks,
                now.grey_rest,
                1. - now.rest_drawn().by,
                now.traces_nets,
            )),
        ]
    }
}
