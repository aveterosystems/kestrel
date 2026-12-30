//! The note at the pointer while bends are added: how near the length is to its target, and the shape of the bends.

use gpui::{Div, FontWeight, ParentElement, Styled, div};

use super::tune::Tuning;
use crate::workspace::Workspace;

impl Workspace {
    pub(super) fn tune_lines(&self, tuning: &Tuning) -> Vec<Div> {
        let (now, gauge) = (&tuning.now, &tuning.now.gauge);
        let unit = self.unit();
        let show = |value: f64| match gauge.in_time {
            true => format!("{:.2} ps", value / 1e6),
            false => unit.full(value, 2),
        };
        let mut lines = vec![match gauge.target {
            Some(target) => {
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!("{} of {}", show(gauge.now), show(target.aim)))
            }
            None => div().font_weight(FontWeight::SEMIBOLD).child(show(gauge.now)),
        }];
        let left = gauge.left().unwrap_or(0.0);
        lines.push(match gauge.target {
            None => div().text_color(self.theme.ink2).child("No length rule for this net."),
            _ if gauge.is_met() => div().text_color(self.theme.ok).child("On target"),
            _ if left < 0.0 => self.wrong(format!("{} too long", show(-left))),
            _ => self.wrong(format!("{} left", show(left))),
        });
        let shape = format!(
            "{}, {} high, {} apart",
            bends(now.count),
            unit.full(now.amplitude as f64, 2),
            unit.full(now.spacing as f64, 2)
        );
        lines.push(div().text_color(self.theme.ink2).child(shape));
        lines.extend(self.clash_lines(&now.clashes));
        lines
    }
}

/// How many bends there are, in words.
fn bends(count: usize) -> String {
    match count {
        1 => "1 bend".to_owned(),
        _ => format!("{count} bends"),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn one_bend_is_said_in_the_singular() {
        assert_eq!(super::bends(0), "0 bends");
        assert_eq!(super::bends(1), "1 bend");
        assert_eq!(super::bends(2), "2 bends");
    }
}
