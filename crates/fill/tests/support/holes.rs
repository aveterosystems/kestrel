//! Bare holes whose pads have no copper layer.
//!
//! KiCad 10.0.0 looks at a pad only on the layers it is on, and so pours copper right over the drill
//! of a mounting hole that is only on the mask layers. We keep clear of every hole.

use clipper2_rust::{EndType, JoinType, Paths64, Point64, inflate_paths_64};
use ecad_model::{LayerId, Nm, PadKind, Point};

use ecad_rules::{Constraint, Item};

use super::Case;

/// Where copper differs because of such holes, with a little more round them.
pub fn poured_over(case: &Case, layer: LayerId) -> Paths64 {
    const MORE: Nm = 100_000;
    let mut found = Paths64::new();
    let rules = case.rules();
    for footprint in case.board.footprints.iter() {
        let bare = footprint
            .pads
            .iter()
            .filter(|p| p.kind == PadKind::Unplated && !p.layers.contains(layer));
        for pad in bare {
            let Some((w, h)) = pad.drill else { continue };
            let half = (w / 2).min(h / 2);
            let middle = footprint.place.apply(pad.at);
            let end = Point::new(w / 2 - half, h / 2 - half).rotated(pad.angle);
            let line = [middle - end, middle + end].map(|p| Point64::new(p.x, p.y)).to_vec();
            let gap = rules
                .ask(Constraint::HoleClearance, Item::Pad(footprint, pad), None, None)
                .least();
            let grow = (half + gap + MORE) as f64;
            let shape = inflate_paths_64(&vec![line], grow, JoinType::Round, EndType::Round, 2.0, 1000.0);
            found.extend(shape);
        }
    }
    found
}
