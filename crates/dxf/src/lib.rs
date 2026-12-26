//! Reading DXF drawings (R12 to 2018) into shapes for one layer of a board, such as an outline or a mechanical
//! drawing. What each entity becomes is ported from KiCad's `common/import_gfx/dxf_import_plugin.cpp`.
//! Copyright (C) 2019 Jean-Pierre Charras. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.
//!
//! In reading order:
//! - [`units`]: what one unit of a drawing is in millimetres, from `$INSUNITS` or as chosen
//! - `pieces`: lines, arcs, circles and curves in the drawing's own coordinates
//! - `entities`: what each kind of entity becomes, and `splines` the curves among them
//! - `blocks`: drawings used again by `INSERT`
//! - `placing`: the pieces put on the board, moved and scaled
//!
//! [`Dxf::read`] reads a file once and [`Dxf::place`] gives its shapes for any placing.

mod blocks;
mod entities;
mod pieces;
mod placing;
mod splines;
pub mod units;

pub use placing::{Dxf, Error, Imported, LeftOut, Placing, TOLERANCE};
pub use units::Unit;
