//! Bends that make a track or a pair longer, to what the rules ask for: they follow the pointer from the track that
//! was clicked, and the next click lays them as one step.

use std::sync::Arc;

use ecad_edit::Outcome;
use ecad_model::{Nm, Point};
use ecad_route::{Measure, NoTune, Tune, TuneOptions, Tuned, World};
use gpui::Context;

use super::{
    UnderWay,
    pair::added,
    picture::{picture, without},
    ready::Wish,
};
use crate::{
    design::connections::Connections,
    drawings::DrawingId,
    workspace::{Selection, Workspace},
};

/// How much a key changes the amplitude or the spacing.
const STEP: Nm = 50_000;

/// Bends on their way, and what they are now.
pub(super) struct Tuning {
    pub tune: Tune,
    pub now: ecad_route::Tuning,
    /// The board without the tracks that the bends replace.
    pub hidden: Option<Outcome>,
}

impl Workspace {
    pub(super) fn start_tune(&mut self, at: Point, cx: &mut Context<Self>) {
        let Some(world) = self.ready_world(cx) else {
            self.routing.wish = Some(Wish::Tune(at));
            return;
        };
        let Some(connections) = self.current_connections().cloned() else {
            return self.flash("Still measuring lengths. Try again in a moment.", cx);
        };
        let measure = |net| measure(&world, &connections, net);
        let options = self.tune_options(cx);
        let started = match options.what {
            Tuned::Skew => Tune::start(world.clone(), at, options, &measure),
            // A track of a pair with the other half beside it tunes both, and any other track tunes alone.
            _ => Tune::start(world.clone(), at, options, &measure).or_else(|why| match why {
                NoTune::NoPair | NoTune::NoMate => {
                    let alone = TuneOptions {
                        what: Tuned::Length,
                        ..options
                    };
                    Tune::start(world.clone(), at, alone, &measure)
                }
                _ => Err(why),
            }),
        };
        let tune = match started {
            Ok(tune) => tune,
            Err(why) => return self.flash(why.to_string(), cx),
        };
        if let Some(&net) = tune.nets().first() {
            // Selected from where it was clicked, so the view stays there rather than showing the whole net.
            self.pointer.clicked = Some((DrawingId::Board, at));
            self.select(Selection::Net(net), false, cx);
        }
        let tuning = Tuning {
            now: tune.tuning().clone(),
            tune,
            hidden: None,
        };
        self.routing.now = Some(UnderWay::Tune(Box::new(tuning)));
        self.follow_pointer(at, cx);
    }

    /// Lays the bends as they are shown, as one step.
    pub(super) fn lay_tune(&mut self, cx: &mut Context<Self>) {
        let Some(UnderWay::Tune(tuning)) = self.routing.now.take() else {
            return;
        };
        match tuning.tune.command() {
            Some(command) => {
                let laid = picture(&[&added(&command)], 0, &[]);
                self.lay(&command, laid, cx);
            }
            None => {
                self.nothing_under_way(cx);
                self.flash("No bends were added.", cx);
            }
        }
        self.put_light_out(cx);
    }

    pub(super) fn follow_tune(&mut self, at: Point, cx: &mut Context<Self>) {
        self.change_tune(cx, |tune| {
            tune.move_to(at);
        });
    }

    /// The choices for tuning have changed: the bends on their way take them from now on.
    pub(super) fn retune(&mut self, cx: &mut Context<Self>) {
        let options = self.tune_options(cx);
        self.change_tune(cx, |tune| {
            let what = tune.options().what;
            // What is tuned stays as it began.
            tune.set_options(TuneOptions { what, ..options });
        });
    }

    /// A key makes the amplitude or the spacing larger or smaller by a step, from what is shown now.
    pub(super) fn step_bends(&mut self, amplitude: bool, larger: bool, cx: &mut Context<Self>) {
        let Some(tuning) = self.routing.tuning() else {
            return self.flash("Start tuning first.", cx);
        };
        let now = if amplitude {
            tuning.now.amplitude
        } else {
            tuning.now.spacing
        };
        let value = Some((now + if larger { STEP } else { -STEP }).max(STEP));
        self.choose_routing(cx, |choices| match amplitude {
            true => choices.amplitude = value,
            false => choices.spacing = value,
        });
        let unit = self.unit();
        let tuning = self.routing.tuning().map(|tuning| &tuning.now);
        let shown = tuning.map_or(0, |now| if amplitude { now.amplitude } else { now.spacing });
        let what = if amplitude { "Amplitude" } else { "Spacing" };
        self.flash(format!("{what}: {}.", unit.full(shown as f64, 3)), cx);
    }

    /// Does something to the bends on their way, and shows what comes of it.
    fn change_tune(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Tune)) {
        let Some(UnderWay::Tune(tuning)) = &mut self.routing.now else {
            return;
        };
        change(&mut tuning.tune);
        let before = std::mem::replace(&mut tuning.now, tuning.tune.tuning().clone());
        if tuning.now.replaced != before.replaced || tuning.hidden.is_none() {
            tuning.hidden = without(self.editing.history().board(), &tuning.now.replaced);
            self.editing.version += 1;
            self.patch_board(cx);
        }
        cx.notify();
    }

    fn tune_options(&self, cx: &gpui::App) -> TuneOptions {
        let choices = &self.settings.routing;
        TuneOptions {
            what: if choices.skew { Tuned::Skew } else { Tuned::Pair },
            style: choices.style,
            amplitude: choices.amplitude,
            spacing: choices.spacing,
            mode: choices.mode,
            reach: self.aim(cx).0,
            target: None,
        }
    }
}

/// How long a net is now, and how long its signal takes, as the checks measure them.
fn measure(world: &Arc<World>, connections: &Connections, net: ecad_model::NetId) -> Measure {
    let rules = world.rules();
    let delay = |track: &ecad_model::Track| rules.track_delay(net, track.layer, track.width);
    Measure {
        length: connections.state.length_of(net).total(),
        delay: connections.state.delay_of(net, delay, rules.via_delay(net)),
    }
}
