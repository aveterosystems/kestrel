//! The bar over the board that says what the colours mean.

use gpui::{Div, ParentElement, Styled, canvas, div, fill, point, prelude::*, px, size};

use crate::{
    simulate::{
        ResultKind,
        figures::show,
        picture::{Scale, ShownResult},
    },
    workspace::Workspace,
};

impl Workspace {
    /// What the colours and the lines over them mean, over a corner of the board.
    pub(crate) fn results_scale(&self) -> Option<Div> {
        let bar = self.simulation.shown.as_ref().map(|shown| {
            let passing = self.simulation.lines.passing.as_ref().and_then(|p| p.shown());
            let field = shown.what == ResultKind::Signals && passing.is_some();
            let say = |v: f64| {
                if field {
                    if v == 0. { "0 %".into() } else { format!("{v:+.1} %") }
                } else {
                    show(shown.what, v)
                }
            };
            colours(shown, say)
        });
        let legend = self.marks_legend();
        if bar.is_none() && legend.is_empty() {
            return None;
        }
        let theme = &self.theme;
        Some(
            div()
                .absolute()
                // The key of a drawing keeps to its lower left corner, out of the way of its bar.
                .left(px(12.))
                .bottom(px(12.))
                .flex()
                .flex_col()
                .gap(px(6.))
                .px(px(11.))
                .py(px(10.))
                .rounded(px(12.))
                .bg(theme.float.opacity(0.88))
                .shadow(theme.edge())
                .text_size(px(12.))
                .text_color(theme.ink2)
                .children(bar.map(|b| b.py(px(6.))))
                .when(!legend.is_empty(), |s| s.children(legend)),
        )
    }
}

/// The colours from the highest at the top to the lowest, with figures beside them.
fn colours(shown: &ShownResult, say: impl Fn(f64) -> String) -> Div {
    let Scale {
        lo,
        top,
        lowest,
        highest,
        colours,
        ..
    } = shown.scale;
    let steps = (0..5).rev().map(|k| {
        let v = lo + (top - lo) * f64::from(k) / 4.;
        let more = match k {
            4 if highest > top * 1.001 => "≥ ",
            0 if lowest < lo - lo.abs() * 0.001 => "≤ ",
            _ => "",
        };
        div().child(format!("{more}{}", say(v)))
    });
    let colour = |c: [f32; 4]| {
        gpui::Hsla::from(gpui::Rgba {
            r: c[0],
            g: c[1],
            b: c[2],
            a: c[3],
        })
    };
    let bar = canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            // One line a pixel, so the colours are mixed just as they are on the board.
            let count = f32::from(b.size.height).round().max(1.) as usize;
            for i in 0..count {
                let k = 4. * (1. - (i as f32 + 0.5) / count as f32);
                let first = (k as usize).min(3);
                let part = k - first as f32;
                // As on the board, a colour that fades away keeps its own hue.
                let ends = [colours[first], colours[first + 1]].map(|[r, g, b, a]| [r * a, g * a, b * a, a]);
                let mut mixed = [0, 1, 2, 3].map(|c| ends[0][c] + (ends[1][c] - ends[0][c]) * part);
                (0..3).for_each(|c| mixed[c] /= mixed[3].max(1e-4));
                let line = gpui::Bounds::new(b.origin + point(px(0.), px(i as f32)), size(b.size.width, px(1.)));
                window.paint_quad(fill(line, colour(mixed)));
            }
        },
    );
    div().flex().gap(px(8.)).child(bar.w(px(8.)).h(px(150.))).child(
        div()
            .flex()
            .flex_col()
            .justify_between()
            .my(px(-8.))
            .line_height(px(16.))
            .children(steps),
    )
}
