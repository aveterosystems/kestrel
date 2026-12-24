//! Tells what a surface is made of.

/// What a surface is made of, which decides how it takes the light.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u16)]
pub enum Stuff {
    Plastic,
    Metal,
    /// Matt, like paint or the body of a resistor.
    Matt,
}

/// STEP files only name colours, so what is metal has to be told from those.
pub(super) fn stuff([r, g, b, _]: ecad_step::Colour) -> Stuff {
    let near = |c: [f32; 3]| (r - c[0]).abs() < 0.02 && (g - c[1]).abs() < 0.02 && (b - c[2]).abs() < 0.02;
    // Tinned pins, gilded pins and copper in KiCad's own models.
    let known = [
        [0.824, 0.820, 0.781],
        [0.859, 0.738, 0.496],
        [0.704, 0.270, 0.083],
        [0.849, 0.835, 0.797],
    ];
    let grey = r.max(g).max(b) - r.min(g).min(b) < 0.03 && (0.6..0.87).contains(&g);
    let golden = r > 0.7 && (0.72..0.92).contains(&(g / r)) && (0.42..0.68).contains(&(b / r)) && r - b > 0.25;
    if known.into_iter().any(near) || grey || golden {
        Stuff::Metal
    } else if r.max(g).max(b) > 0.86 {
        Stuff::Matt
    } else {
        Stuff::Plastic
    }
}
