//! The voltage drop from version to version, oldest at the left.

use ecad_compare::versions::Revision;
use gpui::{App, Bounds, Div, FontWeight, ParentElement, Pixels, Styled, Window, canvas, div, point, px};

use super::look::{CHARTED, Look, lost_on};
use crate::{
    design::names::net_short,
    theme::Theme,
    widgets::{dot, line, write},
    workspace::Workspace,
};

const HIGH: f32 = 72.;
/// Room for half a figure at both ends, and for one above and below.
const BESIDE: f32 = 14.;
const ABOVE: f32 = 18.;

struct Chart {
    /// Where each version is among those shown, from 0, and what it loses in millivolts.
    points: Vec<(usize, f64)>,
    count: usize,
    chosen: usize,
}

impl Workspace {
    /// For the net that loses the most. `None` until two versions are known to lose something on it.
    pub(super) fn drop_chart(&self, list: &[Revision]) -> Option<Div> {
        let shown = &list[..list.len().min(CHARTED)];
        let look = |version: &Revision| self.versions.looks.get(&version.id)?.as_ref().ok();
        let newest = shown.iter().filter_map(look).find(|look| !look.lost.is_empty())?;
        let most = |look: &Look| look.lost.iter().max_by(|a, b| a.1.total_cmp(&b.1)).cloned();
        let (net, _) = most(newest)?;
        let last = shown.len() - 1;
        let one = |(at, version)| Some((last - at, lost_on(&look(version)?.lost, &net)? * 1e3));
        let mut points: Vec<(usize, f64)> = shown.iter().enumerate().filter_map(one).collect();
        points.reverse();
        if points.len() < 2 {
            return None;
        }
        let chart = Chart {
            points,
            count: shown.len(),
            chosen: last.checked_sub(self.chosen_version()).unwrap_or(usize::MAX),
        };
        let theme = self.theme.clone();
        let head = div()
            .flex()
            .justify_between()
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!("Voltage drop, {}", net_short(&net))),
            )
            .child(div().flex_none().text_color(theme.ink3).child("mV"));
        let drawn = canvas(|_, _, _| {}, move |b, (), window, cx| chart.draw(b, &theme, window, cx));
        Some(div().child(head).child(drawn.w_full().h(px(HIGH))).mb(px(10.)))
    }
}

impl Chart {
    fn draw(&self, b: Bounds<Pixels>, theme: &Theme, window: &mut Window, cx: &mut App) {
        let most = self.points.iter().fold(0., |most: f64, p| most.max(p.1)).max(1e-9);
        let (wide, high) = (f32::from(b.size.width), f32::from(b.size.height));
        // The bottom is no drop at all, so that heights compare as the figures do.
        let at = |&(n, lost): &(usize, f64)| {
            let x = BESIDE + n as f32 / (self.count - 1) as f32 * (wide - 2. * BESIDE);
            let y = ABOVE + (1. - (lost / most) as f32) * (high - 2. * ABOVE);
            b.origin + point(px(x), px(y))
        };
        let places: Vec<_> = self.points.iter().map(at).collect();
        line(&places, 1.5, theme.ink3, window);
        for (i, (&(n, lost), &place)) in self.points.iter().zip(&places).enumerate() {
            let is_chosen = n == self.chosen;
            let ink = if is_chosen { theme.act } else { theme.ink3 };
            dot(place, ink, theme.panel, window);
            // On the side the line does not come from.
            let beside = [i.checked_sub(1), Some(i + 1)];
            let beside = beside.into_iter().flatten().filter_map(|k| self.points.get(k));
            let is_low = beside.clone().all(|p| p.1 > lost);
            let label = place + point(px(0.), px(if is_low { 12. } else { -12. }));
            let ink = if is_chosen { theme.ink } else { theme.ink3 };
            write(&format!("{lost:.1}"), label, 11., ink, window, cx);
        }
    }
}
