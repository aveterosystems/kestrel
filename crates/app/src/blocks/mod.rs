//! Blocks: pieces of circuits with their layouts, saved to use again in any project. The files are up to
//! `ecad_blocks`.
//!
//! - `saving`: the popover that makes a block of what is selected on a sheet
//! - `choosing`: the popover with the blocks there are, to place one on a sheet or to lay parts out like one

mod choosing;
mod saving;

/// What the popovers are about. Each of them is `None` until it has been opened.
#[derive(Default)]
pub(crate) struct Blocks {
    saving: Option<saving::Saving>,
    choosing: Option<choosing::Choosing>,
}
