//! The chart of the signals plotted: against time, frequency on a log scale, or a swept source.
//! AC has two, gain in dB and phase in degrees. A press or a drag puts the cursor, which the panel
//! reads out below. The emissions of a board are drawn on it too.

use std::{cell::Cell, rc::Rc, sync::Arc};

use ecad_spice::runs::value_at;
use gpui::{
    AnyElement, App, Bounds, Context, Hsla, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, ParentElement, Pixels, Point, Styled, Window, canvas, div, point, px,
};

use super::axes::{decades, round, ticks};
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
pub(crate) struct Plot {
    pub log: bool,
    pub x_unit: &'static str,
    pub y_unit: &'static str,
    pub traces: Vec<Trace>,
    /// Where the cursor is, from 0 at the left to 1.
    pub cursor: Option<f64>,
    /// Said after the names in the legend, such as which step of a sweep is which.
    pub note: Option<String>,
}

/// One trace, on its own scale, as the time steps of runs differ.
pub(crate) struct Trace {
    pub name: String,
    pub colour: Hsla,
    pub x: Arc<Vec<f64>>,
    pub values: Vec<f64>,
    /// How wide it is drawn, in interface pixels.
    pub wide: f32,
    /// It is read out at the cursor; the runs of Monte Carlo aren't.
    pub read: bool,
    /// Its name in the legend, if it has one there; a sweep names only its last step.
    pub legend: Option<String>,
}

impl Workspace {
    /// A chart, which takes the cursor where it is pressed or dragged to and keeps it in `cursor`.
    pub(crate) fn plot_view(
        &self,
        (name, id): (&'static str, usize),
        plot: Plot,
        cursor: fn(&mut Self) -> &mut Option<f64>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = self.theme.clone();
        let place = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let (seen, pressed, dragged) = (place.clone(), place.clone(), place);
        let at = |b: Bounds<Pixels>, x: Pixels| {
            let room = f32::from(b.size.width) - LEFT - RIGHT;
            f64::from(((f32::from(x - b.left()) - LEFT) / room.max(1.)).clamp(0., 1.))
        };
        div()
            .id((name, id))
            .debug_selector(move || format!("{name} {id}"))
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
                    *cursor(this) = Some(at(pressed.get(), e.position.x));
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| {
                if e.pressed_button == Some(MouseButton::Left) {
                    *cursor(this) = Some(at(dragged.get(), e.position.x));
                    cx.notify();
                }
            }))
            .into_any_element()
    }

    /// Which trace is which on all the charts, each name once in its own colour. It wraps, as names can be long.
    pub(crate) fn plot_legend(&self, plots: &[Plot]) -> AnyElement {
        let theme = &self.theme;
        let mut named: Vec<(String, Hsla)> = vec![];
        for trace in plots.iter().flat_map(|p| &p.traces) {
            if let Some(name) = &trace.legend
                && !named.iter().any(|(seen, _)| seen == name)
            {
                named.push((name.clone(), trace.colour));
            }
        }
        let names = named.into_iter().map(|(name, colour)| {
            let swatch = div().w(px(12.)).h(px(2.)).bg(colour);
            div()
                .flex()
                .items_center()
                .gap(px(5.))
                .child(swatch)
                .child(name)
                .into_any_element()
        });
        let note = plots
            .first()
            .and_then(|p| p.note.clone())
            .map(|note| div().text_color(theme.ink3).child(note).into_any_element());
        div()
            .flex()
            .flex_wrap()
            .gap_x(px(12.))
            .gap_y(px(2.))
            .text_size(px(11.))
            .text_color(theme.ink2)
            .children(names)
            .children(note)
            .into_any_element()
    }

    /// The colours of traces, one after the other.
    pub(crate) fn trace_palette(&self) -> [Hsla; 5] {
        let t = &self.theme;
        [t.link, t.warn, t.ok, t.err, t.ink2]
    }
}

impl Plot {
    /// Where the cursor stands along the bottom, and the name and value there of each trace read.
    pub(crate) fn read(&self, cursor: f64) -> (f64, Vec<(String, f64)>) {
        let [first, last] = self.span();
        let x = if self.log {
            10f64.powf(first.log10() + cursor * (last.log10() - first.log10()))
        } else {
            first + cursor * (last - first)
        };
        let read = self.traces.iter().filter(|t| t.read);
        (
            x,
            read.map(|t| (t.name.clone(), value_at(&t.x, &t.values, x))).collect(),
        )
    }

    /// The first and last of any trace along the bottom.
    fn span(&self) -> [f64; 2] {
        let ends = self.traces.iter().filter_map(|t| Some([*t.x.first()?, *t.x.last()?]));
        let [low, high] = ends.fold([f64::MAX, f64::MIN], |[a, b], [first, last]| {
            [a.min(first), b.max(last)]
        });
        match low < high {
            true => [low, high],
            false => [low, low + 1.],
        }
    }

    /// The lowest and highest value of any trace, a little apart when they are one.
    fn range(&self) -> [f64; 2] {
        let all = self
            .traces
            .iter()
            .flat_map(|t| t.values.iter().copied())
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
                // One at the right edge is written back from it, as it would leave the chart.
                let is_last = b.right() - place.x < px(30.);
                let from = place.x + px(if is_last { RIGHT } else { -3. });
                write_from(
                    &round(x, self.x_unit),
                    point(from, below),
                    is_last,
                    11.,
                    theme.ink3,
                    window,
                    cx,
                );
                written = place.x;
            }
        }
        for trace in &self.traces {
            let points: Vec<_> = trace
                .x
                .iter()
                .zip(&trace.values)
                .filter(|(_, v)| v.is_finite())
                .map(|(x, y)| at(*x, *y))
                .collect();
            line(&points, trace.wide, trace.colour, window);
        }
        if let Some(cursor) = self.cursor {
            let x = self.read(cursor).0;
            line(&[at(x, low), at(x, high)], 1.2, theme.ink, window);
        }
    }
}
