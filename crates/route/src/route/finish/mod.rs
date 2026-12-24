//! Going on to the nearest thing by itself.
//!
//! - `goals`: what the route could end on
//! - `plan`: ways there through no via, one or two

mod goals;
mod plan;

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use ecad_connect::Connectivity;
use ecad_model::NetId;

use super::{Mode, Route};

/// Why a route could not finish by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unfinished {
    /// It has no net, so it has nothing to go to.
    NoNet,
    /// Everything on the net is joined to it already.
    NothingLeft,
    /// No way was found.
    NoWay,
}

impl fmt::Display for Unfinished {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoNet => "This track has no net to connect to.",
            Self::NothingLeft => "Everything on this net is connected already.",
            Self::NoWay => "No way to the nearest connection was found.",
        })
    }
}

impl std::error::Error for Unfinished {}

impl Route {
    /// Goes on from the last click to the nearest thing of the net that is not joined to the start yet, on this
    /// layer or through one or two vias. The route has then arrived. `connected` is about the board as it is.
    ///
    /// It can take a second where there is no way, so it belongs on another thread. It ends early when `stop`
    /// is set.
    pub fn finish(&mut self, connected: &Connectivity, stop: &Arc<AtomicBool>) -> Result<(), Unfinished> {
        if self.pen.net == NetId::NONE {
            return Err(Unfinished::NoNet);
        }
        if self.is_done {
            return Ok(());
        }
        let goals = self.goals(connected);
        if goals.is_empty() {
            return Err(Unfinished::NothingLeft);
        }
        let (head, mode) = (self.head.clone(), self.options.mode);
        self.options.mode = Mode::WalkAround;
        (self.next, self.via_room) = (None, None);
        self.stop = Some(stop.clone());
        let is_found = self.go_to_any(&goals);
        (self.stop, self.options.mode) = (None, mode);
        if is_found {
            return Ok(());
        }
        self.head = head;
        Err(Unfinished::NoWay)
    }
}
