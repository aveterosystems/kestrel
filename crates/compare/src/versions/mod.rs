//! Versions of a project, kept as commits in git on this computer: which there are, saving another, and bringing one
//! back. Nothing is ever sent, only the files of the project are touched, and nothing that was saved is lost.
//!
//! - `files`: which files of a folder belong to the project
//! - `list`: the versions there are, and where a new one would go
//! - `copy`: the project as it was in a version, beside the one that is open
//! - `keep`: saving a version; `bring_back`: making an earlier one the project of now
//! - `git`: running it

mod bring_back;
mod copy;
mod files;
mod git;
mod keep;
mod list;
#[cfg(test)]
mod tests;

pub use bring_back::bring_back;
pub use copy::copy_at;
pub use keep::{has_changed, keep};
pub use list::{Home, Revision, home, revisions};
