//! What the signal and test point checks look at, with boxes for their figures.

use ecad_model::Nm;

use super::{Figure, Inks, NONE};

/// A track over a gap in the plane below it, whose return current has to go round.
pub(crate) fn plane_gap(inks: &Inks, checked: bool) -> Figure {
    let plane = inks.back.opacity(0.5);
    Figure::board(inks)
        .block((-4., 96.), (144., 56.), 1., plane, None)
        .block((180., 96.), (144., 56.), 1., plane, None)
        .line("M-10 56H330", 10., inks.front)
        .dashes("M10 124H132V146H188V124H310", 2., inks.lit)
        .when(checked, |figure| {
            figure.block((136., 34.), (48., 44.), 22., NONE, Some((2.5, inks.err)))
        })
        .words("Return current goes round the gap", (160., 168.))
}

/// A track that changes layers, with the via that brings its return current along.
pub(crate) fn layer_change(inks: &Inks, distance: Nm) -> Figure {
    let away = (distance as f32 / 1e6 * 22.).clamp(34., 180.);
    let ground = 90. + away;
    Figure::board(inks)
        .line("M-10 60H90", 10., inks.front)
        .line("M90 60V130H330", 10., inks.back)
        .via((90., 60.), 13., 6., inks.front)
        .via((ground, 60.), 13., 6., inks.lit)
        .words("Signal", (90., 34.))
        .words("Ground", (ground.max(150.), 34.))
        .reach("Distance", format!("M90 78V98M{ground} 78V98"))
        .dimension("Distance", (90., 92.), (ground, 92.))
        .typed("Distance", ((90. + ground) / 2., 110.))
}

/// The step on one net, and what the net beside it takes from that. `share` goes from 0 to 1.
pub(crate) fn crosstalk(inks: &Inks, share: f64) -> Figure {
    let high = (share as f32 * 600.).clamp(4., 34.);
    let quiet = format!("M20 160H104l8 -{high}l10 {high}H206l8 {high}l10 -{high}H300");
    Figure::board(inks)
        .line("M-10 28H330", 10., inks.front)
        .line("M-10 50H330", 10., inks.back)
        .line("M20 122H108L120 80H208L220 122H300", 2., inks.front)
        .line(quiet, 2., inks.back)
        .dashes(format!("M20 {}H300", 160. - high), 1.5, inks.ink_of("Limit"))
        .typed("Limit", (276., 138.))
}

/// How long a signal takes from low to high, from a tenth to nine tenths of the step.
pub(crate) fn rise_time(inks: &Inks, seconds: f64) -> Figure {
    let wide = (seconds as f32 * 1e12 / 1.5).clamp(16., 150.);
    let (from, to) = (90. + wide * 0.1, 90. + wide * 0.9);
    Figure::board(inks)
        .line("M20 39H300M20 121H300", 1., inks.dim.opacity(0.6))
        .line(format!("M20 130H90L{} 30H300", 90. + wide), 4., inks.front)
        .reach("Rise", format!("M{from} 124V156M{to} 42V156"))
        .dimension("Rise", (from, 148.), (to, 148.))
        .typed("Rise", (to + 48., 148.))
}

/// Two test points and a part, with what they keep from each other.
pub(crate) fn test_points(inks: &Inks, spacing: Nm, to_parts: Nm) -> Figure {
    let spacing = (spacing as f32 / 1e6 * 28.).clamp(40., 104.);
    let clear = (to_parts as f32 / 1e6 * 34.).clamp(20., 60.);
    let (first, second) = (46., 46. + spacing);
    let part = second + 14. + clear;
    Figure::board(inks)
        .body((part, 40.), (70., 92.))
        .disc((first, 64.), 14., inks.lit)
        .disc((second, 64.), 14., inks.lit)
        .reach("Spacing", format!("M{first} 82V116M{second} 82V116"))
        .dimension("Spacing", (first, 108.), (second, 108.))
        .dimension("ToParts", (second + 14., 64.), (part, 64.))
        .words("Part", (part + 35., 86.))
        .typed("Spacing", ((first + second) / 2., 134.))
        .typed("ToParts", (second + 14. + clear / 2., 28.))
}
