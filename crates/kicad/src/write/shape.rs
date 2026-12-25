//! Drawn lines, arcs, circles, boxes and outlines.

use ecad_model::*;

use super::fragment::Fragment;
use super::fresh::fill_name;
use super::motion::Motion;
use super::points::{change_outline, points_of, pts};
use super::{UNSAVED, Writer};
use crate::values::{first_number, point};
use crate::{Error, Node, number};

/// Whether a word starts one of the drawings of a board or part.
pub(super) fn is_shape(head: &[u8]) -> bool {
    let kinds: [&[u8]; 6] = [b"line", b"arc", b"circle", b"rect", b"poly", b"curve"];
    let kind = head.strip_prefix(b"gr_").or_else(|| head.strip_prefix(b"fp_"));
    kind.is_some_and(|k| kinds.contains(&k))
}

impl Writer<'_> {
    pub fn shape(&self, f: &mut Fragment, node: Node, old: &Shape, new: &Shape) -> Result<(), Error> {
        let known = Shape {
            kind: new.kind.clone(),
            width: new.width,
            fill: new.fill,
            layer: new.layer,
            net: new.net,
            src: new.src,
            ..old.clone()
        };
        if known != *new {
            return Err(UNSAVED);
        }
        if old.kind != new.kind {
            self.outline_of(f, node, old, new)?;
        }
        if old.width != new.width {
            f.setting(
                node.get("stroke").unwrap_or(node),
                "width",
                &["end", "pts", "angle"],
                new.width,
            )?;
        }
        if old.fill != new.fill {
            let fill = format!("(fill {})", fill_name(new.fill));
            match node.get("fill") {
                Some(old) => f.replace(old, &fill)?,
                None => f.insert(node, &["stroke", "width"], &fill)?,
            }
        }
        if old.net != new.net {
            self.names.set_net(f, node, new.net)?;
        }
        self.names.relayer(f, node, old.layer, new.layer)
    }

    fn outline_of(&self, f: &mut Fragment, node: Node, old: &Shape, new: &Shape) -> Result<(), Error> {
        let mut set = |name: &str, p: Point| f.point(node.get(name).ok_or(UNSAVED)?, p);
        match (&old.kind, &new.kind) {
            (ShapeKind::Line { .. }, ShapeKind::Line { start, end }) => {
                set("start", *start)?;
                set("end", *end)
            }
            (ShapeKind::Rect { radius: before, .. }, ShapeKind::Rect { a, b, radius }) if before == radius => {
                set("start", *a)?;
                set("end", *b)
            }
            (
                ShapeKind::Circle {
                    centre: before,
                    radius: r,
                },
                ShapeKind::Circle { centre, radius },
            ) => {
                // The point on it stays where it was on the circle unless the circle grew or shrank.
                let edge = node.get("end").and_then(point).ok_or(UNSAVED)?;
                let edge = if r == radius {
                    edge - *before + *centre
                } else {
                    *centre + Point::new(*radius, 0)
                };
                set("center", *centre)?;
                set("end", edge)
            }
            (ShapeKind::Arc(_), ShapeKind::Arc(arc)) if node.get("mid").is_some() => {
                set("start", arc.start)?;
                set("mid", arc.mid)?;
                set("end", arc.end)
            }
            (ShapeKind::Arc(_), ShapeKind::Arc(_)) => old_arc(f, node, old, new),
            (ShapeKind::Polygon(a), ShapeKind::Polygon(b)) if a.len() == 1 && b.len() == 1 => {
                change_outline(f, node.get("pts").ok_or(UNSAVED)?, &a[0], &b[0])
            }
            (ShapeKind::Bezier(_), ShapeKind::Bezier(points)) => {
                f.replace(node.get("pts").ok_or(UNSAVED)?, &pts(points))
            }
            (ShapeKind::Rect { .. }, ShapeKind::Polygon(rings)) if rings.len() == 1 => {
                box_to_outline(f, node, &rings[0], new.fill)
            }
            _ => Err(UNSAVED),
        }
    }
}

/// An arc from before KiCad 6: its centre, called `start`, then its start, called `end`, and how far it goes.
fn old_arc(f: &mut Fragment, node: Node, old: &Shape, new: &Shape) -> Result<(), Error> {
    let motion = Motion::between(&points_of(old), &points_of(new)).ok_or(UNSAVED)?;
    for list in ["start", "end"].map(|name| node.get(name)) {
        let list = list.ok_or(UNSAVED)?;
        f.point(list, motion.point(point(list).ok_or(UNSAVED)?))?;
    }
    let angle = node.get("angle").ok_or(UNSAVED)?;
    match (angle.arg(0), first_number(angle)) {
        (Some(word), Some(value)) if motion.over => f.replace(word, &number(-value)),
        _ => Ok(()),
    }
}

/// A box can only stand upright, so one that was turned by an odd angle is an outline from then on.
fn box_to_outline(f: &mut Fragment, node: Node, corners: &[Point], fill: Fill) -> Result<(), Error> {
    let head = node.children().next().ok_or(UNSAVED)?;
    f.replace(
        head,
        if node.head().starts_with(b"fp") {
            "fp_poly"
        } else {
            "gr_poly"
        },
    )?;
    let start = node.get("start").ok_or(UNSAVED)?;
    f.replace(start, &pts(corners))?;
    for name in ["end", "radius"] {
        if let Some(n) = node.get(name) {
            f.remove(n)?;
        }
    }
    // Without a word on it an outline is filled and a box is not.
    if node.get("fill").is_none() && fill == Fill::None {
        f.insert(node, &["stroke", "width"], "(fill none)")?;
    }
    Ok(())
}
