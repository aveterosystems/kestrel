//! The words KiCad has for the kinds of things, as rules compare them.

use ecad_model::{Fill, LineStyle, PadJoin, PadKind, PadShape, PadUse, ShapeKind, ViaKind};

use crate::Item;

/// KiCad's names for the kinds of item. A teardrop counts as a track.
pub(super) fn item(item: Item) -> &'static str {
    match item {
        Item::Track(_) => "Track",
        Item::Via(_) | Item::ViaHole(_) => "Via",
        Item::Pad(..) | Item::PadHole(..) => "Pad",
        Item::Zone(z, _) if z.teardrop => "Track",
        Item::Zone(..) => "Zone",
        Item::Shape(..) => "Graphic",
        Item::Text(..) => "Text",
        Item::Footprint(_) => "Footprint",
    }
}

pub(super) fn via_kind(kind: ViaKind) -> &'static str {
    match kind {
        ViaKind::Through => "Through",
        ViaKind::Blind => "Blind",
        ViaKind::Buried => "Buried",
        ViaKind::Micro => "Micro",
    }
}

pub(super) fn pad_kind(kind: PadKind) -> &'static str {
    match kind {
        PadKind::Through => "Through-hole",
        PadKind::Smd => "SMD",
        PadKind::Edge => "Edge connector",
        PadKind::Unplated => "NPTH, mechanical",
    }
}

pub(super) fn line_style(style: LineStyle) -> &'static str {
    match style {
        LineStyle::Solid => "Solid",
        LineStyle::Dash => "Dashed",
        LineStyle::Dot => "Dotted",
        LineStyle::DashDot => "Dash-Dot",
        LineStyle::DashDotDot => "Dash-Dot-Dot",
    }
}

pub(super) fn fill(fill: Fill) -> &'static str {
    match fill {
        Fill::None => "None",
        Fill::Solid => "Solid",
        Fill::Hatch => "Hatch",
        Fill::ReverseHatch => "Reverse Hatch",
        Fill::CrossHatch => "Cross-hatch",
    }
}

pub(super) fn shape(kind: &ShapeKind) -> &'static str {
    match kind {
        ShapeKind::Line { .. } => "Segment",
        ShapeKind::Arc(_) => "Arc",
        ShapeKind::Circle { .. } => "Circle",
        ShapeKind::Rect { .. } => "Rectangle",
        ShapeKind::Polygon(_) => "Polygon",
        ShapeKind::Bezier(_) => "Bezier",
    }
}

pub(super) fn pad_shape(shape: &PadShape) -> &'static str {
    match shape {
        PadShape::Circle => "Circle",
        PadShape::Rect => "Rectangle",
        PadShape::Oval => "Oval",
        PadShape::Trapezoid { .. } => "Trapezoid",
        PadShape::RoundRect { .. } => "Rounded rectangle",
        PadShape::Chamfered { .. } => "Chamfered rectangle",
        PadShape::Custom { .. } => "Custom",
    }
}

pub(super) fn pad_use(used_as: PadUse) -> &'static str {
    match used_as {
        PadUse::Plain => "None",
        PadUse::Bga => "BGA pad",
        PadUse::GlobalFiducial => "Fiducial, global to board",
        PadUse::LocalFiducial => "Fiducial, local to footprint",
        PadUse::TestPoint => "Test point pad",
        PadUse::Heatsink => "Heatsink pad",
        PadUse::Castellated => "Castellated pad",
        PadUse::Mechanical => "Mechanical pad",
        PadUse::PressFit => "Press-fit pad",
    }
}

pub(super) fn join(join: PadJoin) -> &'static str {
    match join {
        PadJoin::Spokes => "Thermal reliefs",
        PadJoin::Solid => "Solid",
        PadJoin::None => "None",
        PadJoin::SpokesOnHoles => "Thermal reliefs for PTH",
    }
}
