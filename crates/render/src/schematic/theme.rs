//! The colours of a sheet.

use crate::colour::{Colour, rgb};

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
    /// Lit nets, and whatever is selected.
    pub gold: Colour,
    /// Crosses over parts that are not fitted.
    pub error: Colour,
    pub warning: Colour,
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
            gold: rgb(0xf0b93a),
            error: rgb(0xff7f6b),
            warning: rgb(0xf0a552),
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
            gold: rgb(0xe0a21a),
            error: rgb(0xb3261e),
            warning: rgb(0x9a4b00),
            action: rgb(0xb98412),
        }
    }
}
