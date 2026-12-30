//! Which copper on a board is joined, and the ratsnest of what is not.
//!
//! [`Connectivity::new`] works it out for a whole board, and [`Connectivity::update`] for what has
//! changed since. In reading order:
//!
//! - `connectivity`: the state, how it is kept up, and what can be asked of it
//! - `item`: one piece of copper, from the board to its shape on each layer
//! - `solid`: shapes, and whether two of them touch
//! - `pour`: the same for the filled pieces of zones, which are much larger
//! - `items`: all copper, and what touches what
//! - `kept`, `places`: what changed between two boards
//! - `carried`: which net each item counts as
//! - `clusters`: the pieces a net is in
//! - `ratsnest`: the lines that would join them
//! - `loose`: tracks and vias that lead nowhere
//! - `shorts`: nets that touch
//! - `length`: how long the copper of a net, or between two pads, is
//! - `pad_gap`: how far it is from one pad to another, and from a part to the edge
//! - `antenna`: where the antenna of a module is, and how much room it has
//! - `signals`: nets joined by parts in series, as Altium's xSignals
//! - `ground`: which layers are the ground of a board

mod antenna;
mod carried;
mod clusters;
mod connectivity;
mod ground;
mod item;
mod items;
mod kept;
mod length;
mod loose;
mod pad_gap;
mod places;
mod pour;
mod ratsnest;
mod shorts;
mod signals;
mod solid;

pub use antenna::{antenna_gap, antenna_room, antenna_space};
pub use connectivity::{Connectivity, End, Line};
pub use ground::{ground_layers, grounds_on};
pub use item::ItemId;
pub use length::{Length, copper_depths};
pub use pad_gap::{edge_gap, pad_gap, part_box};
pub use shorts::Short;
pub use signals::{Signal, signals};
