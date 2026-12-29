//! Colours as everyone names them.

/// Red, green, blue and strength, from 0 to 1, as a colour picker gives them.
pub type Colour = [f32; 4];

/// An opaque colour from its usual six digits.
pub const fn rgb(hex: u32) -> Colour {
    [
        (hex >> 16 & 0xff) as f32 / 255.0,
        (hex >> 8 & 0xff) as f32 / 255.0,
        (hex & 0xff) as f32 / 255.0,
        1.0,
    ]
}

/// The same, see-through.
pub(crate) const fn faded(hex: u32, alpha: f32) -> Colour {
    let [r, g, b, _] = rgb(hex);
    [r, g, b, alpha]
}

/// The same colour, weaker by a factor.
pub(crate) fn weaker([r, g, b, a]: Colour, by: f32) -> Colour {
    [r, g, b, a * by]
}

/// Part of the way from one colour to another. The strength stays that of the first.
pub(crate) fn towards(from: Colour, to: Colour, by: f32) -> Colour {
    let mix = |i: usize| from[i] + (to[i] - from[i]) * by;
    [mix(0), mix(1), mix(2), from[3]]
}

/// The same colour with only this much of what sets it apart from grey.
pub(crate) fn quieter(colour: Colour, kept: f32) -> Colour {
    let [r, g, b, a] = colour;
    let grey = 0.3 * r + 0.59 * g + 0.11 * b;
    towards([grey, grey, grey, a], colour, kept)
}

/// How well one colour can be told from another, from 1 to 21, as WCAG 2 has it.
pub(crate) fn contrast(a: Colour, b: Colour) -> f32 {
    let light = |[r, g, b, _]: Colour| {
        let linear = |c: f32| {
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b) + 0.05
    };
    let (a, b) = (light(a), light(b));
    a.max(b) / a.min(b)
}
