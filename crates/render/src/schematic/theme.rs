//! The colours of a sheet.

use super::painter::Shade;
use crate::colour::{Colour, rgb, towards};

/// Every colour of a sheet. The two built-in ones come from the approved mockup.
#[derive(Clone, Debug, PartialEq)]
pub struct SheetTheme {
    pub ground: Colour,
    pub grid: Colour,
    /// The frame and title block, and the letters along the edge.
    pub frame: Colour,
    pub zone: Colour,
    /// References, pin names and names of sheets.
    pub ink: Colour,
    /// Values, pin numbers and plain text.
    pub quiet: Colour,
    /// Lines and shapes that are not part of a symbol.
    pub graphic: Colour,
    /// The lines and the inside of a symbol.
    pub line: Colour,
    pub body: Colour,
    pub wire: Colour,
    pub bus: Colour,
    /// Wires, symbols and labels of nets that bring power, and of grounds.
    pub supply: Colour,
    pub earth: Colour,
    /// Lit nets, and whatever is selected.
    pub gold: Colour,
    /// Crosses over parts that are not fitted.
    pub error: Colour,
    pub warning: Colour,
    /// What was added since an earlier version. What was removed takes `error`, and what changed `warning`.
    pub added: Colour,
    /// The box that selects.
    pub action: Colour,
}

impl SheetTheme {
    /// Light lines on a dark ground.
    pub fn dark() -> Self {
        Self {
            ground: rgb(0x121418),
            grid: rgb(0x6a7078),
            frame: rgb(0x2c2f33),
            zone: rgb(0x90949a),
            ink: rgb(0xedeef0),
            quiet: rgb(0xb6b9bf),
            graphic: rgb(0x5d6268),
            line: rgb(0xc5a26a),
            body: rgb(0x201e1a),
            wire: rgb(0x57c785),
            bus: rgb(0x7f9cf5),
            supply: rgb(0xf08d6a),
            earth: rgb(0x98a3b3),
            gold: rgb(0xf0b93a),
            error: rgb(0xff7f6b),
            warning: rgb(0xf0a552),
            added: rgb(0x6cc788),
            action: rgb(0xf0b93a),
        }
    }

    /// Dark lines on a white ground.
    pub fn light() -> Self {
        Self {
            ground: rgb(0xfbfcfe),
            grid: rgb(0x9aa1ab),
            frame: rgb(0xd2d6db),
            zone: rgb(0x5c6169),
            ink: rgb(0x16181c),
            quiet: rgb(0x43474e),
            graphic: rgb(0x9da2a9),
            line: rgb(0x7d4a1c),
            body: rgb(0xfff8d6),
            wire: rgb(0x177245),
            bus: rgb(0x2f45b5),
            supply: rgb(0xb3411a),
            earth: rgb(0x5a6675),
            gold: rgb(0xe0a21a),
            error: rgb(0xb3261e),
            warning: rgb(0x9a4b00),
            added: rgb(0x2e7d3c),
            action: rgb(0xb98412),
        }
    }
}

impl SheetTheme {
    /// The colour of something drawn, as the screen shows it. It takes the places in the palette and the colours from
    /// files that the painter hands out, as `pages.wgsl` does.
    pub fn paint(&self, colour: u32) -> Colour {
        let mut out = if colour & 1 << 31 != 0 {
            self.own(colour)
        } else {
            self.shade(colour & 255)
        };
        if colour & 1 << 29 != 0 {
            out = towards(out, self.ground, 0.5);
        }
        out
    }

    /// The colour on paper in black and white: black, grey where it is faded, and nothing for the inside of symbols
    /// and areas in colours of their own, which are only there to be seen.
    pub fn in_black(colour: u32) -> Option<Colour> {
        let is_own = colour & 1 << 31 != 0;
        if is_own && colour & 1 << 30 != 0 || !is_own && colour & 255 == Shade::Body as u32 {
            return None;
        }
        let grey = if colour & 1 << 29 != 0 { 0.5 } else { 0.0 };
        Some([grey, grey, grey, 1.0])
    }

    /// The colour of each place that the painter hands out.
    pub(super) fn shades(&self) -> [(Shade, Colour); 13] {
        [
            (Shade::Frame, self.frame),
            (Shade::Zone, self.zone),
            (Shade::Quiet, self.quiet),
            (Shade::Ink, self.ink),
            (Shade::Graphic, self.graphic),
            (Shade::Line, self.line),
            (Shade::Body, self.body),
            (Shade::Wire, self.wire),
            (Shade::Bus, self.bus),
            (Shade::Error, self.error),
            (Shade::Gold, self.gold),
            (Shade::Supply, self.supply),
            (Shade::Earth, self.earth),
        ]
    }

    fn shade(&self, place: u32) -> Colour {
        let found = self.shades().into_iter().find(|(shade, _)| *shade as u32 == place);
        found.map_or(self.ink, |(_, colour)| colour)
    }

    /// A colour from the file. Files are made for white paper, so on a dark ground areas get dark enough to write on,
    /// and lines light enough to see.
    fn own(&self, colour: u32) -> Colour {
        let [_, r, g, b] = colour.to_be_bytes();
        let strength = (colour >> 24 & 31) as f32 / 31.0;
        let own = [r, g, b].map(|c| f32::from(c) / 255.0);
        let light = |c: [f32; 3]| 0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2];
        let [gr, gg, gb, _] = self.ground;
        if light([gr, gg, gb]) >= 0.5 {
            return [own[0], own[1], own[2], strength];
        }
        let is_area = colour & 1 << 30 != 0;
        let dim = (1.0 - light(own) / 0.45).clamp(0.0, 1.0) * 0.7;
        let [r, g, b, _] = if is_area {
            towards(self.ground, [own[0], own[1], own[2], 1.0], 0.22)
        } else {
            towards([own[0], own[1], own[2], 1.0], [1.0; 4], dim)
        };
        [r, g, b, strength]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schematic::painter::{FADED, own};

    #[test]
    fn colours_are_those_of_the_screen() {
        let light = SheetTheme::light();
        assert_eq!(light.paint(Shade::Wire as u32), light.wire);
        assert_eq!(light.paint(Shade::Body as u32), light.body);
        let half = light.paint(Shade::Ink as u32 | FADED);
        assert_eq!(half, towards(light.ink, light.ground, 0.5));
        // A file's own colour stays as it is on white paper, with its strength in five bits.
        let red = light.paint(own([255, 0, 0, 255], false));
        assert_eq!(red, [1.0, 0.0, 0.0, 1.0]);
        // On a dark ground a black line gets lighter, and a black area takes on the ground.
        let dark = SheetTheme::dark();
        let line = dark.paint(own([0, 0, 0, 255], false));
        assert!((line[0] - 0.7).abs() < 1e-6);
        let area = dark.paint(own([0, 0, 0, 255], true));
        assert!((area[0] - dark.ground[0] * 0.78).abs() < 1e-6);
    }

    #[test]
    fn black_and_white_leaves_out_what_is_only_there_to_be_seen() {
        let black = Some([0.0, 0.0, 0.0, 1.0]);
        assert_eq!(SheetTheme::in_black(Shade::Wire as u32), black);
        assert_eq!(SheetTheme::in_black(own([255, 0, 0, 255], false)), black);
        assert_eq!(SheetTheme::in_black(Shade::Body as u32), None);
        assert_eq!(SheetTheme::in_black(own([255, 0, 0, 255], true)), None);
        assert_eq!(
            SheetTheme::in_black(Shade::Line as u32 | FADED),
            Some([0.5, 0.5, 0.5, 1.0])
        );
    }
}
