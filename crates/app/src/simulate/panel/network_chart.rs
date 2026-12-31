//! A chart of the impedance a load sees against frequency, both on log scales, with the target, the band where it is
//! exceeded, and the figures under the pointer.

use std::{cell::Cell, rc::Rc};

use ecad_sim::decoupling::{Curve, HIGHEST, LOWEST};
use gpui::{
    AnyElement, App, Bounds, Context, Hsla, InteractiveElement, IntoElement, MouseMoveEvent, ParentElement,
    PathBuilder, Pixels, Styled, Window, canvas, div, fill, point, prelude::*, px, size,
};

use crate::{
    simulate::network::{hertz_text, ohms_text},
    theme::Theme,
    widgets::{dot, line, write_from},
    workspace::Workspace,
};

/// Room for the figures at the left and below, in interface pixels.
const LEFT: f32 = 44.;
const BELOW: f32 = 18.;
const ABOVE: f32 = 30.;
const RIGHT: f32 = 10.;
const HIGH: f32 = 180.;

/// What the chart shows.
pub(super) struct Chart {
    pub curve: Curve,
    pub target: Option<f64>,
    /// Above this the target isn't held to, and above `trusted_below` nothing is worked out.
    pub up_to: f64,
    pub trusted_below: Option<f64>,
    /// The name of the branch that carries most at each frequency.
    pub names: Vec<String>,
    pub hover: Option<f64>,
}

impl Workspace {
    pub(super) fn network_chart(&self, chart: Chart, cx: &mut Context<Self>) -> AnyElement {
        if chart.curve.hertz.len() < 2 {
            return div().into_any_element();
        }
        let theme = self.theme.clone();
        let place = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let seen = place.clone();
        div()
            .id("network chart")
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
                let share = ((f32::from(e.position.x - b.left()) - LEFT) / room.max(1.)).clamp(0., 1.);
                this.simulation.network.hover = Some(LOWEST * (HIGHEST / LOWEST).powf(f64::from(share)));
                cx.notify();
            }))
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                if !over {
                    this.simulation.network.hover = None;
                    cx.notify();
                }
            }))
            .into_any_element()
    }
}

impl Chart {
    /// The lowest and highest impedance on show, a whole decade each way.
    fn heights(&self) -> [f64; 2] {
        let all = self.curve.ohms.iter().copied().chain(self.target);
        let [low, high] = all.fold([f64::MAX, f64::MIN], |[a, b], z| [a.min(z), b.max(z)]);
        [
            10f64.powf(low.max(1e-6).log10().floor()),
            10f64.powf(high.max(1e-6).log10().ceil()),
        ]
    }

    fn draw(&self, b: Bounds<Pixels>, theme: &Theme, window: &mut Window, cx: &mut App) {
        let [low, high] = self.heights();
        let room = [
            f32::from(b.size.width) - LEFT - RIGHT,
            f32::from(b.size.height) - ABOVE - BELOW,
        ];
        let across = |f: f64| LEFT + ((f / LOWEST).log10() / (HIGHEST / LOWEST).log10()) as f32 * room[0];
        let at = |(f, z): (f64, f64)| {
            let y = ABOVE + (1. - ((z / low).log10() / (high / low).log10()) as f32) * room[1];
            b.origin + point(px(across(f)), px(y))
        };
        self.bands(&at, [low, high], theme, window);
        self.grid(&at, [low, high], theme, window, cx);
        if let Some(target) = self.target {
            let mut path = PathBuilder::stroke(px(1.2)).dash_array(&[px(4.), px(3.)]);
            path.add_polygon(&[at((LOWEST, target)), at((self.up_to.min(HIGHEST), target))], false);
            if let Ok(path) = path.build() {
                window.paint_path(path, theme.err);
            }
            let label = at((LOWEST, target)) + point(px(4.), px(-9.));
            write_from(
                &format!("Target {}", ohms_text(target)),
                label,
                false,
                11.,
                theme.err,
                window,
                cx,
            );
        }
        let points: Vec<_> = self
            .curve
            .hertz
            .iter()
            .zip(&self.curve.ohms)
            .map(|(f, z)| at((*f, *z)))
            .collect();
        line(&points, 2., theme.act, window);
        if let Some(hertz) = self.hover {
            self.read_off(hertz, &at, [low, high], theme, window, cx);
        }
    }

    /// Where the target is exceeded, and where nothing is judged or worked out.
    fn bands(
        &self,
        at: &impl Fn((f64, f64)) -> gpui::Point<Pixels>,
        [low, high]: [f64; 2],
        theme: &Theme,
        window: &mut Window,
    ) {
        let shade = |from: f64, to: f64, ink: Hsla, window: &mut Window| {
            let (a, b) = (at((from, high)), at((to.min(HIGHEST), low)));
            window.paint_quad(fill(Bounds::from_corners(a, b), ink));
        };
        if let Some(target) = self.target {
            let over = self.curve.hertz.windows(2).zip(self.curve.ohms.windows(2));
            for (f, _) in over.filter(|(f, z)| z[0] > target && f[0] < self.up_to) {
                shade(f[0], f[1].min(self.up_to), Hsla { a: 0.16, ..theme.err }, window);
            }
        }
        let quiet = Hsla { a: 0.14, ..theme.ink3 };
        let unjudged = self.up_to.min(self.trusted_below.unwrap_or(HIGHEST));
        if unjudged < HIGHEST {
            shade(unjudged, HIGHEST, quiet, window);
        }
    }

    fn grid(
        &self,
        at: &impl Fn((f64, f64)) -> gpui::Point<Pixels>,
        [low, high]: [f64; 2],
        theme: &Theme,
        window: &mut Window,
        cx: &mut App,
    ) {
        let mut z = low;
        while z <= high * 1.0001 {
            line(&[at((LOWEST, z)), at((HIGHEST, z))], 1., theme.line, window);
            let label = at((LOWEST, z)) - point(px(5.), px(0.));
            write_from(&ohms_text(z), label, true, 10.5, theme.ink3, window, cx);
            z *= 10.;
        }
        let below = at((LOWEST, low)).y + px(BELOW / 2. + 6.);
        let mut f = LOWEST;
        let mut decade = 0;
        while f <= HIGHEST * 1.0001 {
            line(&[at((f, low)), at((f, high))], 1., theme.line, window);
            // Every other decade, so that the figures have room at the panel's narrowest.
            if decade % 2 == 0 {
                let x = at((f, low)).x;
                let x = if decade == 0 { x + px(16.) } else { x };
                crate::widgets::write(&hertz_text(f), point(x, below), 10.5, theme.ink3, window, cx);
            }
            f *= 10.;
            decade += 1;
        }
    }

    /// The impedance under the pointer, and what carries most there.
    fn read_off(
        &self,
        hertz: f64,
        at: &impl Fn((f64, f64)) -> gpui::Point<Pixels>,
        [low, high]: [f64; 2],
        theme: &Theme,
        window: &mut Window,
        cx: &mut App,
    ) {
        let curve = &self.curve;
        let Some(n) = curve.hertz.iter().position(|f| *f >= hertz) else {
            return;
        };
        let z = curve.ohms[n];
        line(
            &[at((curve.hertz[n], low)), at((curve.hertz[n], high))],
            1.,
            theme.ink3,
            window,
        );
        dot(at((curve.hertz[n], z)), theme.ink, theme.ground, window);
        let most = (0..curve.shares.len()).max_by(|a, b| curve.shares[*a][n].total_cmp(&curve.shares[*b][n]));
        let busiest = most.and_then(|i| Some(format!(", {} {:.0} %", self.names.get(i)?, curve.shares[i][n] * 100.)));
        let text = format!(
            "{}, {}{}",
            hertz_text(curve.hertz[n]),
            ohms_text(z),
            busiest.unwrap_or_default()
        );
        // Beside the pointer, kept inside the chart so that it is never cut off at the panel's edge.
        let wide = px(text.chars().count() as f32 * 6.4 + 8.);
        let [left, right] = [LOWEST, HIGHEST].map(|f| at((f, high)).x);
        let pointer = at((curve.hertz[n], z)).x;
        let wanted = if pointer + px(6.) + wide <= right {
            pointer + px(6.)
        } else {
            pointer - px(6.) - wide
        };
        let x = wanted.min(right - wide).max(left - px(40.));
        let plate = point(x, at((curve.hertz[n], high)).y - px(26.));
        window.paint_quad(fill(Bounds::new(plate, size(wide, px(16.))), theme.ground).corner_radii(px(4.)));
        write_from(&text, plate + point(px(4.), px(8.)), false, 11.5, theme.ink, window, cx);
    }
}
