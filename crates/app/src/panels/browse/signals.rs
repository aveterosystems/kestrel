//! Signals: nets joined by parts in series, each named after its plainest net and measured from
//! end to end.

use std::collections::HashSet;

use ecad_connect::Signal;
use ecad_model::NetId;
use ecad_nets::is_ground;

use crate::{design::names::by_name, workspace::Workspace};

impl Workspace {
    /// The signals of the board in name order. Parts tied to a supply, a ground or a chassis join nothing, so that
    /// pull-ups and decoupling stay out.
    pub(crate) fn find_signals(&self) -> Vec<Signal> {
        let board = &self.design.board;
        let supplies: HashSet<NetId> = self.simulation.rails.iter().map(|r| r.net).collect();
        let stops =
            |n: NetId| supplies.contains(&n) || board.nets.get(n.0 as usize).is_some_and(|net| is_ground(&net.name));
        let found = ecad_connect::signals(board, stops);
        let mut named: Vec<(String, Signal)> = found.into_iter().map(|s| (self.plainest_net(&s), s)).collect();
        named.sort_by(|a, b| by_name(&a.0, &b.0));
        named.into_iter().map(|(_, signal)| signal).collect()
    }

    /// The name of a signal: that of its net with a name somebody gave, and the shortest of those.
    fn plainest_net(&self, signal: &Signal) -> String {
        let names = signal.nets.iter().map(|&n| self.design.net_marked(n));
        let made_up = |name: &String| name.starts_with("Net-(") || name == "Not connected";
        names.min_by_key(|name| (made_up(name), name.len())).unwrap_or_default()
    }

    /// The copper of a net. `None` while it has none, or that is not known yet.
    pub(crate) fn net_length(&self, n: NetId) -> Option<f64> {
        let long = self.connections.as_ref()?.length_of(n).total();
        (long > 0).then_some(long as f64)
    }

    /// The copper of all its nets together.
    // shortcut: counts every track of each net, stubs too, not only the way from end to end; measure pad to pad
    // with `Connectivity::length_between` once signals get ends of their own.
    pub(crate) fn signal_length(&self, signal: &Signal) -> Option<f64> {
        let lengths: Vec<f64> = signal.nets.iter().filter_map(|&n| self.net_length(n)).collect();
        (!lengths.is_empty()).then(|| lengths.iter().sum())
    }
}
