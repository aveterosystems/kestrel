//! What is chosen for tracks and vias, which is remembered between runs.

use ecad_model::Nm;
use ecad_route::{Corners, Mode, Style, Through};
use serde::{Deserialize, Serialize};

use super::{shading::ClearanceChoice, test_points::TestPointChoice};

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
    /// The shape of the bends that tuning adds.
    #[serde(with = "SavedStyle")]
    pub style: Style,
    /// How high bends may be. `None` follows the pointer.
    pub amplitude: Option<Nm>,
    /// From one leg of a bend to the next. `None` takes what the width and the rules suggest.
    pub spacing: Option<Nm>,
    /// Whether tuning on a pair lengthens one half to match the other, rather than both together.
    pub skew: bool,
    /// Whether parts leave their tracks behind when they are moved.
    pub leave_tracks: bool,
    /// Whether a click lays the last leg too, rather than leaving it on the pointer.
    pub lay_last_leg: bool,
    pub test_point: TestPointChoice,
    /// How the clearance shows while tracks are laid.
    pub clearance: ClearanceChoice,
    /// Whether the note at the pointer says it all, with nothing in the corner of the board.
    pub hide_heads_up: bool,
    /// Whether the length is only written down where a rule asks for one.
    pub hide_gauge: bool,
}

/// Every way to deal with what is in the way, in the order that a key steps through them.
pub(crate) const MODES: [(Mode, &str); 4] = [
    (Mode::WalkAround, "Walk around"),
    (Mode::Push, "Push aside"),
    (Mode::Stop, "Stop at them"),
    (Mode::Mark, "Mark clashes"),
];

pub(crate) const CORNERS: [(Corners, &str); 4] = [
    (Corners::FortyFive, "45°"),
    (Corners::Rounded, "Rounded"),
    (Corners::Ninety, "90°"),
    (Corners::Free, "Any angle"),
];

pub(crate) const THROUGH: [(Through, &str); 3] = [
    (Through::All, "Through the board"),
    (Through::Between, "Between the layers"),
    (Through::Micro, "Microvia"),
];

pub(crate) const STYLES: [(Style, &str); 3] = [
    (Style::Accordion, "Accordion"),
    (Style::Trombone, "Trombone"),
    (Style::Sawtooth, "Sawtooth"),
];

/// What tuning on a track of a pair does.
pub(crate) const TUNED: [(bool, &str); 2] = [(false, "Length"), (true, "Skew")];

/// The one after `now`, and what it is called.
pub(crate) fn after<T: Copy + PartialEq, const N: usize>(all: [(T, &'static str); N], now: T) -> (T, &'static str) {
    let at = all.iter().position(|(one, _)| *one == now).unwrap_or(0);
    all[(at + 1) % N]
}

/// What it is called.
pub(crate) fn name<T: PartialEq>(all: &[(T, &'static str)], now: T) -> &'static str {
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

#[derive(Serialize, Deserialize)]
#[serde(remote = "Style", rename_all = "lowercase")]
enum SavedStyle {
    Accordion,
    Trombone,
    Sawtooth,
}
