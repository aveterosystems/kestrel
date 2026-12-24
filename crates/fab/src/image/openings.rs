//! Joining mask openings that would leave a web too thin to hold.
//!
//! As PlotSolderMaskLayer in KiCad's pcbnew/plot_board_layers.cpp, where every opening grows by half
//! the smallest web and shrinks back. Here the openings stay as they are and only what joins them is
//! added.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use ecad_model::{Nm, Polygon};

use super::{Ink, areas};

/// Slivers up to this thick are only the rounding of curves.
const NOISE: Nm = 2000;
/// How far a joining piece reaches into the openings, so no gap is left.
const OVERLAP: Nm = 5000;

/// The pieces that fill gaps narrower than `web` between or within the openings.
pub(super) fn joins(openings: &[Ink], web: Nm) -> Vec<Ink> {
    let open: Vec<Polygon> = openings.iter().flat_map(Ink::outline).collect();
    let open = areas::union(&open);
    let half = web / 2 - 1;
    if half <= 0 {
        return vec![];
    }
    let closed = areas::offset(&areas::offset(&open, half), -half);
    let gaps = areas::offset(&areas::difference(&closed, &open), -NOISE);
    let pieces = areas::intersection(&areas::offset(&gaps, NOISE + OVERLAP), &closed);
    pieces.into_iter().map(Ink::Region).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::Aperture;
    use ecad_model::{MM, Point};

    #[test]
    fn only_a_gap_narrower_than_the_web_is_filled() {
        let flash = |x: Nm| Ink::Flash {
            aperture: Aperture::hull(super::super::pads::rounded((MM, MM), 0), 0.0),
            at: Point::new(x, 0),
        };
        let gap = MM / 10;
        let two = [flash(0), flash(MM + gap)];
        assert!(joins(&two, gap - 1000).is_empty());
        let [Ink::Region(piece)] = &joins(&two, gap + 1000)[..] else {
            panic!("one piece fills the gap")
        };
        // The ends of the gap stay hollow, as a round tool would leave them.
        let size = areas::twice_area(&piece[0]) as f64 / 2e12;
        assert!(size > 0.1 && size < 0.11, "{size}");
    }
}
