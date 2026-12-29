//! Units, grids, where coordinates count from, and how the window looks.

use ecad_model::Nm;
use gpui::SharedString;

use super::{Align, Figure, Inks, inks::LAYERS};
use crate::{grids::MeasuredFrom, settings::Unit};

/// Two pads 2.54 mm apart with a ruler under them.
pub(crate) fn units(inks: &Inks, unit: Unit) -> Figure {
    let (words, major) = match unit {
        Unit::Mm => ("2.54 mm", 10),
        Unit::Mil => ("100 mil", 4),
    };
    let ruler: String = (0..29)
        .map(|n| format!("M{} 160v{}", 20 + n * 10, if n % major == 0 { -10 } else { -5 }))
        .collect();
    Figure::board(inks)
        .grid(16.)
        .line("M80 70H240", 12., inks.front)
        .pad((80., 70.), (30., 38.), inks.front)
        .pad((240., 70.), (30., 38.), inks.front)
        .reach("unit", "M80 94V126M240 94V126")
        .dimension("unit", (80., 118.), (240., 118.))
        .figure(words, (160., 134.))
        .line(format!("M20 160H300{ruler}"), 1., inks.dim)
}

/// A track that ends on a point of the grid, and the step to the next one.
pub(crate) fn board_grid(inks: &Inks, step: Nm, words: impl Into<SharedString>) -> Figure {
    let step = ((step as f32 / 1e6).sqrt() * 42.).clamp(7., 56.);
    let on_grid = |near: f32| step / 2. + step * (near / step).round();
    let (x, y) = (on_grid(140.), on_grid(70.));
    Figure::board(inks)
        .grid(step)
        .line(format!("M20 {y}H{x}"), 8., inks.front)
        .line(format!("M{} {y}h28M{x} {}v28", x - 14., y - 14.), 1.5, inks.lit)
        .dimension("boardGrid", (x, y + 30.), (x + step, y + 30.))
        .figure(words, (x + step / 2., y + 50.))
}

/// The page, the board on it, and the place that counts as zero.
pub(crate) fn measured_from(inks: &Inks, from: MeasuredFrom) -> Figure {
    let (x, y) = match from {
        MeasuredFrom::Page => (14., 12.),
        MeasuredFrom::Grid => (92., 132.),
        MeasuredFrom::Drill => (252., 44.),
    };
    Figure::board(inks)
        .block((14., 12.), (292., 156.), 0., inks.board, Some((1., inks.grid)))
        .block((92., 44.), (160., 88.), 6., inks.board, Some((1.5, inks.edge)))
        .pad((190., 78.), (14., 14.), inks.front)
        .dashes(format!("M{x} {y}H190V78"), 1.5, inks.lit)
        .ring((x, y), 7., 1.5, inks.lit)
        .line(format!("M{} {y}h22M{x} {}v22", x - 11., y - 11.), 1.5, inks.lit)
        .figure(from.title(), (160., 152.))
}

/// A symbol whose pins end on the grid.
pub(crate) fn symbol_grid(inks: &Inks, step: Nm) -> Figure {
    let step = ((step as f32 / 1e6).sqrt() * 30.).clamp(8., 48.);
    Figure::sheet(inks)
        .grid(step)
        .body((108., 36.), (96., 108.))
        .each([60., 90., 120.], |figure, y: f32| {
            figure
                .line(format!("M60 {y}H108M204 {y}H252"), 1.5, inks.symbol)
                .disc((60., y), 3., inks.lit)
                .disc((252., y), 3., inks.lit)
        })
}

/// A net that lights up at once, or bit by bit.
pub(crate) fn motion(inks: &Inks, less: bool) -> Figure {
    let lit = match less {
        true => ["", "h22l30 -40h16", "h22l30 -40h16"],
        false => ["", "h22l12 -16", "h22l30 -40h16"],
    };
    let figure = Figure::board(inks).each(lit.into_iter().enumerate(), |figure, (i, lit)| {
        let x = 14. + i as f32 * 102.;
        let track = format!("M{} 106h22l30 -40h16", x + 12.);
        figure
            .block((x, 40.), (92., 84.), 4., inks.board, Some((1.5, inks.grid)))
            .line(track, 6., inks.front.opacity(0.45))
            .when(!lit.is_empty(), |figure| {
                figure.line(format!("M{} 106{lit}", x + 12.), 7., inks.lit)
            })
    });
    figure.words(
        if less {
            "Lights up at once"
        } else {
            "Light runs along the net"
        },
        (160., 150.),
    )
}

/// A track of each copper layer, one above the other.
pub(crate) fn copper_layers(inks: &Inks, count: usize) -> Figure {
    let count = count.clamp(1, LAYERS);
    let apart = 130. / count as f32;
    // The ones in front are drawn last.
    Figure::board(inks).each((0..count).rev(), |figure, i| {
        let (x, y) = (i as f32 * 8., 34. + i as f32 * apart);
        let track = format!("M{} {y}H{}l24 -14H{}", 40. + x, 150. + x, 300. - x);
        figure
            .line(track, 9., inks.layers[i])
            .written((i + 1).to_string(), (18., y), 12., inks.dim, Align::Middle)
    })
}
