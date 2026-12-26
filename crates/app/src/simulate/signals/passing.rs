//! The voltage between the planes while the edge of a signal goes past a layer change, played over the board.
//!
//! The engine works the field out once for each frequency in the edge. Every picture is then their sum at one moment.

use std::{sync::Arc, time::Instant};

use ecad_model::Point;
use ecad_render::{Colour, Square, rgb};
use ecad_sim::signals::{Course, Edge, LayerChange, Moving, Review, Unknown};
use gpui::{AppContext, Context, Task};

use crate::{
    drawings::board::Of,
    simulate::{
        ResultKind,
        picture::{Scale, ShownResult},
        signals::{Scope, Signal, Work},
    },
    widgets::ms,
    workspace::{View, Workspace},
};

/// How long it takes to play from the first moment to the last.
pub(in crate::simulate) const SECONDS: f32 = 8.;

/// From the upper plane below the lower one, over no voltage at all, to the upper plane above it.
const AROUND_NONE: [Colour; 5] = [
    see_through(0x2f6fde, 0.95),
    see_through(0x4f8be6, 0.6),
    see_through(0xb0a0a0, 0.),
    see_through(0xe8683e, 0.6),
    see_through(0xd9432b, 0.95),
];

const fn see_through(hex: u32, strength: f32) -> Colour {
    let [r, g, b, _] = rgb(hex);
    [r, g, b, strength]
}

/// The field between two planes, and how it comes and goes.
pub(in crate::simulate) struct Space {
    pub(in crate::simulate) moving: Moving,
    pub(in crate::simulate) course: Course,
}

impl Space {
    fn of(moving: Moving) -> Self {
        let course = moving.course();
        Self { moving, course }
    }
}

/// What is played, and how far it has come.
pub(in crate::simulate) struct Passing {
    /// Which edge goes past where.
    what: (Signal, Point, Edge),
    /// Every space between two planes that it goes through. `None` while they are worked out.
    pub(in crate::simulate) found: Option<Result<Vec<Space>, Unknown>>,
    pub(in crate::simulate) space: usize,
    /// From 0 at the first moment to 1 at the last.
    pub(in crate::simulate) moment: f32,
    playing: Option<Task<()>>,
    work: Option<Work>,
}

impl Passing {
    pub(in crate::simulate) fn is_playing(&self) -> bool {
        self.playing.is_some()
    }

    pub(in crate::simulate) fn shown(&self) -> Option<&Space> {
        self.found.as_ref()?.as_ref().ok()?.get(self.space)
    }

    /// Seconds after the middle of the edge.
    pub(in crate::simulate) fn seconds(&self) -> Option<f64> {
        let [from, to] = self.shown()?.course.span;
        Some(from + (to - from) * f64::from(self.moment))
    }
}

impl Workspace {
    /// The layer change to play: the one the user went to in the list, or the worst one of the signal that is looked at.
    pub(in crate::simulate) fn change_to_play(&self) -> Option<(Signal, &LayerChange)> {
        let lines = &self.simulation.lines;
        let signal = lines.chosen?;
        let mut known = lines.review.of(signal)?.iter().filter(|c| c.lost.is_ok());
        let most = |c: &LayerChange| c.lost.map_or(0., |l| l.most);
        let change = match lines.scope {
            Scope::Board => known.find(|c| Some(c.at) == lines.review.shown),
            Scope::Line => known.max_by(|a, b| most(a).total_cmp(&most(b))),
        };
        Some((signal, change?))
    }

    /// Starts to play, after working it out if that was not done yet, or stops where it is.
    pub(in crate::simulate) fn play_or_pause(&mut self, cx: &mut Context<Self>) {
        match &mut self.simulation.lines.passing {
            Some(passing) if passing.is_playing() => passing.playing = None,
            Some(passing) if passing.shown().is_some() => self.play(cx),
            _ => self.work_out_passing(cx),
        }
        cx.notify();
    }

    fn work_out_passing(&mut self, cx: &mut Context<Self>) {
        let Some((signal, change)) = self.change_to_play() else {
            return;
        };
        let Some(edge) = self.speed_of(signal).and_then(|s| s.edge()) else {
            return;
        };
        let (at, change, design) = (change.at, change.clone(), self.design.clone());
        let work = Work::new(|_| {
            let found: Task<Result<_, Unknown>> = cx.background_spawn(async move {
                let review = Review::new(&design.board).map_err(|_| Unknown::OutOfReach)?;
                Ok(review.moving(&change, edge)?.into_iter().map(Space::of).collect())
            });
            cx.spawn(async move |this, cx| {
                let found = found.await;
                let _ = this.update(cx, |this, cx| this.passing_found(found, cx));
            })
        });
        self.simulation.lines.passing = Some(Passing {
            what: (signal, at, edge),
            found: None,
            space: 0,
            moment: 0.,
            playing: None,
            work: Some(work),
        });
    }

    /// Begins with the space that has the most in it.
    fn passing_found(&mut self, found: Result<Vec<Space>, Unknown>, cx: &mut Context<Self>) {
        let Some(passing) = &mut self.simulation.lines.passing else {
            return;
        };
        let best = found
            .iter()
            .flatten()
            .enumerate()
            .max_by(|(_, a), (_, b)| a.course.most.total_cmp(&b.course.most));
        let best = best.map(|(space, found)| {
            let [from, to] = found.course.span;
            (space, ((found.course.peak - from) / (to - from)) as f32)
        });
        (passing.work, passing.found) = (None, Some(found));
        if let Some((space, fullest)) = best {
            passing.space = space;
            // With reduced motion the fullest picture stands still.
            if cx.reduce_motion() {
                passing.moment = fullest;
            } else {
                self.play(cx);
            }
        }
        self.paint_results(cx);
        cx.notify();
    }

    /// Moves on with the clock, and begins again after the last moment, until it is stopped or nobody looks.
    fn play(&mut self, cx: &mut Context<Self>) {
        let task = cx.spawn(async move |this, cx| {
            let mut last = Instant::now();
            loop {
                cx.background_executor().timer(ms(16)).await;
                let past = last.elapsed().as_secs_f32();
                last = Instant::now();
                let goes_on = this.update(cx, |this, cx| this.move_on(past / SECONDS, cx));
                if !goes_on.unwrap_or(false) {
                    return;
                }
            }
        });
        if let Some(passing) = &mut self.simulation.lines.passing {
            passing.playing = Some(task);
        }
    }

    fn move_on(&mut self, by: f32, cx: &mut Context<Self>) -> bool {
        let is_seen = self.view == View::Simulate && self.result_kind == ResultKind::Signals;
        let Some(passing) = &mut self.simulation.lines.passing else {
            return false;
        };
        if !is_seen {
            // Letting go of the task that runs this is safe, as it ends right after.
            passing.playing = None;
            return false;
        }
        passing.moment = (passing.moment + by).fract();
        self.paint_results(cx);
        cx.notify();
        true
    }

    /// Goes to a moment by hand, which stops the playing.
    pub(in crate::simulate) fn go_to_moment(&mut self, moment: f32, cx: &mut Context<Self>) {
        if let Some(passing) = &mut self.simulation.lines.passing {
            (passing.playing, passing.moment) = (None, moment);
        }
        self.paint_results(cx);
        cx.notify();
    }

    pub(in crate::simulate) fn show_space(&mut self, space: usize, cx: &mut Context<Self>) {
        if let Some(passing) = &mut self.simulation.lines.passing {
            passing.space = space;
        }
        self.paint_results(cx);
        cx.notify();
    }

    /// Takes the field off the board again.
    pub(in crate::simulate) fn close_passing(&mut self, cx: &mut Context<Self>) {
        self.simulation.lines.passing = None;
        self.paint_results(cx);
        cx.notify();
    }

    /// Paints the field at its moment. False if there is none, or if it was about another place or edge.
    pub(super) fn paint_passing(&mut self, cx: &mut Context<Self>) -> bool {
        let now = self.change_to_play().and_then(|(signal, change)| {
            let edge = self.speed_of(signal)?.edge()?;
            Some((signal, change.at, edge))
        });
        let is_seen = self.view == View::Simulate;
        let lines = &mut self.simulation.lines;
        lines.passing = lines.passing.take().filter(|p| is_seen && Some(p.what) == now);
        let passing = lines.passing.as_ref();
        let Some((passing, space)) = passing.and_then(|p| Some((p, p.shown()?))) else {
            return false;
        };
        let Some(seconds) = passing.seconds() else { return false };
        let scene = self.design.scene.clone();
        let what = Arc::new(scene.paint_over(squares(space, seconds), AROUND_NONE));
        let top = f64::from(space.course.most) * 100.;
        let scale = Scale {
            lo: -top,
            top,
            lowest: -top,
            highest: top,
            step: 0.,
            colours: AROUND_NONE,
        };
        // A painting that is still on its way is about something else.
        self.simulation.painting = None;
        self.simulation.shown = Some(ShownResult {
            scale,
            what: ResultKind::Signals,
        });
        self.paint_board(Some(Of { scene, what }), cx);
        true
    }
}

/// How much of the picture fades out towards each side, so that it does not end at a hard line.
const BORDER: f32 = 0.08;

/// One square between the middles of every four cells, from 0 at minus the most volts there are to 1 at the most.
pub(super) fn squares(space: &Space, seconds: f64) -> Vec<Square> {
    let (moving, most) = (&space.moving, space.course.most);
    let weights = moving.weights(seconds);
    let count = moving.cells;
    let volts: Vec<f32> = (0..count * count).map(|cell| moving.volts(cell, &weights)).collect();
    let inside = |i: usize| (i.min(count - 1 - i) as f32 / (count as f32 * BORDER)).min(1.);
    let value = |column: usize, row: usize| {
        0.5 + volts[row * count + column] * inside(column) * inside(row) / most.max(1e-9) / 2.
    };
    let side = moving.side / count as f64;
    let from = [moving.middle.x, moving.middle.y].map(|v| v as f64 - moving.side / 2. + side / 2.);
    let square = |i: usize| {
        let (x, y) = (i % (count - 1), i / (count - 1));
        Square {
            min: [from[0] + x as f64 * side, from[1] + y as f64 * side],
            side,
            values: [value(x, y), value(x + 1, y), value(x, y + 1), value(x + 1, y + 1)],
        }
    };
    (0..(count - 1) * (count - 1)).map(square).collect()
}
