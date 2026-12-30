//! Layers, copper areas, outlines, mounting holes and vias in pads.

use ecad_edit::HoleKind;
use ecad_model::{Nm, ViaInPad};
use gpui::SharedString;

use super::{Figure, Inks, NONE};
use crate::{
    drawings::shows::OtherLayers,
    outlines::{AreaCorners, EdgeShape},
};

/// The layer in front over another one. Strengths go from 0 to 1.
pub(crate) fn layers(inks: &Inks, others: OtherLayers, strength: f32, front: f32) -> Figure {
    let grey = |share: f32| gpui::hsla(0., 0., share, 1.);
    let (track, area) = match others {
        OtherLayers::Show => (inks.back, inks.wire),
        OtherLayers::Dim => (inks.back.opacity(strength), inks.wire.opacity(strength)),
        // Each layer in its own grey, or all in one.
        OtherLayers::Grey => (grey(0.45).opacity(strength), grey(0.65).opacity(strength)),
        OtherLayers::Mono => (grey(0.55).opacity(strength), grey(0.55).opacity(strength)),
        OtherLayers::Hide => (NONE, NONE),
    };
    let front = inks.front.opacity(front);
    Figure::board(inks)
        .line("M60 190V90L130 20V-10", 14., area)
        .line("M-10 40H120L200 120H330", 14., track)
        .line("M10 130H90L160 60H262", 14., front)
        .pad((262., 84.), (84., 78.), front)
}

/// Two pads as KiCad has them, or with square corners.
pub(crate) fn pads(inks: &Inks, exact: bool) -> Figure {
    let round = if exact { 14. } else { 0. };
    let figure = Figure::board(inks)
        .line("M100 90H220", 14., inks.front)
        .block((60., 48.), (80., 84.), round, inks.front, None)
        .block((180., 48.), (80., 84.), round, inks.front, None);
    figure.words(
        if exact { "As in the file" } else { "On the screen only" },
        (160., 160.),
    )
}

/// A track moved through an area, with or without the area following.
pub(crate) fn areas(inks: &Inks, refills: bool) -> Figure {
    const TRACK: &str = "M14 130H110L180 60H306";
    let gap = if refills { TRACK } else { "M14 60H100L160 120H306" };
    let figure = Figure::board(inks)
        .block((14., 14.), (292., 152.), 1., inks.front.opacity(0.75), None)
        .line(gap, 34., inks.board)
        .line(TRACK, 14., inks.front);
    match refills {
        true => figure,
        false => figure.written("Fill is out of date", (226., 154.), 12., inks.ink, super::Align::Middle),
    }
}

/// The edge of a board as it is drawn next.
pub(crate) fn board_outline(inks: &Inks, edge: EdgeShape) -> Figure {
    let path = match edge {
        EdgeShape::Box => "M50 30H270V150H50z",
        EdgeShape::FortyFive => "M80 30H240L270 60V150H50V60z",
        EdgeShape::Ninety => "M50 30H180V60H270V150H50z",
        EdgeShape::Free => "M50 50L170 26L270 70L250 150H60z",
        EdgeShape::Arcs => "M80 30H240a30 30 0 0 1 30 30V150H50V60a30 30 0 0 1 30 -30z",
    };
    Figure::board(inks).line(path, 2., inks.edge)
}

/// A new area or shape.
pub(crate) fn new_shapes(inks: &Inks, corners: AreaCorners, filled: bool) -> Figure {
    let path = match corners {
        AreaCorners::FortyFive => "M70 30H210L260 80V150H70L50 130V50z",
        AreaCorners::Ninety => "M60 30H190V70H260V150H60z",
        AreaCorners::Free => "M60 60L190 26L260 100L200 150H80z",
    };
    let figure = Figure::board(inks);
    let figure = match filled {
        true => figure.area(path, inks.front.opacity(0.75)),
        false => figure,
    };
    figure.line(path, 4., inks.front)
}

/// A mounting hole beside its screw.
pub(crate) fn mounting_hole(inks: &Inks, drill: Nm, kind: HoleKind, words: impl Into<SharedString>) -> Figure {
    let radius = (drill as f32 / 1e6 * 13.).clamp(18., 60.);
    let middle = (110., 90.);
    let ring = kind == HoleKind::PlatedWithRing;
    let plated = kind != HoleKind::Unplated;
    let figure = Figure::board(inks)
        .when(ring, |figure| {
            figure.disc(middle, (radius * 2.).min(84.), inks.front.opacity(0.75))
        })
        .disc(middle, radius, inks.hole)
        .ring(middle, radius, 1.5, inks.edge)
        .when(plated, |figure| figure.ring(middle, radius, 4., inks.lit))
        .dimension("holeSize", (110. - radius, 90.), (110. + radius, 90.))
        .figure(words, (110., 76.));
    let shaft = radius * 0.45;
    let turns: String = (0..9)
        .map(|n| format!("M{} {}l{} 6", 246. - shaft, 66 + n * 9, shaft * 2.))
        .collect();
    figure.body((246. - radius * 0.9, 40.), (radius * 1.8, 16.)).line(
        format!("M{} 56V150H{}V56{turns}", 246. - shaft, 246. + shaft),
        1.5,
        inks.symbol,
    )
}

/// A pad with a via in it: open, closed, or not wanted.
pub(crate) fn via_in_pad(inks: &Inks, rule: ViaInPad) -> Figure {
    let middle = (48., 28.);
    let figure = Figure::tile(inks).pad(middle, (60., 34.), inks.front);
    match rule {
        ViaInPad::Allowed => figure.via(middle, 10., 4.5, inks.back),
        ViaInPad::FilledAndCapped => figure.disc(middle, 10., inks.lit),
        ViaInPad::Refused => figure
            .via(middle, 10., 4.5, inks.back)
            .line("M36 16L60 40M60 16L36 40", 2.5, inks.err),
    }
}
