//! Answers questions about a board, and keeps the mesh and the last answer so that a small change
//! is answered quickly.
//!
//! - `solver` refines an answer until it is good enough. `agreeing` solves power and heat in turn on
//!   the meshes there are, and `resistance` measures between two places.
//! - `notes` says what every answer takes for granted.
//! - `background` does it all away from the interface thread.

mod agreeing;
mod background;
mod notes;
mod resistance;
mod solver;

use std::sync::Arc;

use crate::heat::Heat;
use crate::power::Power;

pub use background::{Background, News};
pub use solver::Solver;

/// When an answer is good enough.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aim {
    /// Estimated error of the voltage drops and temperature rises, as a share of them. For temperatures 3 % of
    /// their likely range is always enough.
    pub error: f64,
    /// Stops refining once a mesh would pass this, whatever the error. Power and heat each have
    /// their own.
    pub squares: usize,
    /// Divides every square of the first mesh by two this many times. For checking the mesh itself.
    pub halvings: u32,
}

impl Default for Aim {
    fn default() -> Self {
        Self {
            error: 0.01,
            squares: 3_000_000,
            halvings: 0,
        }
    }
}

impl Aim {
    fn half(&self) -> f64 {
        0.5f64.powi(self.halvings as i32)
    }
}

/// What to work out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Study {
    Power,
    /// From the powers of parts alone.
    Heat,
    /// Power and heat, repeated until they agree.
    Both,
}

/// One answer. Better ones follow until `last`.
#[derive(Clone, Debug)]
pub struct Results {
    pub last: bool,
    pub power: Option<Arc<Power>>,
    pub heat: Option<Arc<Heat>>,
    /// What was taken for granted, in words.
    pub assumptions: Vec<String>,
    /// What was not looked at, in words.
    pub left_out: Vec<String>,
    /// What makes the temperatures less sure than usual, because it was never held against a measurement.
    pub unmeasured: Option<String>,
    /// Squares in the mesh, on every layer.
    pub squares: usize,
    pub seconds: f64,
}

/// The resistance between two places.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Resistance {
    pub ohms: f64,
    /// Estimated error, as a share.
    pub error: f64,
    pub squares: usize,
}
