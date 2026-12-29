//! What is asked of the placer, and how its work is followed.

use std::fmt;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use ecad_model::Nm;
use ecad_rules::Rules;

use crate::layout::Layout;
use crate::wish::Wish;

/// The usual grid of boards in millimetres. On it parts come to stand in line and the gaps between them are alike.
const GRID: Nm = 500_000;

/// Which parts get a new place. Locked ones never do, and with [`Which::All`] neither do mounting holes and
/// parts joined to nothing that are on the board. Parts in a group go together, as the group is.
#[derive(Clone, Debug, PartialEq)]
pub enum Which {
    All,
    /// These, by their places in the board's list.
    Parts(Vec<u32>),
    /// Those that lie beside the board.
    Outside,
}

/// Everything a layout is worked out from. The same request gives the same layouts, unless the time runs out.
#[derive(Clone)]
pub struct Request<'a> {
    /// With the board they are the rules of.
    pub rules: &'a Rules,
    pub which: Which,
    /// Parts that stay whatever else is said.
    pub keep: Vec<u32>,
    /// Connectors on the board stay.
    pub keep_connectors: bool,
    pub wishes: Vec<Wish>,
    /// The places of parts are multiples of this. Those with a limit to keep, and all of them where the board is too
    /// full for it, have a finer one.
    pub grid: Nm,
    /// Room between parts beyond what the rules ask for.
    pub spacing: Nm,
    pub seed: u64,
    /// How many times it starts anew, with other settings each time.
    pub tries: usize,
    /// How many layouts to give at most.
    pub layouts: usize,
    /// When it stops with what it has. It is for the impatient: a layout that was cut short is not the same each time.
    pub time: Option<Duration>,
}

impl<'a> Request<'a> {
    /// All parts of a board that can move, with the usual settings.
    pub fn new(rules: &'a Rules) -> Self {
        Self {
            rules,
            which: Which::All,
            keep: Vec::new(),
            keep_connectors: true,
            wishes: Vec::new(),
            grid: GRID,
            spacing: 0,
            seed: 1,
            tries: 16,
            layouts: 3,
            time: None,
        }
    }
}

/// How far the work is, the best layout so far, and the way to stop it. Share it with the thread that shows it.
#[derive(Default)]
pub struct Progress<'a> {
    stopped: AtomicBool,
    also_stopped: Option<&'a AtomicBool>,
    told: Option<&'a (dyn Fn(f32) + Sync)>,
    shown: Option<&'a (dyn Fn(&Layout) + Sync)>,
    done: AtomicUsize,
    all: AtomicUsize,
    best: Mutex<Option<Layout>>,
}

impl<'a> Progress<'a> {
    /// Stops when someone else says so as well, and tells `told` after each step how far it is, from 0 to 1.
    pub fn followed(stop: Option<&'a AtomicBool>, told: &'a (dyn Fn(f32) + Sync)) -> Self {
        Self {
            also_stopped: stop,
            told: Some(told),
            ..Self::default()
        }
    }

    /// Shows each layout that is better than those before it to `shown` as well.
    pub fn showing(self, shown: &'a (dyn Fn(&Layout) + Sync)) -> Self {
        Self {
            shown: Some(shown),
            ..self
        }
    }

    /// Makes the work end soon, with the best there is by then.
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Relaxed);
    }

    pub fn is_stopped(&self) -> bool {
        let is_set = |stop: &AtomicBool| stop.load(Ordering::Relaxed);
        is_set(&self.stopped) || self.also_stopped.is_some_and(is_set)
    }

    /// From 0 to 1.
    pub fn fraction(&self) -> f32 {
        let all = self.all.load(Ordering::Relaxed).max(1);
        self.done.load(Ordering::Relaxed) as f32 / all as f32
    }

    /// The best layout so far, if there is one.
    pub fn best(&self) -> Option<Layout> {
        self.best.lock().map_or(None, |best| best.clone())
    }

    pub(crate) fn begin(&self, steps: usize) {
        self.all.fetch_add(steps, Ordering::Relaxed);
    }

    pub(crate) fn step(&self) {
        self.done.fetch_add(1, Ordering::Relaxed);
        if let Some(tell) = self.told {
            tell(self.fraction());
        }
    }

    pub(crate) fn offer(&self, layout: &Layout) {
        if let Ok(mut best) = self.best.lock()
            && best
                .as_ref()
                .is_none_or(|best| layout.measures.score < best.measures.score)
        {
            *best = Some(layout.clone());
            // Within the lock, so that they are shown in this order.
            if let Some(show) = self.shown {
                show(layout);
            }
        }
    }
}

/// Why there is no layout. The areas are in square nanometres.
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    /// The board has no closed outline.
    NoOutline,
    /// Every part stays.
    NothingToMove,
    /// The parts of one side do not fit on it.
    NoRoom {
        needed: f64,
        there: f64,
    },
    /// A part that is larger than any free place on its side.
    NoPlace {
        part: u32,
        name: Box<str>,
    },
    /// A wish is about a part or pad that the board does not have.
    BadWish(usize),
    Stopped,
    /// The board cannot be changed as it would have to be.
    Edit(ecad_edit::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let square = |area: f64| area / 1e12;
        match self {
            Self::NoOutline => write!(f, "No closed outline. Draw one on Edge.Cuts."),
            Self::NothingToMove => write!(f, "No part to place. Unlock some or choose others."),
            Self::NoRoom { needed, there } => write!(
                f,
                "The parts don't fit. They need {:.0} mm², and {:.0} mm² are free. Make the board larger.",
                square(*needed),
                square(*there)
            ),
            Self::NoPlace { name, .. } => {
                write!(f, "No room for {name}. Make the board larger or clear a place for it.")
            }
            Self::BadWish(n) => write!(f, "Wish {} is about a part that isn't on the board.", n + 1),
            Self::Stopped => write!(f, "Stopped before there was a layout."),
            Self::Edit(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for Error {}

impl From<ecad_edit::Error> for Error {
    fn from(error: ecad_edit::Error) -> Self {
        Self::Edit(error)
    }
}
