//! All actions, by the names the assistant uses.

use ecad_model::{Board, DesignSettings};
use serde_json::Value;

use crate::{
    Action,
    given::Given,
    kinds::{areas, fan_out, moving, place_names, round_corners, route_nets, rows, teardrops, tidy, unroute},
};

/// A kind of action: what the assistant is told of it, and how what it gives becomes an action.
pub struct Kind {
    pub name: &'static str,
    /// What it does and when to use it, for the agent to read.
    pub about: &'static str,
    /// What it takes, by name, each as a JSON schema.
    pub takes: fn() -> Value,
    /// Which of those it can't do without.
    pub needs: &'static [&'static str],
    /// What it is called while it runs, once it is done, and when it failed: "Routing", "Routed", "Couldn't route".
    pub verbs: (&'static str, &'static str, &'static str),
    /// What it is about when nothing it was given says so.
    pub object: &'static str,
    pub(crate) read: fn(&Given) -> Result<Action, String>,
}

/// Every kind, in the order a layout is made.
pub static ALL: [Kind; 12] = [
    moving::KIND,
    place_names::KIND,
    areas::KIND,
    fan_out::KIND,
    route_nets::KIND,
    unroute::KIND,
    rows::STITCH,
    rows::SHIELD,
    tidy::KIND,
    round_corners::KIND,
    teardrops::ADD,
    teardrops::REMOVE,
];

/// A kind by its name.
pub fn find(name: &str) -> Option<&'static Kind> {
    ALL.iter().find(|kind| kind.name == name)
}

impl Kind {
    /// The action that `given` asks for on this board. An error says what can't be used and what can.
    pub fn read(&self, board: &Board, settings: &DesignSettings, given: &Value) -> Result<Action, String> {
        let given = Given { board, settings, given };
        given.check(self)?;
        (self.read)(&given)
    }
}
