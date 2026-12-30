//! Symbols, letters and wires of a schematic.

use ecad_model::Nm;
use ecad_render::SymbolStyle;
use gpui::SharedString;

use super::{Align, Figure, Inks};
use crate::outlines::AreaCorners;

const ZIGZAG: &str = "M70 60l5 -12 10 24 10 -24 10 24 10 -24 10 24 5 -12";

/// A resistor and a capacitor as the standards have them.
pub(crate) fn symbols(inks: &Inks, style: SymbolStyle) -> Figure {
    let ink = inks.symbol;
    let is_american = style == SymbolStyle::American;
    let figure = Figure::sheet(inks).line("M20 60H70M130 60H180M230 24V52M230 66V92M212 52H248", 2.4, ink);
    let figure = match is_american {
        true => figure.line(ZIGZAG, 2.4, ink).line("M212 72q18 -12 36 0", 2.4, ink),
        false => figure
            .block((70., 48.), (60., 24.), 0., inks.body, Some((2.4, ink)))
            .line("M212 66H248", 2.4, ink),
    };
    figure
        .words("R4", (100., 34.))
        .words("10k", (100., 90.))
        .written("C7", (258., 58.), 12., inks.dim, Align::Left)
        .figure(
            match style {
                SymbolStyle::AsDrawn => "As in the file",
                SymbolStyle::European => "IEC 60617",
                SymbolStyle::American => "ANSI Y32.2",
            },
            (160., 146.),
        )
}

/// The letters of the app, or those KiCad draws with lines.
pub(crate) fn lettering(inks: &Inks, kicad: bool) -> Figure {
    let figure = Figure::sheet(inks);
    match kicad {
        true => figure
            .line(
                "M72 110V66L94 110V66M108 92q0 -12 11 -12q11 0 11 12zM108 92q0 18 12 18h9M146 66v36q0 8 8 8M138 80h14",
                3.,
                inks.ink,
            )
            .line(
                "M166 66l14 44 14 -44M206 66v44h8q16 0 16 -22q0 -22 -16 -22z",
                3.,
                inks.ink,
            )
            .words("KiCad's stroke font", (160., 146.)),
        false => figure
            .written("NetVD", (160., 88.), 50., inks.ink, Align::Middle)
            .words("The app's own font", (160., 146.)),
    }
}

/// A wire from one pin to another.
pub(crate) fn wires(inks: &Inks, corners: AreaCorners) -> Figure {
    let wire = match corners {
        AreaCorners::FortyFive => "M86 110H150L200 60H234",
        AreaCorners::Ninety => "M86 110H160V60H234",
        AreaCorners::Free => "M86 110L234 60",
    };
    Figure::sheet(inks)
        .grid(16.)
        .body((30., 50.), (56., 80.))
        .body((234., 40.), (56., 80.))
        .line(wire, 2.5, inks.wire)
        .disc((86., 110.), 4., inks.lit)
        .disc((234., 60.), 4., inks.lit)
}

/// The gap that is left where a wire is broken. Without a length it goes as far as the next corners.
pub(crate) fn wire_gap(inks: &Inks, gap: Option<Nm>, words: impl Into<SharedString>) -> Figure {
    let half = gap.map_or(110., |gap| (gap as f32 / 1e6 * 5.).clamp(9., 80.));
    let (from, to) = (160. - half, 160. + half);
    Figure::sheet(inks)
        .grid(18.)
        .line(format!("M20 81H{from}M{to} 81H300"), 2.5, inks.wire)
        .reach("wireGap", format!("M{from} 88V122M{to} 88V122"))
        .dimension("wireGap", (from, 114.), (to, 114.))
        .figure(words, (160., 140.))
}

/// A part between its supply and its ground, with or without colours of their own, and whether labels say where they
/// go on.
pub(crate) fn net_signs(inks: &Inks, power: bool, elsewhere: bool) -> Figure {
    let (supply, earth) = match power {
        true => (inks.supply, inks.earth),
        false => (inks.wire, inks.wire),
    };
    let wide = if power { 3.5 } else { 2.5 };
    Figure::sheet(inks)
        .grid(16.)
        .body((118., 46.), (84., 80.))
        .line("M118 66H60V36M46 36H74", wide, supply)
        .line("M118 106H60V132M46 132H74M52 138H68M57 144H63", wide, earth)
        .line("M202 86H252", 2.5, inks.wire)
        .written("+3V3", (60., 22.), 12., supply, Align::Middle)
        .written("GND", (60., 162.), 12., earth, Align::Middle)
        .written("SDA", (227., 74.), 12., inks.ink, Align::Middle)
        .when(elsewhere, |figure| {
            figure
                .area("M257 81l6 5l-6 5z", inks.lit)
                .written("Sensors", (266., 86.), 11., inks.told, Align::Left)
        })
}
