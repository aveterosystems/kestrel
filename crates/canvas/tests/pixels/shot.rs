//! A picture of the window, and what has to be on it.

use gpui::{Pixels, Rgba, Size, rgb};

use crate::page::BACKGROUND;
use crate::pattern::pattern;

pub struct Shot {
    pub image: image::RgbaImage,
    pub scale: f32,
}

impl Shot {
    /// Compares the pixels of a rectangle, given in interface pixels, with what `expected` says about each device
    /// pixel counted from the rectangle's corner.
    #[track_caller]
    fn check(&self, what: &str, [x, y, w, h]: [f32; 4], tolerance: u32, expected: impl Fn(u32, u32) -> [u32; 3]) {
        let device = |n: f32| (n * self.scale).round() as u32;
        let (left, top) = (device(x), device(y));
        for (dx, dy) in (0..device(y + h) - top).flat_map(|dy| (0..device(x + w) - left).map(move |dx| (dx, dy))) {
            let found = self.image.get_pixel(left + dx, top + dy).0;
            let expected = expected(dx, dy);
            let close = (0..3).all(|i| u32::from(found[i]).abs_diff(expected[i]) <= tolerance);
            assert!(
                close,
                "{what}: pixel {dx}, {dy} is {found:?}, not {expected:?}, at scale {}",
                self.scale
            );
        }
    }

    /// The canvas under the panel, all round and through it.
    #[track_caller]
    pub fn check_covered(&self, seed: u32, size: Size<Pixels>) {
        let (w, h) = (f32::from(size.width), f32::from(size.height));
        let offset = |n: f32| (n * self.scale).round() as u32 - (10. * self.scale).round() as u32;
        // Between the round corners, and left of the panel.
        let inner = offset(26.);
        self.check("covered canvas", [26., 10., 34., h], 0, |x, y| {
            pattern(x + inner, y, seed)
        });
        self.check("covered canvas's edge", [10., 26., 50., h - 32.], 0, |x, y| {
            pattern(x, y + offset(26.), seed)
        });
        self.check("canvas under the panel", [60., 40., w - 50., h - 46.], 1, |x, y| {
            mix(pattern(x + offset(60.), y + offset(40.), seed), [255; 3], 128. / 255.)
        });
        for corner in [[10., 10.], [6. + w, 10.], [10., 6. + h]] {
            self.check("round corner", [corner[0], corner[1], 4., 4.], 0, |_, _| background());
        }
        self.check("right of the canvas", [10. + w, 10., 150. - w, 29.], 0, |_, _| {
            background()
        });
        self.check("below the canvas", [10., 10. + h, 49., 90. - h], 0, |_, _| background());
    }

    /// The clipped canvas and the see-through one.
    #[track_caller]
    pub fn check_others(&self) {
        self.check("clipped canvas", [170., 10., 60., 40.], 0, |x, y| pattern(x, y, 20));
        self.check("right of the clip", [230., 10., 60., 80.], 0, |_, _| background());
        self.check("below the clip", [170., 50., 60., 40.], 0, |_, _| background());
        self.check("see-through canvas", [10., 110., 80., 60.], 1, |x, y| {
            mix(background(), pattern(x, y, 30), 0.5)
        });
    }
}

fn mix(below: [u32; 3], above: [u32; 3], alpha: f32) -> [u32; 3] {
    std::array::from_fn(|i| (below[i] as f32 * (1. - alpha) + above[i] as f32 * alpha).round() as u32)
}

fn background() -> [u32; 3] {
    let colour: Rgba = rgb(BACKGROUND);
    [colour.r, colour.g, colour.b].map(|c| (c * 255.).round() as u32)
}
