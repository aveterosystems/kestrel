//! What a project asks of its schematic: how strict the electrical checks are, and what they accept.

use std::collections::HashMap;
use std::sync::Arc;

use crate::{Nm, Point, Severity};

/// Which kinds of pin may meet, by [`crate::PinKind`] as a number, both ways round.
pub type PinMatrix = [[Severity; 12]; 12];

/// Something the electrical checks find that the user has accepted.
#[derive(Clone, Debug, PartialEq)]
pub struct ErcExclusion {
    /// What kind of finding, in KiCad's words, such as `pin_not_connected`.
    pub kind: Arc<str>,
    pub at: Point,
    /// The path of the sheet, or nothing when it holds wherever the sheet is used.
    pub sheet: Arc<str>,
    pub comment: Arc<str>,
}

#[derive(Clone, Debug)]
pub struct ErcSettings {
    /// By the kind of finding, in KiCad's words. Kinds that are not here have their usual one.
    pub severities: HashMap<Arc<str>, Severity>,
    pub exclusions: Vec<ErcExclusion>,
    /// `None` for the usual one.
    pub pins: Option<Box<PinMatrix>>,
    /// Where pins and the ends of wires should lie.
    pub grid: Nm,
    /// What `${NAME}` stands for.
    pub variables: HashMap<Arc<str>, Arc<str>>,
    pub net_classes: Vec<Arc<str>>,
}

impl Default for ErcSettings {
    fn default() -> Self {
        Self {
            severities: HashMap::new(),
            exclusions: vec![],
            pins: None,
            grid: 1_270_000,
            variables: HashMap::new(),
            net_classes: vec![],
        }
    }
}
