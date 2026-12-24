//! Nets, and what each class of them asks for.

use std::sync::Arc;

use crate::Nm;

/// A place in [`Board::nets`](crate::Board::nets). Net 0 is always "no net".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NetId(pub u32);

impl NetId {
    /// No net.
    pub const NONE: Self = Self(0);
}

/// Copper that is meant to be joined.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Net {
    pub name: Arc<str>,
    /// A place in [`Board::classes`](crate::Board::classes). Class 0 is always the default class.
    pub class: u32,
}

/// The widths and gaps a group of nets asks for. `None` falls back to class 0.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NetClass {
    pub name: Arc<str>,
    pub clearance: Option<Nm>,
    pub track_width: Option<Nm>,
    pub via_size: Option<Nm>,
    pub via_drill: Option<Nm>,
    pub pair_width: Option<Nm>,
    pub pair_gap: Option<Nm>,
}
