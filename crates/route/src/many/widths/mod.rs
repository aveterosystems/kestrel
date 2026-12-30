//! How wide everything is.
//!
//! - `brushes`: the tracks and vias of each net
//! - `neck`: how long a track may be narrow at a pad
//! - `trunks`: supplies that run broad on the side with fewer parts
//! - `chain`: how long the necks of a net are along the copper, while its ways are looked for
//! - `narrow`: what came out narrower than usual, made as wide as there is room for
//! - `necks`: what is still narrower once all is laid
//! - `web`: what hangs together on necks
//! - `barrels`: more vias where one is too few for the current

pub(in crate::many) mod barrels;
pub(in crate::many) mod brushes;
pub(in crate::many) mod chain;
pub(in crate::many) mod narrow;
pub(in crate::many) mod neck;
pub(in crate::many) mod necks;
pub(in crate::many) mod trunks;
pub(in crate::many) mod web;
