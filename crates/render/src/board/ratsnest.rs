//! The connections that are still to route, as lines over the board.

use ecad_model::*;

/// A net, and the two places on it that are not joined yet.
type Connection = (NetId, Point, Point);

/// Connections still to route, ready to draw.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ratsnest {
    /// In the order of their nets.
    lines: Vec<Connection>,
}

impl Ratsnest {
    /// Takes the lines in any order.
    pub fn new(lines: impl IntoIterator<Item = Connection>) -> Self {
        let mut lines: Vec<_> = lines.into_iter().collect();
        lines.sort_by_key(|line| line.0);
        Self { lines }
    }

    /// Whether everything is joined.
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    pub(crate) fn lines(&self) -> &[Connection] {
        &self.lines
    }

    /// The lines of one net.
    pub(crate) fn of(&self, net: NetId) -> &[Connection] {
        let from = self.lines.partition_point(|line| line.0 < net);
        let to = self.lines.partition_point(|line| line.0 <= net);
        &self.lines[from..to]
    }
}
