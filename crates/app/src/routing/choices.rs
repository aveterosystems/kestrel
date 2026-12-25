//! What is chosen for tracks and vias, which is remembered between runs.

use ecad_route::{Corners, Mode, Through};
use serde::{Deserialize, Serialize};

/// How tracks and vias are laid.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct RoutingChoices {
    #[serde(with = "SavedMode")]
    pub mode: Mode,
    #[serde(with = "SavedCorners")]
    pub corners: Corners,
    #[serde(with = "SavedThrough")]
    pub through: Through,
}

/// Every way to deal with what is in the way, in the order that a key steps through them.
pub(super) const MODES: [(Mode, &str); 4] = [
    (Mode::WalkAround, "Walk around"),
    (Mode::Push, "Push aside"),
    (Mode::Stop, "Stop at them"),
    (Mode::Mark, "Mark clashes"),
];

pub(super) const CORNERS: [(Corners, &str); 4] = [
    (Corners::FortyFive, "45°"),
    (Corners::Rounded, "Rounded"),
    (Corners::Ninety, "90°"),
    (Corners::Free, "Any angle"),
];

pub(super) const THROUGH: [(Through, &str); 3] = [
    (Through::All, "Through the board"),
    (Through::Between, "Between the layers"),
    (Through::Micro, "Microvia"),
];

/// The one after `now`, and what it is called.
pub(super) fn after<T: Copy + PartialEq, const N: usize>(all: [(T, &'static str); N], now: T) -> (T, &'static str) {
    let at = all.iter().position(|(one, _)| *one == now).unwrap_or(0);
    all[(at + 1) % N]
}

/// What it is called.
pub(super) fn name<T: PartialEq>(all: &[(T, &'static str)], now: T) -> &'static str {
    all.iter().find(|(one, _)| *one == now).map_or("", |(_, name)| name)
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "Mode", rename_all = "lowercase")]
enum SavedMode {
    Mark,
    Stop,
    WalkAround,
    Push,
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "Corners", rename_all = "lowercase")]
enum SavedCorners {
    FortyFive,
    Ninety,
    Free,
    Rounded,
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "Through", rename_all = "lowercase")]
enum SavedThrough {
    All,
    Between,
    Micro,
}
