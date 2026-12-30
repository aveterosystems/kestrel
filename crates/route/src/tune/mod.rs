//! Making tracks longer with bends, to the length or the delay that the rules ask for: one track, the two of a
//! differential pair together, or one half of a pair to match the other.
//!
//! A [`Tune`] starts on a straight track. The bends go from there towards the pointer, on its side, as high as it
//! is far from the track or as was chosen, and as many as it takes to reach the target exactly. Where they would be
//! too close to something they are made lower, and then fewer. [`Tune::command`] lays them as one step to undo, and
//! as one group that KiCad knows as a tuning pattern.
//!
//! - `base`: what is tuned
//! - `aim`: what it aims at, and how near it is
//! - `pattern`: the shapes of the bends
//! - `fit`: how many bends, and how high
//! - `place`: the bends on the board, for each track, and what they are too close to
//! - `kept`: what KiCad keeps of a tuning pattern
//! - `so_far`: how near a net is while a track is on its way
//! - `whole`: bends with nobody at the pointer, until a net is as long as it should be
//!
//! Ported in idea from KiCad's `pcbnew/router/pns_meander_placer.cpp`, `pns_dp_meander_placer.cpp`,
//! `pns_meander_skew_placer.cpp` and `pns_meander.cpp`, much shortened.
//! Copyright (C) 2013-2015 CERN, Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

mod aim;
mod base;
mod fit;
mod kept;
mod pattern;
mod place;
mod so_far;
mod whole;

use std::sync::Arc;

use ecad_edit::{Command, Item, New};
use ecad_model::{NetId, Nm, Point};

use crate::clash::Clash;
use crate::room::Room;
use crate::route::{Laid, Mode, clearance};
use crate::shape::Corners;
use crate::tool::{Pen, Tool};
use crate::world::World;
pub use aim::{Gauge, Measure, Target};
use aim::{Goal, goal};
pub use base::NoTune;
pub(crate) use base::beside;
use base::{Base, find_base};
use fit::{Limits, fit};
pub use pattern::Style;
pub use so_far::gauge_with;
pub use whole::{Judge, Lengthened, lengthen};

/// What is tuned.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tuned {
    /// One track, to the length of its net.
    #[default]
    Length,
    /// Both tracks of a pair together.
    Pair,
    /// One half of a pair, to match the other.
    Skew,
}

/// What the user has chosen for tuning.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TuneOptions {
    pub what: Tuned,
    pub style: Style,
    /// The highest the bends may be. `None` follows the pointer.
    pub amplitude: Option<Nm>,
    /// From the middle of one leg to the next. `None` takes what the width and the rules suggest.
    pub spacing: Option<Nm>,
    /// [`Mode::Mark`] lets bends be too close to things, and says so. Every other mode keeps them clear.
    pub mode: Mode,
    pub reach: Nm,
    /// How long it is to be. `None` asks the rules.
    pub target: Option<Target>,
}

impl TuneOptions {
    /// The usual choices, for tuning this way.
    pub fn of(what: Tuned) -> Self {
        Self {
            what,
            style: Style::default(),
            amplitude: None,
            spacing: None,
            mode: Mode::default(),
            reach: 0,
            target: None,
        }
    }
}

/// The bends as they would be laid now.
#[derive(Clone, Debug, PartialEq)]
pub struct Tuning {
    /// The tracks in place of those that are tuned.
    pub laid: Laid,
    pub replaced: Vec<Item>,
    pub gauge: Gauge,
    /// What the bends are too close to, which only [`Mode::Mark`] allows.
    pub clashes: Vec<Clash>,
    pub count: usize,
    pub amplitude: Nm,
    pub spacing: Nm,
    /// Where the bends end.
    pub end: Point,
}

/// See the [module](self).
pub struct Tune {
    world: Arc<World>,
    options: TuneOptions,
    base: Base,
    goal: Goal,
    rooms: Vec<Room>,
    pointer: Point,
    now: Tuning,
}

impl Tune {
    /// Starts on the track at `at`. `measure` tells how long a net is now, and how long its signal takes.
    pub fn start(
        world: Arc<World>,
        at: Point,
        options: TuneOptions,
        measure: &dyn Fn(NetId) -> Measure,
    ) -> Result<Self, NoTune> {
        let base = find_base(&world, at, options.reach, options.what)?;
        let first = base.lines[0].track;
        let goal = goal(&world, (options.what, options.target), &first, base.mate, measure);
        let rooms = base
            .lines
            .iter()
            .map(|line| room(&world, &base, line.n, &line.track))
            .collect();
        let mut tune = Self {
            now: place::unbent(&base, goal.gauge(0.0)),
            world,
            options,
            base,
            goal,
            rooms,
            pointer: at,
        };
        tune.move_to(at);
        Ok(tune)
    }

    /// The nets that are tuned.
    pub fn nets(&self) -> Vec<NetId> {
        self.base.lines.iter().map(|line| line.track.net).collect()
    }

    pub fn options(&self) -> &TuneOptions {
        &self.options
    }

    /// The bends as they are now.
    pub fn tuning(&self) -> &Tuning {
        &self.now
    }

    /// Follows the pointer.
    pub fn move_to(&mut self, pointer: Point) -> &Tuning {
        self.pointer = pointer;
        let along = self.base.along(pointer);
        let forward = along >= 0.0;
        let way = if forward {
            self.base.way
        } else {
            (-self.base.way.0, -self.base.way.1)
        };
        let to_end = if forward { self.base.ahead } else { -self.base.behind };
        let across = self.base.across(pointer) * if forward { 1.0 } else { -1.0 };
        let side = match self.base.away {
            Some(away) if forward => away,
            Some(away) => -away,
            None if across < 0.0 => -1.0,
            None => 1.0,
        };
        let limits = self.limits(along.abs().min(to_end), across.abs());
        let is_marked = self.options.mode == Mode::Mark;
        let (base, rooms) = (&self.base, &mut self.rooms);
        let bends = fit(limits, self.goal.wanted(), |bends| {
            is_marked || place::is_clear(base, rooms, bends, way, side)
        });
        self.now = place::tuning(&self.base, &mut self.rooms, &self.goal, bends, way, side, is_marked);
        &self.now
    }

    /// Other choices, from now on.
    pub fn set_options(&mut self, options: TuneOptions) -> &Tuning {
        self.options = options;
        self.move_to(self.pointer)
    }

    /// Lays the bends as one step, as a tuning pattern. `None` when there are none.
    pub fn command(&self) -> Option<Command> {
        if self.now.count == 0 {
            return None;
        }
        Some(Command::Tune {
            remove: self.now.replaced.clone(),
            add: self.now.laid.tracks.iter().copied().map(New::Track).collect(),
            pattern: kept::text(&self.world, &self.base, &self.options, &self.now).into(),
        })
    }

    /// What the bends may be, with `room` along the track and the pointer `across` from it.
    fn limits(&self, room: f64, across: f64) -> Limits {
        let first = &self.base.lines[0].track;
        let width = first.width as f64;
        let pen = Pen {
            net: first.net,
            width: first.width,
            layer: first.layer,
        };
        let apart = clearance(&self.world, pen, self.base.origin) as f64;
        // The two halves of a pair, from the middle of one to the other.
        let pitch = self.base.lines.iter().map(|line| line.offset.abs()).sum::<f64>();
        let (least_spacing, usual_spacing) = match self.base.lines.len() {
            1 => (2.0 * width, (3.0 * width).max(width + apart)),
            _ => (pitch + width + apart, pitch + width + apart),
        };
        // The inner track of a pair needs a leg between the corners of each bend.
        let least = if pitch > 0.0 { least_spacing } else { width };
        let chosen = |value: Option<Nm>| value.map(|v| v as f64);
        // shortcut: the teeth of a sawtooth meet at sharp points that the inner track of a pair cannot follow, so a
        // pair bends as an accordion; offset each tooth on its own if pairs need teeth
        let style = match (self.options.style, pitch > 0.0) {
            (Style::Sawtooth, true) => Style::Accordion,
            (style, _) => style,
        };
        Limits {
            style,
            keep: pitch / 2.0,
            spacing: chosen(self.options.spacing).unwrap_or(usual_spacing).max(least_spacing),
            most: chosen(self.options.amplitude).unwrap_or(across).max(least),
            least,
            room,
        }
    }
}

/// The room for one tuned track, without the other of a pair that is replaced as well.
fn room(world: &Arc<World>, base: &Base, n: u32, track: &ecad_model::Track) -> Room {
    let pen = Pen {
        net: track.net,
        width: track.width,
        layer: track.layer,
    };
    let other = base.lines.iter().find(|line| line.n != n);
    Room::new(world.clone(), Tool::Track(pen), Corners::FortyFive)
        .without(other.map(|line| ecad_rules::ItemId::Track(line.n)))
}
