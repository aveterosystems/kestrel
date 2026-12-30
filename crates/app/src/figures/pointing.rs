//! What the wheel and two fingers do.

use super::{Figure, Inks};
use crate::settings::{Pointing, Scrolling};

/// A mouse with its wheel turned up, and what that does.
pub(crate) fn mouse(inks: &Inks, now: &Pointing) -> Figure {
    let figure = Figure::board(inks)
        .block((60., 26.), (68., 120.), 34., inks.body, Some((1.5, inks.symbol)))
        .line("M60 78H128M94 26V78", 1.5, inks.symbol)
        .block((89., 40.), (10., 24.), 5., inks.lit, None)
        .line("M94 20V6M90 11L94 6L98 11", 1.5, inks.lit);
    match (now.wheel, now.reversed) {
        (Scrolling::Zooms, false) => zoomed(figure, inks, 226., true).words("Zooms in", (226., 152.)),
        (Scrolling::Zooms, true) => zoomed(figure, inks, 226., false).words("Zooms out", (226., 152.)),
        (Scrolling::Moves, _) => moved(figure, inks, 226.).words("Pans", (226., 152.)),
    }
}

/// Two fingers on a trackpad.
pub(crate) fn trackpad(inks: &Inks, now: Scrolling) -> Figure {
    let figure = Figure::board(inks)
        .block((30., 36.), (124., 96.), 10., inks.body, Some((1.5, inks.symbol)))
        .disc((78., 98.), 10., inks.lit)
        .disc((106., 92.), 10., inks.lit)
        .line(
            "M78 80V54M74 60L78 54L82 60M106 74V48M102 54L106 48L110 54",
            1.5,
            inks.lit,
        );
    match now {
        Scrolling::Moves => moved(figure, inks, 236.).words("Pans", (236., 152.)),
        Scrolling::Zooms => zoomed(figure, inks, 236., true).words("Zooms", (236., 152.)),
    }
}

/// How much bigger the drawing gets with each turn of the wheel. `speed` goes from 0 to 1.
pub(crate) fn zoom_speed(inks: &Inks, speed: f32) -> Figure {
    let figure = Figure::board(inks).each(0..5, |figure, turn| {
        let by = 1. + turn as f32 * (0.15 + speed * 0.75);
        let (wide, high) = (36. * by, 24. * by);
        let is_last = turn == 4;
        let edge = match is_last {
            true => (3., inks.front),
            false => (1., inks.dim.opacity(0.6)),
        };
        let from = (160. - wide / 2., 78. - high / 2.);
        figure.block(from, (wide, high), 2., super::NONE, Some(edge))
    });
    figure.words("Four turns of the wheel", (160., 160.))
}

/// A pad with its former size inside or around it.
fn zoomed(figure: Figure, inks: &Inks, x: f32, bigger: bool) -> Figure {
    let (was, now) = if bigger { (34., 76.) } else { (76., 34.) };
    let figure = figure.pad((x, 84.), (now, now), inks.front);
    let from = (x - was / 2., 84. - was / 2.);
    figure.block(from, (was, was), 2., super::NONE, Some((1.5, inks.dim)))
}

/// A pad with where it was before.
fn moved(figure: Figure, inks: &Inks, x: f32) -> Figure {
    figure
        .block((x - 22., 88.), (44., 40.), 2., super::NONE, Some((1.5, inks.dim)))
        .pad((x, 60.), (44., 40.), inks.front)
        .line(format!("M{x} 124V88M{} 94L{x} 88L{} 94", x - 4., x + 4.), 1.5, inks.lit)
}
