//! The numbers a picture of a sheet is drawn with.

use crate::{
    colour::{Colour, weaker},
    flat::{
        globals::Globals,
        palette::{PALETTE, Palette},
        prims::Class,
    },
    schematic::{SheetScene, SheetView, painter::Shade},
};

pub(super) fn globals(scene: &SheetScene, view: &SheetView, size: [u32; 2]) -> Globals {
    let ratio = view.pixel_ratio;
    // Half the thinnest each kind of line gets, in pixels. Letters may get fainter instead.
    let mut classes = [0.5; 8];
    classes[Class::Track as usize] = 0.55 * ratio;
    classes[Class::Graphic as usize] = 0.505 * ratio;
    classes[Class::Outline as usize] = 0.505 * ratio.max(1.0);
    Globals {
        inset: 0.5,
        classes,
        palette: palette(view),
        ..Globals::seen(&view.camera, scene.origin, size, ratio)
    }
}

/// The colours of a view, by their place in the palette.
fn palette(view: &SheetView) -> [Colour; PALETTE] {
    let t = &view.theme;
    let mut out = [t.ink; PALETTE];
    for (shade, colour) in [
        (Shade::Frame, t.frame),
        (Shade::Zone, t.zone),
        (Shade::Quiet, t.quiet),
        (Shade::Ink, t.ink),
        (Shade::Graphic, t.graphic),
        (Shade::Line, t.line),
        (Shade::Body, t.body),
        (Shade::Wire, t.wire),
        (Shade::Bus, t.bus),
        (Shade::Error, t.error),
        (Shade::Gold, t.gold),
    ] {
        out[shade as usize] = colour;
    }
    for (place, colour) in [
        (Palette::Ground, t.ground),
        (Palette::Gold, t.gold),
        (Palette::Error, t.error),
        (Palette::Added, t.added),
        (Palette::Changed, t.warning),
        (Palette::Action, t.action),
        (Palette::ActionFaint, weaker(t.action, 0.1)),
        (Palette::Faint, t.quiet),
        (Palette::Ink, t.ink),
        (Palette::FlagGlow, weaker(t.error, 0.25)),
    ] {
        out[place as usize] = colour;
    }
    out
}
