//! The clearance round everything that tracks on their way must avoid, shaded on the board, and how much of it shows.

use ecad_model::{Point, Rect};
use ecad_render::{Shade, Shading, Solid};
use ecad_route::Kept;
use ecad_rules::shape::{Core, Part};
use serde::{Deserialize, Serialize};

use crate::workspace::Workspace;

/// How far round the pointer it shows, in interface pixels.
const REACH: f32 = 240.;

/// Where the clearance shows while tracks are laid.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ClearanceShown {
    Off,
    #[default]
    Near,
    Whole,
}

pub(crate) const CLEARANCES: [(ClearanceShown, &str); 3] = [
    (ClearanceShown::Off, "Off"),
    (ClearanceShown::Near, "Near the pointer"),
    (ClearanceShown::Whole, "Everywhere"),
];

/// How the clearance shows.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct ClearanceChoice {
    pub shown: ClearanceShown,
    /// From 0 to 1.
    pub strength: f32,
}

impl Default for ClearanceChoice {
    fn default() -> Self {
        Self {
            shown: ClearanceShown::default(),
            strength: 0.36,
        }
    }
}

/// The room round all of them as one shape. This takes a while on a large board.
pub(super) fn shading(kept: &[Kept]) -> Shading {
    let bounds = kept.iter().map(|kept| kept.outline.bounds);
    let bounds = bounds.reduce(Rect::union).unwrap_or(Rect::EMPTY);
    let middle = Point::new(bounds.min.x.midpoint(bounds.max.x), bounds.min.y.midpoint(bounds.max.y));
    Shading::new(middle, kept.iter().flat_map(solids))
}

/// What a thing is drawn with, and how far round that its room goes.
fn solids(kept: &Kept) -> impl Iterator<Item = (Solid, f64)> {
    let gap = kept.gap as f64;
    kept.outline.parts.iter().flat_map(move |part: &Part| {
        let line = |a, b| vec![Solid::Line { a, b, r: 0. }];
        let solids = match &part.core {
            Core::Point(at) => line(*at, *at),
            Core::Line(a, b) => line(*a, *b),
            Core::Arc(arc, _) => Solid::arc(arc, 0.),
            Core::Area(area) => vec![Solid::Poly(area.rings().to_vec())],
        };
        let by = part.radius + gap;
        solids.into_iter().map(move |solid| (solid, by))
    })
}

impl Workspace {
    /// Whether the clearance shows round the things in the way, rather than round a track on its way.
    pub(super) fn shades_clearance(&self) -> bool {
        self.settings.routing.clearance.shown != ClearanceShown::Off
    }

    /// The clearance to shade now.
    pub(crate) fn clearance_shade(&self) -> Option<Shade> {
        let choice = self.settings.routing.clearance;
        let end = self.preview_under_way()?.end;
        let near = (choice.shown == ClearanceShown::Near).then(|| (self.pointer_on_board().unwrap_or(end), REACH));
        let room = self.kept_shading().filter(|_| self.shades_clearance())?;
        Some(Shade {
            room,
            near,
            strength: choice.strength,
        })
    }
}
