//! The board as the router sees it: a grid, with what is in the way on it.
//!
//! - `grid`: the board as places, layer by layer
//! - `paint`: the places near an outline
//! - `walls`: what stays where it is
//! - `spacing`: how far the middles of two things have to be apart
//! - `reach`: the places round a track or via that it keeps others off
//! - `rows`: places in order, each of them once
//! - `pours`: the filled areas, which nets are joined to like to a track
//! - `kept`: the areas of other nets, which tracks keep out of
//! - `via_lines`: the rows that vias in front of a chip stand in
//! - `whole`: the layers that tracks keep off, so that currents can come back beneath what they feed
//! - `traffic`: which nets are where now
//! - `ground`: all of these together
//! - `now`: the board once something is laid

pub(in crate::many) mod grid;
pub(in crate::many) mod ground;
pub(in crate::many) mod kept;
pub(in crate::many) mod now;
pub(in crate::many) mod paint;
pub(in crate::many) mod pours;
pub(in crate::many) mod reach;
pub(in crate::many) mod rows;
pub(in crate::many) mod spacing;
pub(in crate::many) mod traffic;
pub(in crate::many) mod via_lines;
pub(in crate::many) mod walls;
pub(in crate::many) mod whole;
