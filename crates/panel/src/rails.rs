//! The rails above and below the copies, and the fiducials and tooling holes on them.
//!
//! Tooling holes stand 5 mm in from each end and fiducials 10 mm in, in the middle of the rail: two fiducials on the
//! top rail and one on the bottom, so that the panel cannot be loaded the wrong way round.

use ecad_model::{Nm, Point, Polygon, Rect, mm};

use crate::footprints::{TOOLING_HOLE, fiducial, holes};

/// The rails as areas, reaching `overlap` towards the copies so that rails that touch them are joined to them even
/// where an outline is not quite straight.
pub(crate) fn areas(rails: &[Rect; 2], overlap: Nm) -> Vec<Polygon> {
    let [mut above, mut below] = *rails;
    above.max.y += overlap;
    below.min.y -= overlap;
    [above, below]
        .iter()
        .map(|r| {
            vec![vec![
                r.min,
                Point::new(r.max.x, r.min.y),
                r.max,
                Point::new(r.min.x, r.max.y),
            ]]
        })
        .collect()
}

/// The footprints on the rails. `bottom` adds fiducials on the bottom as well, for parts there.
pub(crate) fn footprints(rails: &[Rect; 2], fiducials: bool, tooling: bool, bottom: bool) -> Vec<String> {
    let middle = |r: &Rect| (r.min.y + r.max.y) / 2;
    let [above, below] = rails;
    let mut out = vec![];
    if tooling {
        for rail in rails {
            let y = middle(rail);
            for x in [rail.min.x + mm(5.0), rail.max.x - mm(5.0)] {
                out.push(holes("Tooling_hole", &[Point::new(x, y)], TOOLING_HOLE, true));
            }
        }
    }
    if fiducials {
        let places = [
            Point::new(above.min.x + mm(10.0), middle(above)),
            Point::new(above.max.x - mm(10.0), middle(above)),
            Point::new(below.min.x + mm(10.0), middle(below)),
        ];
        for at in places {
            out.push(fiducial(at, false));
            if bottom {
                out.push(fiducial(at, true));
            }
        }
    }
    out
}
