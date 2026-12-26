//! What is on a layer, as the marks that make it: flashes, lines, arcs and filled areas.
//!
//! - `layer`: everything that goes on one layer, with what it is and whose it is.
//! - `pads`, `shapes`, `texts`: one item each as ink.
//! - `aperture`: the shapes pads are flashed with.
//! - `dashes`, `hatch`: broken lines and hatched areas.
//! - `openings`: joining mask openings that are too close together.
//! - `areas`: joining, cutting and growing filled areas.

mod aperture;
mod areas;
mod dashes;
mod hatch;
mod layer;
mod openings;
mod pads;
mod shapes;
mod texts;

use ecad_model::{Arc3, Nm, Point, Polygon};

pub(crate) use aperture::{Aperture, Disc, Standard, tangents};
pub use areas::union;
pub(crate) use areas::{TOLERANCE, difference, offset, twice_area};
pub(crate) use dashes::on_circle;
pub(crate) use layer::marks;
pub(crate) use pads::{aperture as pad_shape, is_bare_hole};
pub(crate) use shapes::circle;

/// One thing drawn on a layer.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Ink {
    Flash { aperture: Aperture, at: Point },
    Line { start: Point, end: Point, width: Nm },
    Arc { arc: Arc3, width: Nm },
    Region(Polygon),
}

/// Ink with what it is for and whose it is.
#[derive(Clone, Debug)]
pub(crate) struct Mark<'a> {
    pub ink: Ink,
    /// Takes away what was drawn before it.
    pub clear: bool,
    /// The aperture function as Gerber names it, such as `SMDPad,CuDef`.
    pub function: Option<&'static str>,
    pub owner: Owner<'a>,
}

/// Which part and net a mark belongs to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Owner<'a> {
    pub part: Option<&'a str>,
    /// `Some("")` is copper that belongs to no net.
    pub net: Option<&'a str>,
    pub pin: Option<Pin<'a>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Pin<'a> {
    pub number: &'a str,
    pub name: Option<&'a str>,
}

impl Ink {
    /// The area covered, never further than [`TOLERANCE`] from the real one. Its pieces may overlap.
    pub(crate) fn outline(&self) -> Vec<Polygon> {
        match self {
            Ink::Flash { aperture, at } => {
                let mut areas = aperture.outline();
                areas.iter_mut().flatten().flatten().for_each(|p| *p = *p + *at);
                areas
            }
            Ink::Line { start, end, width } => {
                let discs = [*start, *end].map(|at| Disc { at, width: *width });
                Aperture::hull(discs, 0.0).outline()
            }
            Ink::Arc { arc, width } => {
                let points = arc.flatten(TOLERANCE);
                let discs = points
                    .windows(2)
                    .map(|w| [w[0], w[1]].map(|at| Disc { at, width: *width }));
                discs.flat_map(|d| Aperture::hull(d, 0.0).outline()).collect()
            }
            Ink::Region(rings) => vec![rings.clone()],
        }
    }
}
