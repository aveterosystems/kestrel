//! The chart of the signals plotted: against time, frequency on a log scale, or a swept source.
//! AC has two, gain in dB and phase in degrees. A press or a drag puts the cursor, which the panel
//! reads out below.

use std::{cell::Cell, rc::Rc};

use ecad_spice::{Analysis, Scale, engineering};
use gpui::{
    AnyElement, App, Bounds, Context, Hsla, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, ParentElement, Pixels, Point, Styled, Window, canvas, div, point, px,
};

use super::Ran;
use crate::{
    theme::Theme,
    widgets::{line, write_from},
    workspace::Workspace,
};

/// Room for the figures at the left, above and below, in interface pixels.
const LEFT: f32 = 50.;
const RIGHT: f32 = 12.;
const ABOVE: f32 = 10.;
const BELOW: f32 = 20.;
const HIGH: f32 = 160.;

/// One chart: what is along the bottom, and each trace up the side in one unit.
pub(super) struct Plot {
    pub x: Vec<f64>,
    pub log: bool,
    pub x_unit: &'static str,
    pub y_unit: &'static str,
    /// Each trace's name, colour and values.
    pub traces: Vec<(String, Hsla, Vec<f64>)>,
    /// Where the cursor is, from 0 at the left to 1.
    pub cursor: Option<f64>,
}

impl Workspace {
    /// The charts of what was found, with the signals plotted. None for an operating point.
    pub(super) fn circuit_plots(&self, ran: &Ran) -> Vec<Plot> {
        let x = ran.results.scale.values.clone();
        if x.len() < 2 {
            return vec![];
        }
        let colours = self.trace_palette();
        let plotted = &self.circuit.plotted[ran.analysis.index()];
        let chosen = ran.signals.iter().enumerate().filter(|(_, s)| plotted.contains(s));
        let chosen: Vec<(usize, &String, Hsla)> = chosen
            .enumerate()
            .map(|(n, (at, s))| (at, s, colours[n % colours.len()]))
            .collect();
        let plot = |y_unit, traces| Plot {
            x: x.clone(),
            log: matches!(ran.analysis.scale(), Some(Scale::Decade | Scale::Octave)),
            x_unit: x_unit(&ran.analysis),
            y_unit,
            traces,
            cursor: self.circuit.cursor,
        };
        let vector = |at: usize| &ran.results.vectors[at];
        if matches!(ran.analysis, Analysis::Ac { .. }) {
            let of = |each: fn(&ecad_spice::Vector, usize) -> f64| {
                let traces = chosen.iter().map(|&(at, name, colour)| {
                    (
                        name.clone(),
                        colour,
                        (0..x.len()).map(|i| each(vector(at), i)).collect(),
                    )
                });
                traces.collect()
            };
            let mut phases: Vec<(String, Hsla, Vec<f64>)> = of(ecad_spice::Vector::phase);
            phases.iter_mut().for_each(|trace| unwrap(&mut trace.2));
            return vec![plot("dB", of(ecad_spice::Vector::decibels)), plot("°", phases)];
        }
        let traces = |current: bool| -> Vec<_> {
            let kind = chosen
                .iter()
                .filter(|(at, ..)| vector(*at).unit.starts_with("current") == current);
            kind.map(|&(at, name, colour)| (name.clone(), colour, vector(at).values.clone()))
                .collect()
        };
        // Noise is a density: ngspice's `voltage-density` or `current-density`.
        let units = match ran.analysis {
            Analysis::Noise { .. } => ["V/√Hz", "A/√Hz"],
            _ => ["V", "A"],
        };
        let both = [(units[0], traces(false)), (units[1], traces(true))];
        both.into_iter()
            .filter(|(_, t)| !t.is_empty())
            .map(|(unit, t)| plot(unit, t))
            .collect()
    }

    /// A chart, which takes the cursor where it is pressed or dragged to.
    pub(super) fn plot_view(&self, id: usize, plot: Plot, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme.clone();
        let place = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let (seen, pressed, dragged) = (place.clone(), place.clone(), place);
        let at = |b: Bounds<Pixels>, x: Pixels| {
            let room = f32::from(b.size.width) - LEFT - RIGHT;
            f64::from(((f32::from(x - b.left()) - LEFT) / room.max(1.)).clamp(0., 1.))
        };
        div()
            .id(("circuit plot", id))
            .debug_selector(move || format!("circuit plot {id}"))
            .my(px(6.))
            .h(px(HIGH))
            .rounded(px(10.))
            .bg(theme.ground)
            .child(
                canvas(
                    move |b, _, _| seen.set(b),
                    move |b, (), window, cx| plot.draw(b, &theme, window, cx),
                )
                .size_full(),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    this.circuit.cursor = Some(at(pressed.get(), e.position.x));
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| {
                if e.pressed_button == Some(MouseButton::Left) {
                    this.circuit.cursor = Some(at(dragged.get(), e.position.x));
                    cx.notify();
                }
            }))
            .into_any_element()
    }

    /// Which trace is which, each in its own colour. It wraps, as names can be long.
    pub(super) fn plot_legend(&self, plot: &Plot) -> AnyElement {
        let theme = &self.theme;
        let names = plot.traces.iter().map(|(name, colour, _)| {
            let swatch = div().w(px(12.)).h(px(2.)).bg(*colour);
            div()
                .flex()
                .items_center()
                .gap(px(5.))
                .child(swatch)
                .child(name.clone())
        });
        div()
            .flex()
            .flex_wrap()
            .gap_x(px(12.))
            .gap_y(px(2.))
            .text_size(px(11.))
            .text_color(theme.ink2)
            .children(names)
            .into_any_element()
    }

    /// The colours of traces, one after the other.
    pub(super) fn trace_palette(&self) -> [Hsla; 5] {
        let t = &self.theme;
        [t.link, t.warn, t.ok, t.err, t.ink2]
    }
}

impl Plot {
    /// Where the cursor stands along the bottom, and each trace's value there.
    pub(super) fn read(&self, cursor: f64) -> (f64, Vec<f64>) {
        let [first, last] = self.span();
        let x = if self.log {
            10f64.powf(first.log10() + cursor * (last.log10() - first.log10()))
        } else {
            first + cursor * (last - first)
        };
        (x, self.traces.iter().map(|t| between(&self.x, &t.2, x)).collect())
    }

    fn span(&self) -> [f64; 2] {
        [self.x[0], self.x[self.x.len() - 1]]
    }

    /// The lowest and highest value of any trace, a little apart when they are one.
    fn range(&self) -> [f64; 2] {
        let all = self
            .traces
            .iter()
            .flat_map(|t| t.2.iter().copied())
            .filter(|v| v.is_finite());
        let [low, high] = all.fold([f64::MAX, f64::MIN], |[a, b], v| [a.min(v), b.max(v)]);
        if low > high {
            return [0., 1.];
        }
        let room = ((high - low) * 0.05).max(high.abs().max(1e-12) * 1e-3);
        [low - room, high + room]
    }

    fn draw(&self, b: Bounds<Pixels>, theme: &Theme, window: &mut Window, cx: &mut App) {
        let ([first, last], [low, high]) = (self.span(), self.range());
        let room = [
            f32::from(b.size.width) - LEFT - RIGHT,
            f32::from(b.size.height) - ABOVE - BELOW,
        ];
        let along = |x: f64| {
            if self.log {
                (x.log10() - first.log10()) / (last.log10() - first.log10())
            } else {
                (x - first) / (last - first)
            }
        };
        let at = |x: f64, y: f64| -> Point<Pixels> {
            let across = LEFT + along(x) as f32 * room[0];
            b.origin
                + point(
                    px(across),
                    px(ABOVE + (1. - ((y - low) / (high - low)) as f32) * room[1]),
                )
        };
        for y in ticks(low, high) {
            line(&[at(first, y), at(last, y)], 1., theme.line, window);
            let words = round(y, self.y_unit);
            write_from(
                &words,
                at(first, y) - point(px(6.), px(0.)),
                true,
                11.,
                theme.ink3,
                window,
                cx,
            );
        }
        let below = b.bottom() - px(BELOW / 2.);
        let xs = if self.log {
            decades(first, last)
        } else {
            ticks(first, last)
        };
        let mut written = b.left();
        for x in xs {
            let place = at(x, low);
            line(&[place, at(x, high)], 1., theme.line, window);
            // A figure that would run into the one before it is left out.
            if place.x - written >= px(44.) {
                write_from(
                    &round(x, self.x_unit),
                    point(place.x - px(3.), below),
                    false,
                    11.,
                    theme.ink3,
                    window,
                    cx,
                );
                written = place.x;
            }
        }
        for (_, colour, values) in &self.traces {
            let points: Vec<_> = self
                .x
                .iter()
                .zip(values)
                .filter(|(_, v)| v.is_finite())
                .map(|(x, y)| at(*x, *y))
                .collect();
            line(&points, 1.6, *colour, window);
        }
        if let Some(cursor) = self.cursor {
            let x = self.read(cursor).0;
            line(&[at(x, low), at(x, high)], 1.2, theme.ink, window);
        }
    }
}

/// A round figure of the scale without its trailing zeros, such as `10 kHz`.
pub(super) fn round(value: f64, unit: &str) -> String {
    let words = engineering(value, unit);
    let Some((figure, rest)) = words.split_once(' ') else {
        return words;
    };
    let figure = if figure.contains('.') {
        figure.trim_end_matches('0').trim_end_matches('.')
    } else {
        figure
    };
    format!("{figure} {rest}")
}

fn x_unit(analysis: &Analysis) -> &'static str {
    match analysis {
        Analysis::Ac { .. } | Analysis::Noise { .. } => "Hz",
        Analysis::DcSweep { source, .. } if source.starts_with(['I', 'i']) => "A",
        Analysis::DcSweep { .. } => "V",
        _ => "s",
    }
}

/// Phases in degrees without the jumps of a whole turn where they pass ±180°.
pub(super) fn unwrap(phases: &mut [f64]) {
    let mut turns = 0.;
    for at in 1..phases.len() {
        let step = phases[at] + turns - phases[at - 1];
        turns -= 360. * (step / 360.).round();
        phases[at] += turns;
    }
}

/// Round figures from `low` to `high`, steps of 1, 2 or 5 that give three to six of them.
pub(super) fn ticks(low: f64, high: f64) -> Vec<f64> {
    let span = high - low;
    if span <= 0. || !span.is_finite() {
        return vec![low];
    }
    let decade = 10f64.powf((span / 4.).log10().floor());
    let step = [1., 2., 5., 10.]
        .map(|by| by * decade)
        .into_iter()
        .find(|step| span / step <= 5.)
        .unwrap_or(10. * decade);
    let first = (low / step).ceil() as i64;
    let last = (high / step).floor() as i64;
    (first..=last)
        .map(|n| n as f64 * step)
        .map(|v| if v.abs() < step * 1e-9 { 0. } else { v })
        .collect()
}

/// The powers of ten from `low` to `high`.
fn decades(low: f64, high: f64) -> Vec<f64> {
    let (first, last) = (low.log10().ceil() as i32, high.log10().floor() as i32);
    (first..=last).map(|power| 10f64.powi(power)).collect()
}

/// The value at `x`, straight between the points on each side of it.
fn between(scale: &[f64], values: &[f64], x: f64) -> f64 {
    if scale.len() < 2 || values.len() < scale.len() {
        return values.first().copied().unwrap_or(f64::NAN);
    }
    let after = scale.partition_point(|s| *s < x).clamp(1, scale.len() - 1);
    let (x0, x1, y0, y1) = (scale[after - 1], scale[after], values[after - 1], values[after]);
    if x1 == x0 {
        y1
    } else {
        y0 + (y1 - y0) * (x - x0) / (x1 - x0)
    }
}
