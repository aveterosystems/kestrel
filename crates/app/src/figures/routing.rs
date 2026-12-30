//! What happens while a track is laid.

use ecad_route::{Corners, Mode, Style, Through};

use super::{Align, Figure, Inks};
use crate::routing::ClearanceShown;

/// A track on its way past pads, whose clearance is shaded. Strength goes from 0 to 1.
pub(crate) fn clearance(inks: &Inks, shown: ClearanceShown, strength: f32, last_leg: bool) -> Figure {
    const PADS: [(f32, f32); 4] = [(80., 46.), (240., 40.), (80., 134.), (240., 134.)];
    let shaded = |(x, _): &(f32, f32)| match shown {
        ClearanceShown::Off => false,
        ClearanceShown::Near => *x > 100.,
        ClearanceShown::Whole => true,
    };
    let shade = inks.ink.opacity(0.1 + strength * 0.4);
    let figure = Figure::board(inks)
        .each(PADS.into_iter().filter(shaded), |figure, (x, y)| {
            figure.block((x - 32., y - 30.), (64., 60.), 16., shade, None)
        })
        .each(PADS, |figure, at| figure.pad(at, (32., 28.), inks.front))
        .line("M10 90H190", 12., inks.front);
    let figure = match last_leg {
        // The part after the pointer isn't laid by the next click.
        true => figure
            .line("M190 90H300", 12., inks.front.opacity(0.35))
            .line("M190 90H300", 8., inks.board),
        false => figure.line("M190 90H300", 12., inks.front),
    };
    figure.disc((190., 90.), 4., inks.lit)
}

/// The note at the pointer, and the gauge of its length.
pub(crate) fn heads_up(inks: &Inks, shown: bool, gauge: bool) -> Figure {
    let figure =
        Figure::board(inks)
            .line("M20 150H130L200 80H296", 12., inks.front)
            .pad((296., 80.), (24., 30.), inks.front);
    let figure = match shown {
        true => figure
            .block((14., 12.), (150., 62.), 4., inks.panel, Some((1., inks.line)))
            .written("SWDIO", (24., 27.), 13., inks.ink, Align::Left)
            .written("0.20 mm, F.Cu", (24., 44.), 12., inks.dim, Align::Left)
            .written("14.2 mm", (24., 61.), 12., inks.dim, Align::Left),
        false => figure,
    };
    figure.when(gauge, |figure| {
        // It has its place in the note, and one of its own without it.
        let (x, y) = if shown { (82., 58.) } else { (24., 30.) };
        figure
            .block((x, y), (72., 6.), 1., inks.dim.opacity(0.4), None)
            .block((x + 24., y), (30., 6.), 1., inks.ok, None)
            .line(format!("M{} {}v14", x + 36., y - 4.), 2., inks.lit)
    })
}

/// What a track does where something is in its way.
pub(crate) fn at_obstacle(inks: &Inks, mode: Mode) -> Figure {
    let figure = Figure::tile(inks);
    let other = |figure: Figure, y: f32, high: f32| figure.pad((52., y), (20., high), inks.back);
    match mode {
        Mode::WalkAround => other(figure, 22., 20.).line("M6 40H24L32 46H62L90 14", 5., inks.front),
        Mode::Push => {
            other(figure, 47., 14.)
                .line("M6 22H90", 5., inks.front)
                .line("M52 29V36M49 33L52 36L55 33", 1.5, inks.lit)
        }
        Mode::Stop => other(figure, 28., 20.)
            .line("M6 28H34", 5., inks.front)
            .line("M39 14V42", 2., inks.lit),
        Mode::Mark => other(figure, 28., 20.).line("M6 28H90", 5., inks.front).block(
            (40., 16.),
            (24., 24.),
            1.,
            super::NONE,
            Some((2., inks.err)),
        ),
    }
}

pub(crate) fn track_corner(inks: &Inks, corners: Corners) -> Figure {
    let path = match corners {
        Corners::FortyFive => "M8 46H36L66 14H88",
        Corners::Rounded => "M8 46H30Q42 46 49 32Q56 14 70 14H88",
        Corners::Ninety => "M8 46H48V14H88",
        Corners::Free => "M8 46L88 14",
    };
    Figure::tile(inks).line(path, 7., inks.front)
}

/// Which layers a new via joins, on a board cut through.
pub(crate) fn via_kind(inks: &Inks, through: Through) -> Figure {
    let layers = [8., 21., 34., 47.];
    let last = inks.layers.len() - 1;
    let figure = Figure::tile(inks).each(layers.into_iter().enumerate(), |figure, (i, y)| {
        let ink = [inks.front, inks.layers[1], inks.layers[2.min(last)], inks.back][i];
        figure.line(format!("M6 {y}H90"), 3., ink)
    });
    match through {
        Through::All => figure.line("M48 8V47", 7., inks.lit),
        Through::Between => figure.line("M48 21V34", 7., inks.lit),
        Through::Micro => figure.area("M40 7H56L52 22H44z", inks.lit),
    }
}

/// What makes a track longer.
pub(crate) fn tuning_bends(inks: &Inks, style: Style) -> Figure {
    let path = match style {
        Style::Accordion => "M6 28H14V12H26V44H38V12H50V44H62V12H74V28H90",
        Style::Trombone => "M6 44H70V32H20V20H70V10H90",
        Style::Sawtooth => "M6 44H12L22 24H28L38 44H46L56 24H62L72 44H90",
    };
    Figure::tile(inks).line(path, 4., inks.front)
}

/// Both tracks of a pair made longer, or one of them to match the other.
pub(crate) fn tuned_pair(inks: &Inks, skew: bool) -> Figure {
    let (one, other) = match skew {
        false => ("M6 20H20V8H34V20H54V8H68V20H90", "M6 32H24V20H30V32H58V20H64V32H90"),
        true => ("M6 24H90", "M6 34H30L34 42H40L44 34H52L56 42H62L66 34H90"),
    };
    Figure::tile(inks)
        .line(one, 3.5, inks.front)
        .line(other, 3.5, inks.back)
}

/// A part that was moved, with or without its tracks.
pub(crate) fn moved_part(inks: &Inks, follows: bool) -> Figure {
    let was = inks.dim.opacity(0.4);
    let figure = Figure::board(inks)
        .pad((90., 60.), (26., 26.), was)
        .pad((90., 110.), (26., 26.), was);
    let figure = match follows {
        true => figure.line("M180 60H230L270 40H310M180 110H230L270 130H310", 8., inks.front),
        false => figure
            .line(
                "M90 60H110M180 40H310M90 110H110M180 130H310",
                8.,
                inks.front.opacity(0.6),
            )
            .line("M110 60H140L180 40M110 110H140L180 130", 8., inks.front.opacity(0.6))
            .dashes("M180 60H104M180 110H104", 1.5, inks.lit),
    };
    figure
        .pad((180., 60.), (26., 26.), inks.front)
        .pad((180., 110.), (26., 26.), inks.front)
        .line("M106 85H156M149 80L156 85L149 90", 1.5, inks.lit)
}
