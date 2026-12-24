//! "What width gives this impedance?", in the panel.

use ecad_model::to_mm;
use ecad_sim::impedance::Arrangement;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    overlays::{MenuLine, OverlayContent},
    panels::properties::rows::{pairs, row},
    simulate::{
        Figure,
        panel::{remark, signals::plain},
        signals::{Question, Signal, Worked, ohms},
    },
    widgets::{Seg, choice, chooser, opens, seg},
    workspace::Workspace,
};

impl Workspace {
    pub(super) fn width_section(&mut self, signal: Signal, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme.clone();
        let Some(asked) = self.width_question() else {
            return div().into_any_element();
        };
        let kinds = seg(
            "paired",
            Seg::Wide,
            ["Single track", "Pair"].map(choice).into(),
            Some(usize::from(asked.paired)),
            &theme,
            cx,
            |this, i, _, cx| {
                this.simulation.lines.calculator.paired = Some(i == 1);
                this.simulation.fields.retain(|f, _| !matches!(f, Figure::WidthOhms(_)));
                this.ask_for_width(cx);
                cx.notify();
            },
        );
        let start = plain(asked.ohms);
        let label = "Impedance to find a width for, in ohms";
        let ohms = self.figure_field(Figure::WidthOhms(signal.net), label, |_| start, window, cx);
        let mut rows = vec![
            (
                "Layer".into(),
                div().flex().child(self.width_layer(&asked, cx)).into_any_element(),
            ),
            ("Wanted, Ω".into(), ohms.w(px(76.)).into_any_element()),
        ];
        if asked.paired {
            let unit = self.unit();
            let label = format!("Gap to keep, in {}. Blank for the smallest", unit.name());
            let gap = self.figure_field(Figure::WidthGap(signal.net), label, |_| String::new(), window, cx);
            rows.push((
                format!("Gap, {}", unit.name()).into(),
                gap.w(px(76.)).into_any_element(),
            ));
        }
        let mut body = vec![kinds.mb(px(8.)).into_any_element(), pairs(&theme, rows)];
        body.extend(self.width_answer(&asked, window, cx));
        let name = "Find a width";
        let note = if self.simulation.lines.calculator.is_working() {
            "Working…"
        } else {
            ""
        };
        self.section(name, note, body, window, cx)
    }

    fn width_answer(&self, asked: &Question, _: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(worked) = &self.simulation.lines.calculator.worked else {
            return vec![];
        };
        let theme = &self.theme;
        let unit = self.unit();
        // An answer to the question before stays until the next one is there, but is not to be read as this one's.
        let stale = worked.question != *asked;
        let mut out = vec![];
        match &worked.found {
            Ok(found) => {
                let mut rows = vec![row("Width", unit.full(found.line.width as f64, 3))];
                if let Arrangement::Pair { gap } = found.line.arrangement {
                    rows.push(row("Gap", unit.full(gap as f64, 3)));
                }
                rows.push(row("Gives", format!("{:.1} Ω", found.answer.main().impedance)));
                out.push(pairs(theme, rows));
            }
            Err(why) => out.push(div().text_color(theme.err).child(why.text.clone()).into_any_element()),
        }
        out.push(self.width_chart(worked, cx));
        let planes: Vec<&str> = worked
            .question
            .planes
            .iter()
            .map(|l| self.design.layer_name(*l))
            .collect();
        let over = match planes.as_slice() {
            [] => "without a plane".to_owned(),
            names => format!("with an unbroken plane on {}", names.join(" and ")),
        };
        out.push(remark(
            format!(
                "For an even line {over} and no copper beside it.{}",
                if asked.paired && asked.gap.is_none() {
                    " The pair is as tight as the rules allow, unless you give a gap."
                } else {
                    ""
                }
            ),
            theme,
        ));
        vec![div().when(stale, |s| s.opacity(0.45)).children(out).into_any_element()]
    }

    fn width_layer(&self, asked: &Question, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let now = asked.layer;
        let name = self.design.layer_name(now).to_owned();
        opens(
            chooser("width layer", "Layer", name, &self.theme).h(px(21.)),
            cx,
            move |this, at, window, cx| {
                let list = this.design.facts.copper.iter().map(|&layer| {
                    let line = MenuLine::new(this.design.layer_name(layer).to_owned(), move |this, _, cx| {
                        this.simulation.lines.calculator.layer = Some(layer);
                        this.ask_for_width(cx);
                        cx.notify();
                    });
                    Some(line.on(layer == now))
                });
                let list = list.collect();
                this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
            },
        )
    }

    /// The line as it is now, if it can be held against what was worked out.
    pub(super) fn width_now(&self, worked: &Worked) -> Option<(f64, f64)> {
        let lines = &self.simulation.lines;
        let (piece, chosen) = (lines.look.as_ref()?.piece, lines.chosen?);
        let same = piece.layer == worked.question.layer && worked.question.paired == chosen.partner.is_some();
        let z = ohms(&piece, chosen.partner.is_some()).filter(|_| same)?;
        Some((to_mm(piece.width), z))
    }
}
