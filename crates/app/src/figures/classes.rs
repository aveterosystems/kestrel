//! Net classes, and what two of them keep from each other.

use ecad_model::Nm;
use gpui::SharedString;

use super::{Align, Figure, Inks};

/// Lengths of a class, with those of the default class where it has none, and how each is written.
#[derive(Clone, Debug, Default)]
pub(crate) struct ClassLengths {
    pub clearance: Length,
    pub track: Length,
    pub via: Length,
    pub drill: Length,
    pub pair_track: Length,
    pub pair_gap: Length,
}

/// A length, and how it is written.
#[derive(Clone, Debug, Default)]
pub(crate) struct Length {
    pub nm: Nm,
    pub words: SharedString,
}

impl Length {
    /// As many units of the field as fit it, for so many to the millimetre.
    fn on_field(&self, to_mm: f32, least: f32, most: f32) -> f32 {
        (self.nm as f32 / 1e6 * to_mm).clamp(least, most)
    }
}

/// A track, a via and a pair of the class. The names of the dimensions are those of the columns of its table.
pub(crate) fn net_class(inks: &Inks, of: &ClassLengths) -> Figure {
    let gap = of.clearance.on_field(110., 12., 40.);
    let track = of.track.on_field(80., 8., 34.);
    let ring = of.via.on_field(30., 14., 32.);
    let hole = (ring * of.drill.nm as f32 / of.via.nm.max(1) as f32).clamp(4., ring - 3.);
    let (pair, between) = (of.pair_track.on_field(80., 6., 20.), of.pair_gap.on_field(80., 8., 26.));
    let (upper, lower) = (40., 40. + track + gap);
    let (first, second) = (150., 150. + pair + between);
    let words = |figure: Figure, length: &Length, at: (f32, f32)| {
        figure.written(length.words.clone(), at, 13., inks.ink, Align::Left)
    };
    let mut figure = Figure::board(inks)
        .with_height(210.)
        .line(format!("M-10 {upper}H150M-10 {lower}H150"), track, inks.front)
        .via((250., 60.), ring, hole, inks.front)
        .line(format!("M-10 {first}H200"), pair, inks.front)
        .line(format!("M-10 {second}H200"), pair, inks.back)
        .dimension("Track", (30., upper - track / 2.), (30., upper + track / 2.))
        .dimension("Clearance", (100., upper + track / 2.), (100., lower - track / 2.))
        .dimension("Via", (250. - ring, 104.), (250. + ring, 104.))
        .dimension("Via drill", (250. - hole, 60.), (250. + hole, 60.))
        .dimension("Pair track", (30., first - pair / 2.), (30., first + pair / 2.))
        .dimension("Pair gap", (100., first + pair / 2.), (100., second - pair / 2.));
    let middle = (upper + lower) / 2.;
    figure = words(figure, &of.track, (40., upper - track / 2. - 10.));
    figure = words(figure, &of.clearance, (110., middle));
    figure = words(figure, &of.via, (250. - 16., 120.));
    figure = words(figure, &of.drill, (250. + ring + 6., 60.));
    figure = words(figure, &of.pair_track, (40., first - pair / 2. - 10.));
    words(figure, &of.pair_gap, (110., (first + second) / 2.))
}

/// Two tracks with what they keep from each other.
pub(crate) fn between(inks: &Inks, names: [SharedString; 2], gap: &Length) -> Figure {
    let gap_high = gap.on_field(200., 14., 84.);
    let [one, other] = names;
    let below = 48. + 26. + gap_high;
    Figure::board(inks)
        .line("M-20 48H340", 26., inks.front)
        .line(format!("M-20 {below}H340"), 26., inks.back)
        .written(one, (14., 48.), 13., gpui::white(), Align::Left)
        .written(other, (14., below), 13., gpui::white(), Align::Left)
        .dimension("between", (210., 61.), (210., 61. + gap_high))
        .written(
            gap.words.clone(),
            (222., 61. + gap_high / 2.),
            14.,
            inks.told,
            Align::Left,
        )
}
