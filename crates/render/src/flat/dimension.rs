//! A gap drawn as a dimension: both edges carried out sideways, with arrows between them pointing at each other. Gaps on a
//! board are often a few pixels, and beside the things there is room to see them.

use ecad_model::*;

use super::{marks::line, palette::Palette, prims::Ink};
use crate::camera::Camera;

/// Pixels that the edges are carried out, where the arrows are, and how far those go on behind the edges.
const OUT: f64 = 34.0;
const ARROWS: f64 = 26.0;
const TAIL: f64 = 11.0;
/// Pixels along and across the head of an arrow.
const HEAD: (f64, f64) = (6.0, 3.0);

/// The way out from a gap on the screen, and the way along it, each one pixel long and in the axes of the board.
/// It goes to the right, or up where both sides are as good.
fn ways([a, b]: [Point; 2], camera: &Camera) -> [[f64; 2]; 2] {
    let (x, y) = ((b.x - a.x) as f64, (b.y - a.y) as f64);
    let long = x.hypot(y);
    let along = if long > 0.0 { [x / long, y / long] } else { [0.0, 1.0] };
    let mut out = [-along[1], along[0]];
    let right = if camera.flipped { -out[0] } else { out[0] };
    if right < -0.01 || right < 0.01 && out[1] > 0.0 {
        out = [-out[0], -out[1]];
    }
    [out, along]
}

/// Where the words of a gap go, in pixels on the screen from its middle: `[right, down]`.
pub fn gap_side(ends: [Point; 2], camera: &Camera) -> [f64; 2] {
    let [out, _] = ways(ends, camera);
    let right = if camera.flipped { -out[0] } else { out[0] };
    [right * (OUT + 8.0), out[1] * (OUT + 8.0)]
}

pub(super) fn dimension(
    ends: [Point; 2],
    colour: Palette,
    camera: &Camera,
    ratio: f32,
    origin: Point,
    ink: &mut Vec<Ink>,
) {
    let [out, along] = ways(ends, camera);
    let pixel = f64::from(ratio) / camera.scale;
    let from = |at: Point, sideways: f64, on: f64| {
        let by = [0, 1].map(|i| ((out[i] * sideways + along[i] * on) * pixel).round() as Nm);
        at + Point::new(by[0], by[1])
    };
    let mut lines = vec![];
    for (end, back) in ends.into_iter().zip([-1.0, 1.0]) {
        let tip = from(end, ARROWS, 0.0);
        lines.push((from(end, -4.0, 0.0), from(end, OUT, 0.0)));
        lines.push((tip, from(end, ARROWS, back * TAIL)));
        for side in [-HEAD.1, HEAD.1] {
            lines.push((tip, from(end, ARROWS + side, back * HEAD.0)));
        }
    }
    for (colour, wide) in [(Palette::Ground, 4.5), (colour, 1.5)] {
        for &(a, b) in &lines {
            line(a, b, origin, colour, wide * ratio, 0.0, ink);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camera(flipped: bool) -> Camera {
        Camera {
            centre: [0.0; 2],
            scale: 1e-4,
            flipped,
        }
    }

    #[test]
    fn words_go_to_the_right_from_either_side_of_the_board() {
        let up = [Point::mm(0.0, 0.0), Point::mm(0.0, 0.2)];
        for ends in [up, [up[1], up[0]]] {
            for flipped in [false, true] {
                assert_eq!(gap_side(ends, &camera(flipped)), [42.0, 0.0], "{flipped}");
            }
        }
        // Beside a gap that lies along the screen, up is as good as down.
        let along = [Point::mm(0.0, 0.0), Point::mm(0.2, 0.0)];
        assert_eq!(gap_side(along, &camera(false))[1], -42.0);
    }

    #[test]
    fn a_gap_of_nothing_still_has_a_side() {
        assert_eq!(gap_side([Point::ZERO; 2], &camera(false)), [42.0, 0.0]);
    }
}
