//! Dimensions: what they measure, and the lines, arrows and texts that are drawn for them.
//!
//! Ported from `parseDIMENSION` in KiCad's `pcbnew/pcb_io/kicad_sexpr/pcb_io_kicad_sexpr_parser.cpp`.
//! Copyright (C) 2012 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_dimension::{drawn, usual_past};
use ecad_model::*;

use super::items::Items;
use super::reader::{Frame, Reader};
use crate::Node;
use crate::values::{first_length, first_raw, first_text, point};

impl<'a> Reader<'a> {
    pub fn dimension(&self, node: Node<'a>, frame: &Frame, items: &mut Items<'a>) {
        let Some(layer) = self.layers.of_item(node.get("layer"), node, &mut items.notes) else {
            return;
        };
        let Some((start, end, height)) = measured(node) else {
            items.notes.problem("a dimension without two points", node);
            return;
        };
        let Some(kind) = kind(node) else {
            items.notes.unknown(node);
            return;
        };
        let style = style(node);
        let dimension = Dimension {
            kind,
            start,
            end,
            height,
            layer,
            style,
            value: value(node),
            text_place: match integer(node.get("style"), "text_position_mode") {
                Some(1) => TextPlace::Inline,
                Some(2) => TextPlace::Free,
                _ => TextPlace::Outside,
            },
            is_aligned: is_on(node.get("style"), "keep_text_aligned"),
            text: self.dimension_text(node, kind, frame, items),
        };
        let mut all = drawn(&dimension, Some(node.id()));
        if frame.in_footprint {
            let local = |p: &mut Point| *p = frame.local(*p);
            all.shapes.iter_mut().for_each(|shape| match &mut shape.kind {
                ShapeKind::Line { start, end } => [start, end].into_iter().for_each(local),
                ShapeKind::Circle { centre, .. } => local(centre),
                ShapeKind::Polygon(rings) => rings.iter_mut().flatten().for_each(local),
                _ => {}
            });
            all.text.iter_mut().for_each(|text| local(&mut text.at));
        } else if node.get("type").is_some() {
            items.dimensions.push((node.id(), dimension));
        }
        items.shapes.extend(all.shapes);
        items.texts.extend(all.text);
    }

    /// Its text where it is on the board, even when the dimension is in a footprint.
    fn dimension_text(
        &self,
        node: Node<'a>,
        kind: DimensionKind,
        frame: &Frame,
        items: &mut Items<'a>,
    ) -> Option<Text> {
        let text = node.get("gr_text").filter(|_| kind != DimensionKind::Centre)?;
        let value = text.arg(0).map(|v| self.words(v)).unwrap_or_default();
        let on_board = Frame {
            in_footprint: false,
            ..*frame
        };
        let text = self.text(text, value, &on_board, &mut items.notes)?;
        Some(Text {
            src: Some(node.id()),
            ..text
        })
    }
}

/// The two places that are measured, and how far the crossbar is from them.
fn measured(node: Node) -> Option<(Point, Point, Nm)> {
    let height = length(Some(node), "height").unwrap_or(0);
    if node.get("type").is_some() {
        let (start, end) = two_points(node.get("pts")?)?;
        return Some((start, end, height));
    }
    // KiCad 5 stored the lines it drew instead of what was measured.
    let ends = |key: &str| two_points(node.get(key)?.get("pts")?);
    let ((start, _), (end, _)) = (ends("feature1")?, ends("feature2")?);
    let Some((to, from)) = ends("crossbar") else {
        return Some((start, end, height));
    };
    let (up, bar) = (from - start, to - from);
    let distance = from.distance(start).round() as Nm;
    let cross = up.x as f64 * bar.y as f64 - up.y as f64 * bar.x as f64;
    Some((start, end, if cross > 0.0 { -distance } else { distance }))
}

/// `None` for a kind this app does not know.
fn kind(node: Node) -> Option<DimensionKind> {
    Some(match node.get("type").map(first_raw) {
        None | Some(b"aligned") => DimensionKind::Aligned,
        Some(b"orthogonal") => DimensionKind::Orthogonal {
            is_upright: integer(Some(node), "orientation") == Some(1),
        },
        Some(b"radial") => DimensionKind::Radial {
            on: length(Some(node), "leader_length").unwrap_or(0),
        },
        Some(b"leader") => DimensionKind::Leader {
            frame: match integer(node.get("style"), "text_frame") {
                Some(1) => TextBorder::Box,
                Some(2) => TextBorder::Circle,
                _ => TextBorder::None,
            },
        },
        Some(b"center") => DimensionKind::Centre,
        Some(_) => return None,
    })
}

fn style(node: Node) -> DimensionStyle {
    let style = node.get("style");
    let arrow = length(style, "arrow_length").unwrap_or(1_270_000);
    let direction = style.and_then(|style| style.get("arrow_direction"));
    let line_width = match style {
        Some(_) => length(style, "thickness"),
        None => length(Some(node), "width"),
    };
    DimensionStyle {
        line_width: line_width.unwrap_or(MM / 5),
        arrow,
        is_inward: direction.is_some_and(|direction| direction.has("inward")),
        gap: length(style, "extension_offset").unwrap_or(0),
        past: length(style, "extension_height").unwrap_or_else(|| usual_past(arrow)),
    }
}

fn value(node: Node) -> DimensionValue {
    let format = node.get("format");
    let words = |key: &str| format.and_then(|format| format.get(key)).map(first_text);
    DimensionValue {
        said: words("override_value"),
        prefix: words("prefix").unwrap_or_default(),
        suffix: words("suffix").unwrap_or_default(),
        unit: match integer(format, "units") {
            Some(0) => Some(DimensionUnit::Inches),
            Some(1) => Some(DimensionUnit::Mils),
            Some(2) => Some(DimensionUnit::Millimetres),
            _ => None,
        },
        unit_shown: match integer(format, "units_format") {
            Some(0) => UnitShown::No,
            Some(2) => UnitShown::InBrackets,
            _ => UnitShown::Plain,
        },
        precision: integer(format, "precision")
            .and_then(|n| u8::try_from(n).ok())
            .unwrap_or(4),
        is_short: is_on(format, "suppress_zeroes"),
    }
}

fn length(node: Option<Node>, key: &str) -> Option<Nm> {
    node?.get(key).and_then(first_length)
}

fn integer(node: Option<Node>, key: &str) -> Option<i64> {
    node?.get(key)?.arg(0)?.integer()
}

/// Whether a setting that is a word of its own in older files is on.
fn is_on(node: Option<Node>, key: &str) -> bool {
    let setting = node.and_then(|node| node.args().find(|n| n.word() == key.as_bytes()));
    setting.is_some_and(Node::is_on)
}

fn two_points(pts: Node) -> Option<(Point, Point)> {
    Some((point(pts.arg(0)?)?, point(pts.arg(1)?)?))
}
