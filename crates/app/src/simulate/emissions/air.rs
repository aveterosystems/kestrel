//! What a source makes in the air round the board: the magnetic field over it, and the doughnut it radiates in. It is
//! worked out away from the interface thread, one picture at a time, and the last one stays until the next is there.

use std::{ops::RangeInclusive, sync::Arc};

use ecad_model::{Point, Rect, mm};
use ecad_render::{Scene, three::Veils};
use ecad_sim::{
    emissions::{FLOOR, FieldMap, Pattern, decibels, field_map, heights, static_within},
    loops::LoopResult,
};
use gpui::{Context, Task};

use super::{
    Emitter,
    air_picture::{Made, doughnut, make},
};
use crate::{
    background::{in_background, on_few_cores},
    drawings::board::Of,
    simulate::{Figure, ResultKind, fields::figure_of, picture::ShownResult},
    workspace::{View, Workspace},
};

/// The height until the user says, in metres. No standard sets one, so this is our own choice: over most parts, and near
/// enough to tell one loop from the next. IEC TS 61967-3 only asks for the height to be told with the result.
const USUAL_HEIGHT: f64 = 5e-3;
/// What the user wants to see of it. It stays while the design is open.
#[derive(Clone, Copy, PartialEq)]
pub(in crate::simulate) struct Air {
    pub near: bool,
    pub pattern: bool,
    /// Under the board.
    pub below: bool,
    /// Metres from the copper of that side, as long as the source allows it.
    pub height: f64,
}

impl Default for Air {
    fn default() -> Self {
        Self {
            near: true,
            pattern: true,
            below: false,
            height: USUAL_HEIGHT,
        }
    }
}

/// The field that is asked for, and what it is worked out from.
#[derive(Clone)]
pub(super) struct Wanted {
    pub result: Arc<LoopResult>,
    pub scene: Arc<Scene>,
    pub air: Air,
    /// The harmonic closest to the limit, and its current.
    pub hertz: f64,
    pub amps: f64,
}

impl PartialEq for Wanted {
    fn eq(&self, other: &Self) -> bool {
        let same_source = Arc::ptr_eq(&self.result, &other.result) && Arc::ptr_eq(&self.scene, &other.scene);
        same_source && (self.air, self.hertz, self.amps) == (other.air, other.hertz, other.amps)
    }
}

/// The field on show.
pub(in crate::simulate) struct NearField {
    pub(super) of: Wanted,
    pub(super) map: FieldMap,
    /// How much a grid of squares twice as large says something else at the strongest place, in dB.
    pub error: f64,
    pub seconds: f64,
}

/// The field on its way.
pub(super) struct Making {
    of: Wanted,
    _task: Task<()>,
}

impl NearField {
    /// dBµA/m at a place on the board.
    pub fn at(&self, at: Point) -> Option<f64> {
        let field = self.map.at([at.x as f64, at.y as f64])? * self.of.amps;
        (field > 0.).then(|| decibels(field))
    }

    /// Where it is strongest, and dBµA/m there.
    pub fn strongest(&self) -> (Point, f64) {
        let (at, field) = self.map.strongest;
        (Point::new(at[0] as i64, at[1] as i64), decibels(field * self.of.amps))
    }

    pub fn is_below(&self) -> bool {
        self.of.air.below
    }

    /// Metres from the copper.
    pub fn height(&self) -> f64 {
        self.of.air.height
    }

    pub fn harmonic(&self) -> (f64, f64) {
        (self.of.hertz, self.of.amps)
    }
}

impl Emitter {
    /// The heights the field of this source can be seen at, in metres. `None` while no harmonic of it is judged.
    pub(in crate::simulate) fn heights(&self) -> Option<RangeInclusive<f64>> {
        let range = heights(self.result()?, self.worst()?.hertz);
        (range.start() < range.end()).then_some(range)
    }

    pub(in crate::simulate) fn pattern(&self) -> Option<Pattern> {
        Pattern::of(self.result()?.currents[0].moment())
    }
}

/// The strongest field near the board and the axis of the pattern in a few words, at the height the window begins with.
pub(crate) fn air_words(result: &LoopResult, scene: &Scene, hertz: f64, amps: f64) -> Option<String> {
    let range = heights(result, hertz);
    let near = (range.start() < range.end()).then(|| within(&range, USUAL_HEIGHT));
    let near = near.and_then(|height| {
        let (at, field) = field_map(
            &result.currents[0],
            -height,
            around(scene, height),
            static_within(hertz),
        )?
        .strongest;
        let [x, y] = at.map(|v| v * 1e-6);
        let field = near_text(decibels(field * amps));
        Some(format!(
            "near field {field} at {x:.1}, {y:.1} mm, {} mm over the top",
            figure_of(height * 1e3)
        ))
    });
    let axis =
        Pattern::of(result.currents[0].moment()).map(|p| format!("pattern axis {}", axis_text(&p).to_lowercase()));
    let words: Vec<String> = near.into_iter().chain(axis).collect();
    (!words.is_empty()).then(|| words.join("; "))
}

/// Which way nothing goes, from how far that leans from straight up and which way.
pub(in crate::simulate) fn axis_text(pattern: &Pattern) -> String {
    match pattern.lean() {
        ..1. => "Straight up".to_owned(),
        lean => format!("{lean:.0}° from up, towards {:.0}°", pattern.heading()),
    }
}

/// The board, and past its edge as far as there is a field to see.
pub(super) fn around(scene: &Scene, height: f64) -> Rect {
    scene.outline.grown(mm(height * 3e3))
}

/// The height nearest to the one asked for that a source allows.
pub(in crate::simulate) fn within(range: &RangeInclusive<f64>, height: f64) -> f64 {
    height.clamp(*range.start(), *range.end())
}

/// Such as "62.1 dBµA/m".
pub(crate) fn near_text(field: f64) -> String {
    format!("{field:.1} dBµA/m").replace('-', "\u{2212}")
}

/// The field at the limit's distance without the floor of the test site, in dBµV/m.
pub(in crate::simulate) fn without_floor(field: f64) -> f64 {
    field - 20. * FLOOR.log10()
}

impl Workspace {
    /// What of the source on show can be seen in the air now.
    fn wanted_field(&self) -> Option<Wanted> {
        let is_seen = self.view == View::Simulate && self.result_kind == ResultKind::Emissions;
        let emitters = &self.simulation.emitters;
        let emitter = emitters.chosen().filter(|_| is_seen && emitters.air.near)?;
        let hertz = emitter.worst()?.hertz;
        let height = within(&emitter.heights()?, emitters.air.height);
        Some(Wanted {
            result: emitter.result()?.clone(),
            scene: self.design.scene.clone(),
            air: Air { height, ..emitters.air },
            hertz,
            amps: self.waveform_of(emitter).envelope(hertz),
        })
    }

    /// Changes what is shown in the air, and shows it.
    pub(in crate::simulate) fn change_air(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Air)) {
        let was = self.simulation.emitters.air;
        change(&mut self.simulation.emitters.air);
        let air = self.simulation.emitters.air;
        if was.height != air.height
            && let Some(field) = self.simulation.fields.get_mut(&Figure::FieldHeight)
        {
            field.is_old = true;
        }
        if was.below != air.below {
            // It is seen from its own side.
            self.see_board_side(air.below, cx);
        }
        if was != air {
            self.paint_results(cx);
        }
        cx.notify();
    }

    /// Shows the field of the source on show, if that is asked for and there is one. False if there is none to show.
    pub(in crate::simulate) fn paint_field(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(wanted) = self.wanted_field() else {
            self.simulation.emitters.field = None;
            self.simulation.emitters.making = None;
            return false;
        };
        self.simulation.painting = None;
        let emitters = &self.simulation.emitters;
        let is_there = emitters.making.is_none() && emitters.field.as_ref().is_some_and(|f| f.of == wanted);
        // One that is on its way is shown before the next is begun, or nothing would show while a slider moves.
        if emitters.making.is_some() || is_there && self.simulation.shown.is_some() {
            return true;
        }
        let of = wanted.clone();
        let made = in_background(move || on_few_cores(|| make(of)), cx);
        let task = cx.spawn(async move |this, cx| {
            let made = made.await;
            let _ = this.update(cx, |this, cx| this.field_made(made.flatten(), cx));
        });
        self.simulation.emitters.making = Some(Making {
            of: wanted,
            _task: task,
        });
        true
    }

    fn field_made(&mut self, made: Option<Made>, cx: &mut Context<Self>) {
        let Some(asked) = self.simulation.emitters.making.take().map(|m| m.of) else {
            return;
        };
        let Some(wanted) = self.wanted_field() else { return };
        // Another height or current of the same source may show until the one that is wanted now is there.
        let fits = Arc::ptr_eq(&asked.result, &wanted.result) && Arc::ptr_eq(&asked.scene, &wanted.scene);
        match made {
            Some(made) if fits => self.show_field(made, cx),
            None if asked == wanted => {
                self.simulation.emitters.field = None;
                self.leave_results(cx);
                return self.show_pattern(cx);
            }
            _ => {}
        }
        if asked != wanted {
            self.paint_field(cx);
        }
    }

    fn show_field(&mut self, made: Made, cx: &mut Context<Self>) {
        let scene = made.field.of.scene.clone();
        self.simulation.emitters.field = Some(made.field);
        let shown = ShownResult {
            scale: made.scale,
            what: ResultKind::Emissions,
        };
        let flat = Of {
            scene: scene.clone(),
            what: Arc::new(made.flat),
        };
        self.show_painting(flat, Some(shown), None, cx);
        // In 3D it is at its height, and the board stays as it is.
        let veils = Of {
            scene,
            what: Arc::new(made.veils),
        };
        self.update_board_3d(cx, |s| {
            s.painting = None;
            s.stand_in_air(Some(veils));
        });
    }

    /// Shows the doughnut alone, over whatever else is on show.
    pub(in crate::simulate) fn show_pattern(&self, cx: &mut Context<Self>) {
        let emitters = &self.simulation.emitters;
        let emitter = emitters
            .chosen()
            .filter(|e| emitters.air.pattern && e.worst().is_some());
        let scene = self.design.scene.clone();
        let doughnut = emitter.and_then(|e| doughnut(e.result()?, &scene));
        let veils = doughnut.map(|d| Of {
            what: Arc::new(Veils::new(&scene, None, Some(d))),
            scene,
        });
        self.update_board_3d(cx, |s| s.stand_in_air(veils));
    }
}
