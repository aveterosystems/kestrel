//! Where a drawing is looked at from, and the grid over it.

use ecad_model::*;

/// Looks straight at the board. Pixels are real ones, with 0, 0 at the top left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// The place on the board in the middle of the picture, in nanometres.
    pub centre: [f64; 2],
    /// Pixels for each nanometre.
    pub scale: f64,
    /// Seen from below, so left and right change places.
    pub flipped: bool,
}

/// One pixel is 4 nm at the closest and 1 mm at the furthest.
const ZOOM: (f64, f64) = (1e-6, 0.25);

impl Camera {
    /// Shows all of `area` with a margin of pixels around it.
    pub fn fit(area: Rect, size: [u32; 2], margin: f64, flipped: bool) -> Self {
        let area = if area.is_empty() {
            Rect {
                min: Point::ZERO,
                max: Point::mm(100.0, 100.0),
            }
        } else {
            area
        };
        let side = |a: Nm, b: Nm, pixels: u32| (pixels as f64 - 2.0 * margin).max(1.0) / ((b - a) as f64).max(1000.0);
        let scale = side(area.min.x, area.max.x, size[0]).min(side(area.min.y, area.max.y, size[1]));
        Self {
            centre: [
                (area.min.x as f64 + area.max.x as f64) / 2.0,
                (area.min.y as f64 + area.max.y as f64) / 2.0,
            ],
            scale: scale.clamp(ZOOM.0, ZOOM.1),
            flipped,
        }
    }

    fn mirror(&self) -> f64 {
        if self.flipped { -1.0 } else { 1.0 }
    }

    /// The place on the board under a pixel.
    pub fn to_board(&self, pixel: [f64; 2], size: [u32; 2]) -> Point {
        let x = self.centre[0] + (pixel[0] - size[0] as f64 / 2.0) * self.mirror() / self.scale;
        let y = self.centre[1] + (pixel[1] - size[1] as f64 / 2.0) / self.scale;
        Point::new(x.round() as Nm, y.round() as Nm)
    }

    /// The pixel a place on the board falls on.
    pub fn to_pixel(&self, p: Point, size: [u32; 2]) -> [f64; 2] {
        [
            (p.x as f64 - self.centre[0]) * self.scale * self.mirror() + size[0] as f64 / 2.0,
            (p.y as f64 - self.centre[1]) * self.scale + size[1] as f64 / 2.0,
        ]
    }

    /// Zooms by `factor` and keeps what is under `pixel` where it is.
    pub fn zoom(&mut self, pixel: [f64; 2], size: [u32; 2], factor: f64) {
        let off = [
            (pixel[0] - size[0] as f64 / 2.0) * self.mirror(),
            pixel[1] - size[1] as f64 / 2.0,
        ];
        let before = self.scale;
        self.scale = (self.scale * factor).clamp(ZOOM.0, ZOOM.1);
        for (c, o) in self.centre.iter_mut().zip(off) {
            *c += o / before - o / self.scale;
        }
    }

    /// Moves the picture by some pixels.
    pub fn pan(&mut self, pixels: [f64; 2]) {
        self.centre[0] -= pixels[0] * self.mirror() / self.scale;
        self.centre[1] -= pixels[1] / self.scale;
    }

    /// The part of the board that shows.
    pub fn area(&self, size: [u32; 2]) -> Rect {
        let far = [size[0] as f64, size[1] as f64];
        Rect::around([self.to_board([0.0, 0.0], size), self.to_board(far, size)])
    }
}

/// The grid behind the board.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub step: Nm,
    /// Any place the grid goes through.
    pub origin: Point,
    pub lines: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixels_and_places_agree_both_ways() {
        let size = [3456, 2234];
        for flipped in [false, true] {
            let mut c = Camera::fit(
                Rect::around([Point::mm(100.0, 50.0), Point::mm(200.0, 90.0)]),
                size,
                20.0,
                flipped,
            );
            let p = Point::mm(123.456789, 77.0);
            let before = c.to_pixel(p, size);
            assert!(c.to_board(before, size).distance(p) < 2.0);
            c.zoom(before, size, 1000.0);
            let after = c.to_pixel(p, size);
            assert!((before[0] - after[0]).abs() < 1.0 && (before[1] - after[1]).abs() < 1.0);
            c.pan([10.0, -5.0]);
            let moved = c.to_pixel(p, size);
            assert!((moved[0] - after[0] - 10.0).abs() < 1e-3 && (moved[1] - after[1] + 5.0).abs() < 1e-3);
        }
    }
}
