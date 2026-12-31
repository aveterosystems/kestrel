//! What the source of emissions on show makes in the air: its magnetic field near the board, and which way it radiates.

use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    simulate::{
        Figure,
        emissions::{Kind, axis_text, near_text, within, without_floor},
        field_text,
        fields::figure_of,
        hertz_text,
        panel::remark,
    },
    widgets::{
        Seg, choice, link,
        rows::{Rows, pairs, row},
        seg, slide_row, slider, tick,
    },
    workspace::Workspace,
};

/// A field whose two grids differ by less than this, in dB, says so and no more.
const LEAST_ERROR: f64 = 0.1;

impl Workspace {
    pub(super) fn emission_air(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(emitter) = self.simulation.emitters.chosen() else {
            return vec![];
        };
        // Until it is solved there is nothing to say of it.
        let why = match (emitter.kind, emitter.result(), emitter.worst()) {
            (Kind::Cable, ..) => "The current in a cable isn't known, so its field can't be shown.",
            (_, None, _) => return vec![],
            (_, Some(_), None) => "No harmonic of this source is judged, so there's no field to show.",
            _ => {
                return vec![self.near_field_section(window, cx), self.pattern_section(window, cx)];
            }
        };
        let theme = self.theme.clone();
        vec![self.section("Near field", "", vec![remark(why, &theme)], window, cx)]
    }

    fn near_field_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme.clone();
        let air = self.simulation.emitters.air;
        let show = tick("near field", "Show near field", air.near, &theme)
            .on_click(cx.listener(|this, _, _, cx| this.change_air(cx, |air| air.near = !air.near)));
        let mut body = vec![div().flex().child(show).into_any_element()];
        let range = self.simulation.emitters.chosen().and_then(|e| e.heights());
        let Some(range) = range.filter(|_| air.near) else {
            if air.near {
                let words = "The field holds nowhere at this harmonic: the loop is too large for its frequency.";
                body.push(remark(words, &theme));
            }
            return self.section("Near field", "", body, window, cx);
        };
        let side = seg(
            "near field side",
            Seg::Wide,
            vec![choice("Top"), choice("Bottom")],
            Some(usize::from(air.below)),
            &theme,
            cx,
            |this, i, _, cx| this.change_air(cx, |air| air.below = i == 1),
        );
        let height = within(&range, air.height);
        let shown = move |_: &Self| height_text(height);
        let typed = self.figure_field(Figure::FieldHeight, "Height of the field", shown, window, cx);
        let (low, high) = (*range.start(), *range.end());
        let share = ((height - low) / (high - low)) as f32;
        let slide = slider(
            "near field height",
            "Height",
            share,
            true,
            &theme,
            cx,
            move |this, v, _, cx| {
                this.change_air(cx, |air| air.height = low + (high - low) * f64::from(v));
            },
        );
        body.push(div().py(px(6.)).child(side).into_any_element());
        body.push(slide_row("Height", slide).into_any_element());
        let limits = format!("{} to {}", height_text(low), height_text(high));
        let mut facts: Rows = vec![("Height, mm".into(), typed.w(px(76.)).into_any_element())];
        facts.push(row("Range, mm", limits));
        facts.extend(self.near_field_facts(cx));
        body.push(pairs(&theme, facts));
        let around = self
            .simulation
            .emitters
            .chosen()
            .and_then(|e| e.result())
            .map(|r| r.around * 1e3);
        let around = figure_of(around.unwrap_or_default());
        let words = format!(
            "Magnetic field of the loop's own current at the harmonic closest to the limit. Copper more than {around} mm \
             from the loop isn't counted, so on the far side of a plane this is the most it can be."
        );
        body.push(remark(words, &theme));
        self.section("Near field", "", body, window, cx)
    }

    /// The field on show, or nothing while the first is on its way.
    fn near_field_facts(&self, cx: &mut Context<Self>) -> Rows {
        let Some(field) = self.simulation.emitters.field.as_ref() else {
            return vec![];
        };
        let (at, strongest) = field.strongest();
        let (hertz, amps) = field.harmonic();
        let place = format!("{:.1}, {:.1} mm", at.x as f64 * 1e-6, at.y as f64 * 1e-6);
        let go = link("strongest field", place, &self.theme)
            .on_click(cx.listener(move |this, _, _, cx| this.go_to_place(at, None, cx)));
        let error = field.error.abs();
        let error = match error < LEAST_ERROR {
            true => format!("Under {LEAST_ERROR} dB"),
            false => format!("About {error:.1} dB"),
        };
        vec![
            row("Strongest", near_text(strongest)),
            ("At".into(), go.into_any_element()),
            row(
                "Harmonic",
                format!("{}, {} mA", hertz_text(hertz), figure_of(amps * 1e3)),
            ),
            row("Grid error", error),
            row("Time", format!("{:.0} ms", field.seconds * 1e3)),
        ]
    }

    fn pattern_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme.clone();
        let is_on = self.simulation.emitters.air.pattern;
        let show = tick("radiation pattern", "Show in 3D", is_on, &theme)
            .on_click(cx.listener(|this, _, _, cx| this.change_air(cx, |air| air.pattern = !air.pattern)));
        let mut body = vec![div().flex().child(show).into_any_element()];
        let emitters = &self.simulation.emitters;
        let known = emitters.chosen().and_then(|e| Some((e.pattern()?, e.worst()?)));
        if let Some((pattern, worst)) = known {
            let metres = self.simulation.setup.emissions.metres;
            let mut facts = vec![
                row("Strongest", format!("{} at {metres} m", field_text(worst.field))),
                row("Without floor", field_text(without_floor(worst.field))),
            ];
            facts.push(row("Axis", axis_text(&pattern)));
            body.push(pairs(&theme, facts));
            let words = "Nothing goes along the axis, and the most goes square to it. The size of the doughnut has no \
                         scale. As in the spectrum, the floor of the test site doubles the field.";
            body.push(remark(words, &theme));
        }
        self.section("Radiation pattern", "", body, window, cx)
    }
}

/// Millimetres to a hundredth, without needless noughts.
fn height_text(metres: f64) -> String {
    ((metres * 1e5).round() / 100.).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heights_are_short() {
        assert_eq!(height_text(5e-3), "5");
        assert_eq!(height_text(0.012_345), "12.35");
    }
}
