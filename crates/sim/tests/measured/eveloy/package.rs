//! The part on both boards: a PQFP of 28 mm with 160 leads and a copper slug that shows on top. Its chip hangs under the
//! slug.
//!
//! `tests/pqfp_package.py` solves the three designs in three dimensions, from the cross sections (figures 3.22 to 3.24
//! and A.1) and the conductivities (tables 4.1 and 4.2). Nothing here comes from a measured temperature. In I the slug is a
//! star, whose arms are read off the figure.

use crate::*;

/// K/W from the chip to a board of one temperature, and to a cold top.
#[derive(Clone, Copy)]
pub(super) struct Design {
    to_board: f64,
    to_top: f64,
    /// Millimetres from the middle of the slug to its edge.
    slug: f64,
}

pub(super) const I: Design = Design {
    to_board: 5.2,
    to_top: 0.7,
    slug: 10.5,
};
pub(super) const II: Design = Design {
    to_board: 5.4,
    to_top: 0.4,
    slug: 9.0,
};
pub(super) const III: Design = Design {
    to_board: 3.2,
    to_top: 0.4,
    slug: 12.7,
};

impl Design {
    /// The same part with its chip come loose, as every one on the large board was: 2.5 µm of air, 1.48 K/W (page 106),
    /// in the way of the 92 % of the heat that goes by the slug (page 105).
    pub(super) fn loose(self) -> Self {
        Self {
            to_board: self.to_board + 0.92 * 1.48,
            to_top: self.to_top + 1.48,
            ..self
        }
    }

    /// Figure A.1: 3.40 mm of body, 0.375 mm off the board.
    pub(super) fn heat(self, name: &str, watts: f64) -> PartHeat {
        PartHeat {
            part: name.into(),
            watts,
            junction_to_board: Some(self.to_board),
            junction_to_case: Some(self.to_top),
            metal_mm2: Some(std::f64::consts::PI * self.slug.powi(2)),
            height_mm: Some(3.775),
            stand_off_mm: Some(0.375),
            ..Default::default()
        }
    }
}

/// Millimetres from one lead to the next.
pub(super) const PITCH: f64 = 0.65;

/// The part with its middle at a place, in millimetres. Its feet are 0.31 × 0.88 mm, 31.2 mm from tip to tip.
pub(super) fn fit(b: &mut Board, name: &str, [x, y]: [f64; 2]) {
    let mut pads = vec![];
    for lead in 0..160 {
        let along = PITCH * ((lead % 40) as f64 - 19.5);
        let out = if lead / 40 % 2 == 0 { -15.16 } else { 15.16 };
        let (at, size) = if lead < 80 {
            ([along, out], [0.31, 0.88])
        } else {
            ([out, along], [0.88, 0.31])
        };
        let at = Point::mm(x + at[0], y + at[1]);
        pads.push(smd(&lead.to_string(), at, PadShape::Rect, size[0], size[1], A, F));
    }
    let body = slab(x - 14.0, y - 14.0, x + 14.0, y + 14.0);
    let u = with_body(b, part(name, Point::ZERO, pads), "PQFP-160", body);
    add(b, u);
}
