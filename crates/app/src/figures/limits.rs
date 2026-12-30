//! The least figures of a board, all in one drawing with a box at each.

use ecad_model::Nm;

use super::{Figure, Inks};

/// How wide the drawing is shown, which has more boxes than the others.
pub(crate) const LIMITS_WIDE: f32 = 480.;

/// The limits as they are in force, in nanometres.
#[derive(Clone, Copy, Debug)]
pub(crate) struct LimitLengths {
    pub clearance: Nm,
    pub track: Nm,
    pub via: Nm,
    pub ring: Nm,
    pub hole: Nm,
    pub hole_to_hole: Nm,
    pub hole_to_copper: Nm,
    pub edge: Nm,
}

/// Every limit where it is measured. The names of its dimensions are the titles of the limits.
pub(crate) fn limits(inks: &Inks, of: &LimitLengths) -> Figure {
    let on = |length: Nm, to_mm: f32, least: f32, most: f32| (length as f32 / 1e6 * to_mm).clamp(least, most);
    let (track, gap) = (on(of.track, 60., 8., 26.), on(of.clearance, 70., 10., 28.));
    let ring = on(of.via, 44., 18., 28.);
    let hole = (ring - on(of.ring, 60., 5., 14.))
        .max(6.)
        .min(on(of.hole, 60., 6., 20.).max(8.));
    let apart = on(of.hole_to_hole, 70., 12., 40.);
    let (to_copper, to_edge) = (on(of.hole_to_copper, 90., 12., 34.), on(of.edge, 90., 14., 50.));
    let lower = 44. + track + gap;
    let (via_x, via_y) = (62., 152.);
    let (first, second) = (180., 180. + 32. + apart);
    let bare = |figure: Figure, x: f32| {
        figure
            .disc((x, 160.), 16., inks.hole)
            .ring((x, 160.), 16., 1.5, inks.edge)
    };
    let edge = 306.;
    let track_y = 160. - 16. - to_copper - 5.;
    let figure = Figure::board(inks)
        .with_height(220.)
        .line(format!("M{edge} -10V230"), 2., inks.edge)
        .line(format!("M-10 44H128M-10 {lower}H128"), track, inks.front)
        .via((via_x, via_y), ring, hole, inks.front)
        .line(format!("M{first} {track_y}H{}", edge - to_edge - 5.), 10., inks.front);
    let figure = bare(bare(figure, first), second);
    let vertical = |x: f32, from: f32, to: f32| ((x, from), (x, to));
    let level = |y: f32, from: f32, to: f32| ((from, y), (to, y));
    let (track_top, track_foot) = (44. - track / 2., 44. + track / 2.);
    let marks = [
        ("Track width", vertical(20., track_top, track_foot), (54., 16.)),
        (
            "Clearance",
            vertical(92., track_foot, track_foot + gap),
            (150., track_foot + gap / 2.),
        ),
        (
            "Via size",
            level(via_y + ring + 12., via_x - ring, via_x + ring),
            (via_x, 206.),
        ),
        (
            "Annular ring",
            level(via_y, via_x + hole, via_x + ring),
            (via_x + 60., via_y),
        ),
        ("Hole", level(via_y, via_x - hole, via_x + hole), (34., 112.)),
        (
            "Hole to hole",
            level(160., first + 16., second - 16.),
            ((first + second) / 2., 200.),
        ),
        (
            "Hole to copper",
            vertical(first, track_y + 5., 144.),
            (first - 40., track_y + 5. + to_copper / 2. - 6.),
        ),
        (
            "Copper to edge",
            level(track_y, edge - to_edge, edge),
            (270., track_y - 24.),
        ),
    ];
    figure
        .reach(
            "Via size",
            format!(
                "M{} {via_y}V{}M{} {via_y}V{}",
                via_x - ring,
                via_y + ring + 18.,
                via_x + ring,
                via_y + ring + 18.
            ),
        )
        .reach("Hole", format!("M{via_x} {via_y}L46 118"))
        .each(marks, |figure, (key, (from, to), at)| {
            figure.dimension(key, from, to).typed(key, at)
        })
}
