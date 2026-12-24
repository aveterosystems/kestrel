//! The corner of a wire that is being drawn.
//!
//! Ported from KiCad's `eeschema/tools/sch_line_wire_bus_tool.cpp` (computeBreakPoint).
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::Point;

/// A path from one place to another with one corner at a right angle. `level_first` says which way it leaves,
/// and `None` takes the longer way first.
pub fn elbow(from: Point, to: Point, level_first: Option<bool>) -> Vec<Point> {
    let way = to - from;
    if way.x == 0 || way.y == 0 {
        return vec![from, to];
    }
    let level = level_first.unwrap_or(way.x.abs() >= way.y.abs());
    let corner = if level {
        Point::new(to.x, from.y)
    } else {
        Point::new(from.x, to.y)
    };
    vec![from, corner, to]
}
