//! Making parts that no library has, from what their datasheets say.
//!
//! - [`footprint`]: a footprint from the sizes of a package, or from the pads that a land pattern gives
//! - [`symbol`]: a symbol from a list of pins, or as a changed copy of another

pub mod footprint;
pub mod symbol;
