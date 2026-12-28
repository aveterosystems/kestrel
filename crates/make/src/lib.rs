//! Making parts that no library has, from what their datasheets say.
//!
//! - [`footprint`]: a footprint from the sizes of a package, or from the pads that a land pattern gives
//! - [`symbol`]: a symbol from a list of pins, or as a changed copy of another
//! - [`body`]: the 3D body of a part, from solids with the sizes of its drawing
//! - `cells`: the cells of a table that both can come from

pub mod body;
mod cells;
pub mod footprint;
pub mod symbol;
