//! Every E24 resistor tried in series at a driver with an IBIS model, away from the interface thread, and the one
//! that meets the receivers' thresholds soonest.

use std::sync::Arc;

use ecad_sim::signals::route::{NoRoute, Tried, Wiring, recommend};
use gpui::{AppContext, Context};

use crate::{simulate::signals::Work, workspace::Workspace};

/// What was tried, and for which wiring.
#[derive(Default)]
pub(in crate::simulate) struct Tries {
    /// The wiring without its resistor and its edge, which all are tried.
    asked: Option<Wiring>,
    pub(in crate::simulate) answer: Option<Result<Arc<Vec<Tried>>, NoRoute>>,
    work: Option<Work>,
}

impl Tries {
    pub(in crate::simulate) fn is_trying(&self) -> bool {
        self.work.is_some()
    }
}

impl Workspace {
    /// The resistors tried for the line as it is now, and the one recommended.
    pub(in crate::simulate) fn tried(&self) -> Option<(Arc<Vec<Tried>>, Option<usize>)> {
        let tries = &self.simulation.lines.running.tried;
        let now = self.wiring().map(without_series);
        let Some(Ok(tried)) = tries.answer.as_ref().filter(|_| tries.asked == now) else {
            return None;
        };
        Some((tried.clone(), recommend(tried)))
    }

    /// Tries every resistor, both edges each.
    pub(in crate::simulate) fn try_resistors(&mut self, cx: &mut Context<Self>) {
        let (Some(wiring), Some(route)) = (self.wiring(), self.route().cloned()) else {
            return;
        };
        let tries = &mut self.simulation.lines.running.tried;
        tries.asked = Some(without_series(wiring.clone()));
        tries.answer = None;
        tries.work = Some(Work::new(|stop| {
            let made = cx.background_spawn(async move { route.try_series(&wiring, &stop).map(Arc::new) });
            cx.spawn(async move |this, cx| {
                let made = made.await;
                let _ = this.update(cx, |this, cx| {
                    let tries = &mut this.simulation.lines.running.tried;
                    (tries.answer, tries.work) = (Some(made), None);
                    cx.notify();
                });
            })
        }));
        cx.notify();
    }

    /// Puts one of the resistors tried in series at the driver.
    pub(in crate::simulate) fn use_resistor(&mut self, ohms: f64, cx: &mut Context<Self>) {
        self.change_drive(cx, |drive| drive.series = (ohms > 0.).then_some(ohms));
    }
}

/// What the resistors were tried for: all but the resistor and which way the edge goes.
fn without_series(mut wiring: Wiring) -> Wiring {
    if let Some(buffers) = &mut wiring.buffers {
        (buffers.series, buffers.is_rising) = (0., true);
    }
    wiring.ohms = 0.;
    wiring
}
