//! The connections that are still to route, as lines over the board.

use std::sync::Arc;

use ecad_model::*;

/// A net, and the two places on it that are not joined yet.
pub(crate) type Connection = (NetId, Point, Point);

/// Connections still to route, ready to draw.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ratsnest {
    /// In the order of their nets.
    lines: Arc<Vec<Connection>>,
    /// Those that end on something that is being moved.
    pulled: Vec<Pulled>,
}

/// A connection that ends on something that is being moved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pulled {
    /// The net it is on.
    pub net: NetId,
    /// Where it ends, and whether that end moves along by [`View::pulled`](crate::View::pulled).
    pub ends: [(Point, bool); 2],
}

impl Ratsnest {
    /// Takes the lines in any order.
    pub fn new(lines: impl IntoIterator<Item = Connection>) -> Self {
        let mut lines: Vec<_> = lines.into_iter().collect();
        lines.sort_by_key(|line| line.0);
        Self {
            lines: Arc::new(lines),
            pulled: vec![],
        }
    }

    /// Adds lines that follow what is being moved.
    pub fn with_pulled(self, pulled: Vec<Pulled>) -> Self {
        Self { pulled, ..self }
    }

    /// The same lines, sharing those of `old` that stayed as they were. That saves copying them to the graphics
    /// card again for every step of a move.
    pub fn sharing(mut self, old: &Self) -> Self {
        if self.lines == old.lines {
            self.lines = old.lines.clone();
        }
        self
    }

    /// Whether everything is joined.
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty() && self.pulled.is_empty()
    }

    pub(crate) fn pulled(&self) -> &[Pulled] {
        &self.pulled
    }

    pub(crate) fn lines(&self) -> &Arc<Vec<Connection>> {
        &self.lines
    }
}

/// The lines of one net, out of some in the order of their nets.
pub(crate) fn of_net(lines: &[Connection], net: NetId) -> &[Connection] {
    let from = lines.partition_point(|line| line.0 < net);
    let to = lines.partition_point(|line| line.0 <= net);
    &lines[from..to]
}
