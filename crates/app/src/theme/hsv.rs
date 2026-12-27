//! Colours by hue, strength and brightness, as a colour picker lays them out, and the hex codes people write.

/// A colour by its place in a picker. Each goes from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Hsv {
    pub hue: f32,
    pub strength: f32,
    pub brightness: f32,
}

impl Hsv {
    pub(crate) fn of(colour: u32) -> Self {
        let c = gpui::rgb(colour);
        let (most, least) = (c.r.max(c.g).max(c.b), c.r.min(c.g).min(c.b));
        let range = most - least;
        let sixth = if range == 0. {
            0.
        } else if most == c.r {
            (c.g - c.b) / range
        } else if most == c.g {
            (c.b - c.r) / range + 2.
        } else {
            (c.r - c.g) / range + 4.
        };
        Self {
            hue: (sixth / 6.).rem_euclid(1.),
            strength: if most == 0. { 0. } else { range / most },
            brightness: most,
        }
    }

    pub(crate) fn colour(self) -> u32 {
        let part = |n: f32| {
            let k = (n + self.hue * 6.).rem_euclid(6.);
            let v = self.brightness * (1. - self.strength * k.min(4. - k).clamp(0., 1.));
            (v.clamp(0., 1.) * 255.).round() as u32
        };
        part(5.) << 16 | part(3.) << 8 | part(1.)
    }

    /// Goes to a colour that was set elsewhere. Grey has no hue and black no strength either, so those stay.
    pub(crate) fn follow(&mut self, colour: u32) {
        if self.colour() == colour {
            return;
        }
        let new = Self::of(colour);
        if new.strength > 0. {
            self.hue = new.hue;
        }
        if new.brightness > 0. {
            self.strength = new.strength;
        }
        self.brightness = new.brightness;
    }
}

/// The colour of a hex code of six digits, or of three as short for them. The # may be left out.
pub(crate) fn read_hex(words: &str) -> Option<u32> {
    let digits = words.trim();
    let digits = digits.strip_prefix('#').unwrap_or(digits);
    if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let value = u32::from_str_radix(digits, 16).ok()?;
    match digits.len() {
        6 => Some(value),
        3 => Some(((value & 0xf00) << 8 | (value & 0xf0) << 4 | value & 0xf) * 0x11),
        _ => None,
    }
}
