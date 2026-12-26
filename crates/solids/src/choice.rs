//! What goes in the file, and what came out.

use ecad_model::Point;

/// What the file has beside the board's body.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    /// The copper of the outer layers: tracks, pads and areas.
    pub copper: bool,
    pub silk: bool,
    /// The 3D models of the parts.
    pub parts: bool,
    /// The place on the board that is 0, 0 in the file.
    pub origin: Point,
    /// What the board is called in the file, usually the project's name.
    pub name: String,
    /// What made the file.
    pub program: String,
}

/// The file, and what is not in it as it was meant, in plain words.
#[derive(Clone, Debug, Default)]
pub struct Made {
    pub text: String,
    pub notes: Vec<String>,
}
