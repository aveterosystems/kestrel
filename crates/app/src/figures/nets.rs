//! How nets are coloured on the board, and how one of them stands out.

use gpui::Hsla;

use super::{Align, Figure, Inks, TILE};
use crate::drawings::{net_colours::NetColourMode, seeing::Style};

/// Two nets with colours of their own, on their copper or on what is still to route.
pub(crate) fn net_colours(inks: &Inks, mode: NetColourMode) -> Figure {
    let rows = [(66., inks.net, "D+", -1.), (120., inks.net2, "+3V3", 1.)];
    Figure::board(inks).each(rows, |figure, (y, ink, name, way)| {
        let figure = match mode {
            NetColourMode::Copper => checks(figure.line(format!("M20 {y}H300"), 22., inks.front), y, ink),
            NetColourMode::Ratsnest => figure.line(format!("M20 {y}H120"), 22., inks.front).line(
                format!("M120 {y}L290 {}", y + way * 30.),
                1.5,
                ink,
            ),
            NetColourMode::Off => figure.line(format!("M20 {y}H300"), 22., inks.front),
        };
        figure.written(name, (22., y - 24.), 13., inks.ink, Align::Left)
    })
}

fn checks(figure: Figure, y: f32, ink: Hsla) -> Figure {
    let squares = (0..24)
        .flat_map(|n| [(n, 0), (n, 1)])
        .filter(|(n, row)| (n + row) % 2 == 0);
    figure.each(squares, |figure, (n, row)| {
        let from = (16. + n as f32 * 12., y - 11. + row as f32 * 11.);
        figure.block(from, (12., 11.), 0., ink, None)
    })
}

/// A track in one of the styles, for the choice of them.
pub(crate) fn net_style(inks: &Inks, style: Style) -> Figure {
    const TRACK: &str = "M8 40H34L58 16H88";
    let figure = Figure::tile(inks);
    match style {
        Style::Solid => figure.line(TRACK, 14., inks.net),
        Style::Outline => figure.line(TRACK, 14., inks.net).line(TRACK, 8., inks.front),
        Style::Centre => figure.line(TRACK, 14., inks.front).line(TRACK, 4., inks.net),
        Style::Checks | Style::Stripes => {
            let along = (0..8).map(|n| n as f32 * 10.);
            let figure = figure.line(TRACK, 14., inks.front);
            match style {
                Style::Checks => figure.each(along, |figure, x| {
                    let y = height_at(x + 8.);
                    figure.block((x + 8., y - 7.), (5., 7.), 0., inks.net, None).block(
                        (x + 13., y),
                        (5., 7.),
                        0.,
                        inks.net,
                        None,
                    )
                }),
                _ => figure.each(along, |figure, x| {
                    let y = height_at(x + 8.);
                    figure.line(format!("M{} {}L{} {}", x + 6., y + 5., x + 14., y - 5.), 3., inks.net)
                }),
            }
        }
    }
}

/// How far down the track of a tile is at a place along it.
fn height_at(x: f32) -> f32 {
    debug_assert!(x <= TILE.0);
    40. - (x - 34.).clamp(0., 24.)
}

/// The same nets from afar and from near.
pub(crate) fn from_afar(inks: &Inks, keeps_style: bool) -> Figure {
    const FAR: &str = "M24 60H146M24 84H106";
    let figure = Figure::board(inks);
    let figure = match keeps_style {
        false => figure.line(FAR, 5., inks.net),
        true => figure.line(FAR, 5., inks.front).dashes(FAR, 5., inks.net),
    };
    let squares = (0..9)
        .flat_map(|n| (0..3).map(move |row| (n, row)))
        .filter(|(n, row)| (n + row) % 2 == 0);
    figure
        .block((184., 42.), (117., 39.), 0., inks.front, None)
        .each(squares, |figure, (n, row): (i32, i32)| {
            let from = (184. + n as f32 * 13., 42. + row as f32 * 13.);
            figure.block(from, (13., 13.), 0., inks.net, None)
        })
        .words("Zoomed out", (85., 128.))
        .words("Zoomed in", (242., 128.))
}

/// A selected net among others. `rest` is how strongly those stay, from 0 to 1.
pub(crate) fn selected_net(inks: &Inks, grey: bool, rest: f32, traces: bool) -> Figure {
    let other = if grey { inks.dim } else { inks.front };
    let rest = other.opacity(rest);
    let figure = Figure::board(inks)
        .line("M10 40H310M10 140H110L150 110H310", 12., rest)
        .pad((60., 40.), (30., 28.), rest);
    let figure = match traces {
        true => figure.line("M40 104H120L170 74H280", 16., inks.ink),
        false => figure,
    };
    figure
        .line("M40 104H120L170 74H280", 12., inks.front)
        .pad((40., 104.), (28., 28.), inks.front)
        .pad((280., 74.), (28., 28.), inks.front)
}
