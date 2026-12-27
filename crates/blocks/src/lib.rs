//! Blocks to use again: a piece of a circuit with its layout, kept in a library.
//!
//! A library is a folder in the format of KiCad's design blocks, so each program finds those the other made. Knows
//! nothing of the window. In reading order:
//!
//! - [`library`]: the blocks that libraries hold, and reading one
//! - [`layout`]: what of a board belongs to the parts of a block
//! - [`save`]: putting a block in a library

mod layout;
mod library;
mod save;

pub use layout::with_copper;
pub use library::{About, BlockEntry, Content, list_blocks};
pub use save::{Laid, NewBlock, NotSaved, save_block, wrong_name};
