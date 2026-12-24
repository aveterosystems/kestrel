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
