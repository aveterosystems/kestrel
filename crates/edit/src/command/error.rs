//! Why a command can't be carried out.

use std::fmt;
use std::sync::Arc;

use ecad_model::NetId;

use crate::item::Item;

/// Why a command cannot be carried out.
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    /// The board has no such item, so the selection is of an older board.
    NoItem(Item),
    NoLayer(Arc<str>),
    NoNet(NetId),
    /// Anything else, in a sentence for the user.
    Unfit(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoItem(item) => write!(f, "The board has no {item:?}."),
            Self::NoLayer(name) => write!(f, "The board has no layer {name}."),
            Self::NoNet(net) => write!(f, "The board has no net number {}.", net.0),
            Self::Unfit(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for Error {}
