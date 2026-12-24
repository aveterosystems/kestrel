//! Triangles to look at.

/// Red, green, blue and strength from 0 to 1, as a colour picker gives them.
pub type Colour = [f32; 4];

/// What a file without colours gets.
pub const PLAIN: Colour = [0.7, 0.7, 0.7, 1.0];

/// A corner of a triangle. Lengths are in millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    pub at: [f32; 3],
    /// Straight up from the surface.
    pub normal: [f32; 3],
}

/// Triangles of one colour, anticlockwise seen from outside.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Piece {
    pub colour: Colour,
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

/// Everything in a file, in pieces of one colour each.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub pieces: Vec<Piece>,
    /// All there are in the file, each counted once.
    pub faces: usize,
    /// Faces that were left out.
    pub failed: usize,
}
