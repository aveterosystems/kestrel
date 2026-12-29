//! The window of the app, small, for what is about its parts.

use super::{FIELD, Figure, Inks};

/// What a small window shows. `lit` is the part that is marked.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SmallWindow {
    pub panels: usize,
    pub table: bool,
    pub tools: usize,
    pub tool_names: bool,
    /// How many facts there are at the foot.
    pub foot: usize,
    pub compact: bool,
    /// Two drawings, one above the other if it says so.
    pub two: Option<bool>,
    pub lit: Part,
}

/// A part of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    None,
    Tools,
    Panels,
    Table,
    Foot,
}

impl Default for SmallWindow {
    fn default() -> Self {
        Self {
            panels: 2,
            table: false,
            tools: 7,
            tool_names: false,
            foot: 3,
            compact: false,
            two: None,
            lit: Part::None,
        }
    }
}

const RIGHT: f32 = 312.;
const TOP: f32 = 34.;

pub(crate) fn window(inks: &Inks, with: SmallWindow) -> Figure {
    let right = if with.panels > 0 { 238. } else { RIGHT };
    let foot = if with.table { 124. } else { 164. };
    let mut figure = Figure::on(inks, FIELD, inks.panel);
    figure = figure
        .block((8., 7.), (64., 8.), 2., inks.line, None)
        .block((236., 7.), (76., 8.), 2., inks.line, None);
    figure = drawings(figure, inks, with.two, (8., TOP), (right - 8., foot - TOP));
    let ink = |part: Part| {
        if with.lit == part {
            inks.lit
        } else {
            inks.dim.opacity(0.5)
        }
    };
    let (wide, apart) = if with.tool_names { (18., 22.) } else { (8., 13.) };
    // As many as fit over the drawing.
    let fit = ((right - 12.) / apart) as usize;
    for n in 0..with.tools.min(fit) {
        figure = figure.block((12. + n as f32 * apart, 21.), (wide, 8.), 2., ink(Part::Tools), None);
    }
    let shown = with.panels.min(6);
    for n in 0..shown {
        let high = (142. - (shown - 1) as f32 * 4.) / shown as f32;
        let from = (242., 22. + n as f32 * (high + 4.));
        figure = list(figure, inks, from, (70., high), with.compact, with.lit == Part::Panels);
    }
    if with.table {
        let size = (right - 8., 36.);
        figure = list(figure, inks, (8., 128.), size, true, with.lit == Part::Table);
    }
    for n in 0..with.foot.min(7) {
        figure = figure.block((8. + n as f32 * 43., 169.), (32., 5.), 2., ink(Part::Foot), None);
    }
    figure
}

/// The drawing in the middle, or two of them.
fn drawings(figure: Figure, inks: &Inks, two: Option<bool>, (x, y): (f32, f32), (wide, high): (f32, f32)) -> Figure {
    match two {
        None => board(figure, inks, (x, y), (wide, high)),
        Some(true) => {
            let high = (high - 4.) / 2.;
            let figure = sheet(figure, inks, (x, y), (wide, high));
            board(figure, inks, (x, y + high + 4.), (wide, high))
        }
        Some(false) => {
            let wide = (wide - 4.) / 2.;
            let figure = sheet(figure, inks, (x, y), (wide, high));
            board(figure, inks, (x + wide + 4., y), (wide, high))
        }
    }
}

fn board(figure: Figure, inks: &Inks, (x, y): (f32, f32), (wide, high): (f32, f32)) -> Figure {
    let rise = high * 0.3;
    let track = format!(
        "M{} {}h{}l{rise} -{rise}H{}",
        x + 8.,
        y + high * 0.7,
        wide * 0.25,
        x + wide - 8.
    );
    figure
        .block((x, y), (wide, high), 2., inks.board, None)
        .line(track, 3., inks.front)
        .block(
            (x + wide * 0.65, y + high * 0.62),
            ((wide * 0.2).min(18.), high * 0.2),
            1.,
            inks.front,
            None,
        )
}

fn sheet(figure: Figure, inks: &Inks, (x, y): (f32, f32), (wide, high): (f32, f32)) -> Figure {
    let wire = format!(
        "M{} {}H{}V{}H{}",
        x + 8.,
        y + high * 0.5,
        x + wide * 0.4,
        y + high * 0.25,
        x + wide - 8.
    );
    figure
        .block((x, y), (wide, high), 2., inks.sheet, None)
        .line(wire, 1.5, inks.wire)
        .body((x + wide * 0.35, y + high * 0.5), (wide * 0.3, high * 0.3))
}

/// A list with its rows.
fn list(
    figure: Figure,
    inks: &Inks,
    (x, y): (f32, f32),
    (wide, high): (f32, f32),
    compact: bool,
    is_lit: bool,
) -> Figure {
    let apart = if compact { 7. } else { 11. };
    let edge = if is_lit { (1.5, inks.lit) } else { (1., inks.line) };
    let count = ((high - 6.) / apart).max(0.) as usize;
    let figure = figure.block((x, y), (wide, high), 2., inks.panel, Some(edge));
    figure.each(0..count, |figure, n| {
        let share = [0.8, 0.6, 0.9, 0.5][n % 4];
        let from = (x + 5., y + 6. + n as f32 * apart);
        figure.block(from, ((wide - 10.) * share, 3.), 1., inks.dim.opacity(0.35), None)
    })
}
