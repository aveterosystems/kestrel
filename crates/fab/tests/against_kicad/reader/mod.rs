//! A small reader of Gerber and Excellon files, written from the published formats alone, so it can
//! judge files whoever made them.
//!
//! - `gerber`: a whole file as one picture, with the faults found on the way.
//! - `commands`: the commands of its head.
//! - `macros`: aperture macros.
//! - `contour`: the rules for the edge of a region.
//! - `areas`: joining and comparing filled areas.
//! - `excellon`: drill files as holes.
#![allow(dead_code)]

pub mod areas;
mod commands;
mod contour;
pub mod excellon;
pub mod gerber;
mod macros;
