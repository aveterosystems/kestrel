//! The area a loop radiates with, where it is known on paper.

use ecad_model::Point;

use super::network::End;
use super::tests::{Drawn, TOUCHING};
use crate::small_boards::slab;

/// A ring of strip in the air encloses the area between the middles of its sides.
#[test]
fn a_ring_of_strip_radiates_with_the_area_inside_it() {
    let (long, wide, half) = (20.0, 10.0, 0.2);
    let mut drawn = Drawn::new(&[0.0], slab(9.0, -half, 11.0, half), [-1.0, -1.0, 21.0, 11.0], TOUCHING);
    let ring = vec![
        Point::mm(10.4, -half),
        Point::mm(long + half, -half),
        Point::mm(long + half, wide + half),
        Point::mm(-half, wide + half),
        Point::mm(-half, -half),
        Point::mm(9.6, -half),
        Point::mm(9.6, half),
        Point::mm(half, half),
        Point::mm(half, wide - half),
        Point::mm(long - half, wide - half),
        Point::mm(long - half, half),
        Point::mm(10.4, half),
    ];
    let copper = drawn.copper(0, vec![ring]);
    drawn.seat(copper, slab(9.0, -half, 9.6, half), End::Enters);
    drawn.seat(copper, slab(10.4, -half, 11.0, half), End::Driven);
    let area = drawn.solved(0.1).1;
    assert!((area / (long * wide) - 1.0).abs() < 0.02, "{area} mm²");
}

/// A strip over a wide plane, joined to it by vias at both ends, makes a loop that stands upright: as long as the strip
/// and as high as the laminate. The plane carries the current back right under the strip, so what lies flat cancels.
#[test]
fn a_strip_over_a_plane_radiates_with_its_length_times_its_height() {
    let (width, height) = (0.4, 1.5);
    let half = width / 2.0;
    let of = |length: f64| {
        let room = 6.0 * height + width;
        let mut drawn = Drawn::new(
            &[0.0, height],
            slab(4.0, -half, 6.0, half),
            [-room, -room, length + room, room],
            TOUCHING,
        );
        let cut = [slab(-half, -half, 4.6, half), slab(5.4, -half, length + half, half)];
        let strip = drawn.copper(0, cut.into());
        let plane = drawn.copper(1, vec![slab(-room, -room, length + room, room)]);
        drawn.seat(strip, slab(4.0, -half, 4.6, half), End::Enters);
        drawn.seat(strip, slab(5.4, -half, 6.0, half), End::Driven);
        drawn.bar(0.0, 0.0, 0.15, [strip, plane]);
        drawn.bar(length, 0.0, 0.15, [strip, plane]);
        drawn.solved(0.1).1
    };
    // The ends are the same for both lengths, so what the longer has more is the strip's alone.
    let per_millimetre = (of(20.0) - of(10.0)) / 10.0;
    assert!(
        (per_millimetre / height - 1.0).abs() < 0.03,
        "{per_millimetre} mm² per mm"
    );
}
