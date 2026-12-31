//! An edge on its way down the chosen line: worked out away from the interface thread, and played over the board.

use std::{
    sync::{Arc, atomic::AtomicBool},
    time::Instant,
};

use ecad_model::{Board, NetId};
use ecad_sim::{
    ibis::{OWN_WITHIN, off_own_waveforms},
    signals::{
        Edge, Reading, Verdict,
        route::{NoRoute, Played, Route, Wiring, verdicts},
    },
};
use gpui::{AppContext, Context, Task};

use crate::{
    simulate::{
        ResultKind,
        signals::{Scope, Work, voltage::Copper},
    },
    widgets::ms,
    workspace::{View, Workspace},
};

/// How long it takes to play from the first moment to the last.
pub(in crate::simulate) const SECONDS: f32 = 8.;

/// How many times the longest way to a pin is on show, with the rise time.
const CROSSINGS: f64 = 8.;

/// An edge that was worked out to its end.
pub(in crate::simulate) struct Course {
    pub wiring: Wiring,
    pub route: Arc<Route>,
    pub played: Played,
    pub copper: Copper,
    /// With IBIS models: what the edge did at each receiver with one, against its thresholds.
    pub verdicts: Vec<(usize, Verdict)>,
    /// The edge it was sent with: the driver's own with an IBIS model, else the one of the speed.
    pub edge: Edge,
}

/// How far the model that drives is from its own waveforms, as a share of their swing, if that is too far.
fn contradicts(wiring: &Wiring) -> Option<f64> {
    let buffers = wiring.buffers.as_ref()?;
    let driver = buffers.pins.iter().find(|b| b.pin == wiring.driver)?;
    off_own_waveforms(&driver.model, buffers.corner, buffers.is_rising).filter(|off| *off > OWN_WITHIN)
}

impl Course {
    fn new(wiring: Wiring, route: Arc<Route>, board: &Board, net: NetId, stop: &AtomicBool) -> Result<Self, NoRoute> {
        let played = route.play(&wiring, stop)?;
        Ok(Self {
            copper: Copper::new(board, net, &route, &played),
            verdicts: verdicts(&played, &wiring),
            edge: route.edge(&wiring),
            wiring,
            route,
            played,
        })
    }

    /// The first moment and the last one on show, in seconds after the middle of the driver's edge. A line without loss
    /// rings on for a long time, so it ends soon after every pin has settled, and at the latest after a few crossings.
    /// The way there would be over in a blink otherwise.
    pub(in crate::simulate) fn span(&self) -> [f64; 2] {
        let moments = [0, self.played.moments().saturating_sub(1)];
        let [first, last] = moments.map(|moment| self.played.seconds(moment as f64));
        let rise = self.wiring.edge.long_rise();
        let longest = |of: fn(Reading) -> f64| self.receivers().map(|(_, reading)| of(reading)).fold(0., f64::max);
        let crossing = longest(|reading| reading.delay.unwrap_or(0.)) + rise;
        let end = match self.played.is_quiet() {
            true => self.settled() * 1.5 + 2. * rise,
            false => last,
        };
        [first, last.min(end).min(CROSSINGS * crossing)]
    }

    /// When the last receiver has settled.
    pub(in crate::simulate) fn settled(&self) -> f64 {
        self.receivers().map(|(_, reading)| reading.settled).fold(0., f64::max)
    }

    /// The picture before a moment, and how far it is from there to the next one.
    pub(super) fn picture_at(&self, seconds: f64) -> (usize, f32) {
        let [first, second] = [0., 1.].map(|moment| self.played.seconds(moment));
        let last = self.played.moments().saturating_sub(1);
        let at = ((seconds - first) / (second - first)).clamp(0., last as f64);
        let picture = (at as usize).min(last.saturating_sub(1));
        (picture, (at - picture as f64) as f32)
    }

    /// The pins that the edge gets to, but for the one it comes from, each with its figures.
    pub(in crate::simulate) fn receivers(&self) -> impl Iterator<Item = (usize, Reading)> {
        let others = self.played.joined.iter().filter(|pin| **pin != self.wiring.driver);
        others.filter_map(|&pin| Some((pin, self.played.at_pin(pin)?.1)))
    }
}

/// The edge down the chosen line, and how much of it is on show.
#[derive(Default)]
pub(crate) struct Running {
    /// What the course is about, or what is being worked out.
    asked: Option<Wiring>,
    pub(in crate::simulate) course: Option<Result<Arc<Course>, NoRoute>>,
    /// How far the driver's IBIS model is from its own waveforms, if that is too far to rely on it.
    pub(in crate::simulate) contradicts: Option<f64>,
    work: Option<Work>,
    /// The pin whose voltage is drawn beside that of the driver.
    receiver: Option<usize>,
    /// The moment on show, in seconds after the middle of the driver's edge.
    pub(in crate::simulate) seconds: f64,
    /// Every resistor tried at a driver with a model, for the wiring they were tried with.
    pub(in crate::simulate) tried: super::trying::Tries,
    /// Whether the board shows the voltage and not the impedance.
    pub(in crate::simulate) on_board: bool,
    clock: Option<Task<()>>,
}

impl Running {
    pub(in crate::simulate) fn is_playing(&self) -> bool {
        self.clock.is_some()
    }

    pub(in crate::simulate) fn shown(&self) -> Option<&Arc<Course>> {
        self.course.as_ref()?.as_ref().ok()
    }

    /// The receiver that was chosen, or the one that overshoots the most.
    pub(in crate::simulate) fn receiver(&self) -> Option<(usize, Reading)> {
        let all: Vec<(usize, Reading)> = self.shown()?.receivers().collect();
        let chosen = all.iter().find(|(pin, _)| Some(*pin) == self.receiver);
        // A receiver with a model has thresholds to draw, so it comes first.
        let judged = self.shown()?.verdicts.first().map(|(pin, _)| *pin);
        let modelled = || all.iter().find(|(pin, _)| Some(*pin) == judged);
        let most = || all.iter().max_by(|a, b| a.1.overshoot.total_cmp(&b.1.overshoot));
        chosen.or_else(modelled).or_else(most).copied()
    }

    /// How far the moment on show is from the first to the last, from 0 to 1.
    pub(in crate::simulate) fn share(&self) -> f32 {
        let Some(course) = self.shown() else { return 0. };
        let [first, last] = course.span();
        ((self.seconds - first) / (last - first).max(f64::MIN_POSITIVE)).clamp(0., 1.) as f32
    }
}

impl Workspace {
    /// The course whose voltage the board shows now.
    pub(in crate::simulate) fn edge_on_board(&self) -> Option<&Arc<Course>> {
        let lines = &self.simulation.lines;
        let is_seen = self.view == View::Simulate && self.result_kind == ResultKind::Signals;
        let is_on = is_seen && lines.scope == Scope::Line && lines.running.on_board;
        lines.running.shown().filter(|_| is_on)
    }

    /// Sends the edge down the line again if anything about it has changed.
    pub(super) fn ask_for_edge(&mut self, cx: &mut Context<Self>) {
        self.read_model_files(cx);
        let wiring = self.wiring();
        let lines = &mut self.simulation.lines;
        if lines.running.asked == wiring {
            return;
        }
        let route = lines.found.as_ref().and_then(|found| found.route.clone());
        lines.running.asked.clone_from(&wiring);
        let (Some(wiring), Some(Ok(route))) = (wiring, route) else {
            lines.running = Running::default();
            return;
        };
        let (design, net) = (self.design.clone(), lines.chosen.map(|s| s.net));
        lines.running.work = Some(Work::new(|stop| {
            let made = cx.background_spawn(async move {
                let contradicts = contradicts(&wiring);
                let course = Course::new(wiring, route, &design.board, net.unwrap_or_default(), &stop);
                (course.map(Arc::new), contradicts)
            });
            cx.spawn(async move |this, cx| {
                let (made, contradicts) = made.await;
                let _ = this.update(cx, |this, cx| {
                    this.simulation.lines.running.contradicts = contradicts;
                    this.edge_found(made, cx);
                });
            })
        }));
    }

    fn edge_found(&mut self, made: Result<Arc<Course>, NoRoute>, cx: &mut Context<Self>) {
        let running = &mut self.simulation.lines.running;
        let is_first = running.shown().is_none();
        match &made {
            Ok(course) => {
                let [first, last] = course.span();
                running.seconds = if is_first {
                    first
                } else {
                    running.seconds.clamp(first, last)
                };
            }
            Err(_) => (running.on_board, running.clock) = (false, None),
        }
        running.course = Some(made);
        self.paint_results(cx);
        cx.notify();
    }

    /// Shows the edge on the board and lets it run, or stops it where it is.
    pub(in crate::simulate) fn play_or_pause(&mut self, cx: &mut Context<Self>) {
        let running = &mut self.simulation.lines.running;
        if running.shown().is_none() {
            return;
        }
        let was_on_board = std::mem::replace(&mut running.on_board, true);
        if running.is_playing() {
            running.clock = None;
        } else if cx.reduce_motion() && !was_on_board {
            // With reduced motion it stands still, where the receiver is at its highest.
            running.seconds = running.highest().unwrap_or(running.seconds);
        } else {
            self.run_edge(cx);
        }
        self.paint_results(cx);
        cx.notify();
    }

    /// Moves on with the clock, and begins again after the last moment, until it is stopped or nobody looks.
    fn run_edge(&mut self, cx: &mut Context<Self>) {
        let clock = cx.spawn(async move |this, cx| {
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
        self.simulation.lines.running.clock = Some(clock);
    }

    fn move_on(&mut self, by: f32, cx: &mut Context<Self>) -> bool {
        let Some(course) = self.edge_on_board().cloned() else {
            // Letting go of the task that runs this is safe, as it ends right after.
            self.simulation.lines.running.clock = None;
            return false;
        };
        let running = &mut self.simulation.lines.running;
        let [first, last] = course.span();
        running.seconds = first + (last - first) * f64::from((running.share() + by).fract());
        // A picture that is still on its way is not overtaken, so a large net shows fewer of them.
        if self.simulation.painting.is_none() {
            self.paint_results(cx);
        }
        cx.notify();
        true
    }

    /// Goes to a moment by hand, from 0 at the first to 1 at the last, which stops the clock.
    pub(in crate::simulate) fn go_to_moment(&mut self, share: f32, cx: &mut Context<Self>) {
        let running = &mut self.simulation.lines.running;
        let Some([first, last]) = running.shown().map(|course| course.span()) else {
            return;
        };
        running.seconds = first + (last - first) * f64::from(share);
        (running.clock, running.on_board) = (None, true);
        self.paint_results(cx);
        cx.notify();
    }

    /// Takes the voltage off the board, which shows the impedance again.
    pub(in crate::simulate) fn close_edge(&mut self, cx: &mut Context<Self>) {
        let running = &mut self.simulation.lines.running;
        (running.on_board, running.clock) = (false, None);
        self.paint_results(cx);
        cx.notify();
    }

    pub(in crate::simulate) fn choose_receiver(&mut self, pin: usize, cx: &mut Context<Self>) {
        self.simulation.lines.running.receiver = Some(pin);
        cx.notify();
    }
}

impl Running {
    /// When the receiver is at its highest.
    fn highest(&self) -> Option<f64> {
        let course = self.shown()?;
        let (trace, _) = course.played.at_pin(self.receiver()?.0)?;
        let (moment, _) = trace.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1))?;
        Some(course.played.seconds(moment as f64))
    }
}
