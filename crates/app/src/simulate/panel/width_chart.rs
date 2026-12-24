//! A small chart of impedance against width.

use std::{cell::Cell, rc::Rc};

use ecad_model::to_mm;
use gpui::{
    AnyElement, App, Bounds, Context, Hsla, InteractiveElement, IntoElement, MouseMoveEvent, ParentElement,
    PathBuilder, Pixels, Styled, Window, canvas, div, fill, point, prelude::*, px, size,
};

use crate::{
    settings::Unit,
    simulate::{
        drawn_text::{write, write_from},
        signals::Worked,
    },
    theme::Theme,
    workspace::Workspace,
};

/// Room for the figures at the left and below, in interface pixels.
const LEFT: f32 = 30.;
const BELOW: f32 = 18.;
const ABOVE: f32 = 18.;
const RIGHT: f32 = 12.;
const HIGH: f32 = 134.;

/// What the chart shows. Widths are in millimetres.
struct Chart {
    curve: Vec<(f64, f64)>,
    wanted: f64,
    found: Option<(f64, f64)>,
    now: Option<(f64, f64)>,
    unit: Unit,
    /// Where the pointer is, from 0 at the left to 1.
    hover: Option<f64>,
}

impl Workspace {
    pub(super) fn width_chart(&self, worked: &Worked, cx: &mut Context<Self>) -> AnyElement {
        let curve: Vec<(f64, f64)> = worked.curve.iter().map(|(w, z)| (to_mm(*w), *z)).collect();
        if curve.len() < 2 {
            return div().into_any_element();
        }
        let found = worked.found.as_ref().ok();
        let chart = Chart {
            found: found.map(|f| (to_mm(f.line.width), f.answer.main().impedance)),
            now: self.width_now(worked),
            curve,
            wanted: worked.question.ohms,
            unit: self.unit(),
            hover: self.simulation.lines.calculator.hover,
        };
        let theme = self.theme.clone();
        let place = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let seen = place.clone();
        div()
            .id("width chart")
            .my(px(8.))
            .h(px(HIGH))
            .rounded(px(10.))
            .bg(theme.ground)
            .child(
                canvas(
                    move |b, _, _| seen.set(b),
                    move |b, (), window, cx| chart.draw(b, &theme, window, cx),
                )
                .size_full(),
            )
            .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| {
                let b = place.get();
                let room = f32::from(b.size.width) - LEFT - RIGHT;
                let at = (f32::from(e.position.x - b.left()) - LEFT) / room.max(1.);
                this.simulation.lines.calculator.hover = Some(f64::from(at.clamp(0., 1.)));
                cx.notify();
            }))
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                if !over {
                    this.simulation.lines.calculator.hover = None;
                    cx.notify();
                }
            }))
            .into_any_element()
    }
}

impl Chart {
    /// The lowest and highest of both axes.
    fn range(&self) -> [[f64; 2]; 2] {
        let first = self.curve[0].0;
        let last = self.curve[self.curve.len() - 1].0;
        let points = self.curve.iter().chain(&self.found).chain(&self.now);
        let heights = points.map(|p| p.1).chain([self.wanted]);
        let [low, high] = heights.fold([f64::MAX, f64::MIN], |[a, b], z| [a.min(z), b.max(z)]);
        let now = self.now.map_or(first, |n| n.0);
        [
            [first.min(now), last.max(now)],
            [(low / 10.).floor() * 10., (high / 10.).ceil() * 10.],
        ]
    }

    fn draw(&self, b: Bounds<Pixels>, theme: &Theme, window: &mut Window, cx: &mut App) {
        let [[left, right], [low, high]] = self.range();
        let room = [
            f32::from(b.size.width) - LEFT - RIGHT,
            f32::from(b.size.height) - ABOVE - BELOW,
        ];
        let at = |(w, z): (f64, f64)| {
            let x = LEFT + ((w - left) / (right - left)) as f32 * room[0];
            let y = ABOVE + (1. - ((z - low) / (high - low)) as f32) * room[1];
            b.origin + point(px(x), px(y))
        };
        for z in [low, f64::midpoint(low, high), high] {
            line(&[at((left, z)), at((right, z))], 1., theme.line, window);
            let label = at((left, z)) - point(px(6.), px(0.));
            write_from(&format!("{z:.0}"), label, true, 11., theme.ink3, window, cx);
        }
        let below = b.bottom() - px(BELOW / 2.);
        for (w, back) in [(left, false), (right, true)] {
            let digits = 2;
            let text = self.unit.full(w * 1e6, digits);
            write_from(&text, point(at((w, low)).x, below), back, 11., theme.ink3, window, cx);
        }
        self.wanted_line(&at, [left, right], theme, window, cx);
        let curve: Vec<_> = self.curve.iter().map(|p| at(*p)).collect();
        line(&curve, 2., theme.act, window);
        if let Some(now) = self.now {
            dot(at(now), theme.ink2, theme.ground, window);
            write("Now", at(now) - point(px(0.), px(12.)), 11., theme.ink2, window, cx);
        }
        if let Some(found) = self.found {
            dot(at(found), theme.act, theme.ground, window);
        }
        if let Some(share) = self.hover {
            self.read_off(share, &at, [low, high], theme, window, cx);
        }
    }

    fn wanted_line(
        &self,
        at: &impl Fn((f64, f64)) -> gpui::Point<Pixels>,
        [left, right]: [f64; 2],
        theme: &Theme,
        window: &mut Window,
        cx: &mut App,
    ) {
        let mut path = PathBuilder::stroke(px(1.2)).dash_array(&[px(4.), px(3.)]);
        path.add_polygon(&[at((left, self.wanted)), at((right, self.wanted))], false);
        if let Ok(path) = path.build() {
            window.paint_path(path, theme.ink2);
        }
        let label = at((right, self.wanted)) - point(px(2.), px(9.));
        write_from(
            &format!("{:.0} Ω", self.wanted),
            label,
            true,
            11.,
            theme.ink2,
            window,
            cx,
        );
    }

    /// The figures of the curve under the pointer.
    fn read_off(
        &self,
        share: f64,
        at: &impl Fn((f64, f64)) -> gpui::Point<Pixels>,
        [low, high]: [f64; 2],
        theme: &Theme,
        window: &mut Window,
        cx: &mut App,
    ) {
        let [[left, right], _] = self.range();
        let wide = (left + (right - left) * share).clamp(self.curve[0].0, self.curve[self.curve.len() - 1].0);
        let Some(ends) = self.curve.windows(2).find(|p| wide <= p[1].0) else {
            return;
        };
        let part = (wide - ends[0].0) / (ends[1].0 - ends[0].0);
        let z = ends[0].1 + (ends[1].1 - ends[0].1) * part;
        line(&[at((wide, low)), at((wide, high))], 1., theme.ink3, window);
        dot(at((wide, z)), theme.ink, theme.ground, window);
        let text = format!("{}, {z:.1} Ω", self.unit.full(wide * 1e6, 3));
        // On the side of the pointer that has room.
        let back = share > 0.5;
        let aside = if back { px(-6.) } else { px(6.) };
        let label = point(at((wide, z)).x + aside, at((wide, high)).y - px(8.));
        write_from(&text, label, back, 11.5, theme.ink, window, cx);
    }
}

fn line(points: &[gpui::Point<Pixels>], wide: f32, ink: Hsla, window: &mut Window) {
    let mut path = PathBuilder::stroke(px(wide));
    path.add_polygon(points, false);
    if let Ok(path) = path.build() {
        window.paint_path(path, ink);
    }
}

/// A dot with a ring of the ground round it, so that it stands off the line.
fn dot(at: gpui::Point<Pixels>, ink: Hsla, ground: Hsla, window: &mut Window) {
    for (wide, ink) in [(12., ground), (8., ink)] {
        let dot = Bounds::centered_at(at, size(px(wide), px(wide)));
        window.paint_quad(fill(dot, ink).corner_radii(px(wide / 2.)));
    }
}
