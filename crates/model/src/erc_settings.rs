//! What a project asks of its schematic: what the electrical checks go by.

use std::sync::Arc;

use crate::{Nm, Severity};

/// Which kinds of pin may meet, by [`crate::PinKind`] as a number, both ways round.
pub type PinMatrix = [[Severity; 12]; 12];

#[derive(Clone, Debug)]
pub struct ErcSettings {
    /// `None` for the usual one.
    pub pins: Option<Box<PinMatrix>>,
    /// Where pins and the ends of wires should lie.
    pub grid: Nm,
    pub net_classes: Vec<Arc<str>>,
}

impl Default for ErcSettings {
    fn default() -> Self {
        Self {
            pins: None,
            grid: 1_270_000,
            net_classes: vec![],
        }
    }
}
