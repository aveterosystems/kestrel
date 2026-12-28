//! The room a part takes up on the board: its pads and what is drawn of it, without its texts.

use ecad_model::{Board, Footprint, LayerId, LayerKind, Placement, Rect, Side};
use ecad_rules::shape::{Core, Outline, Part, drawing, pad};

pub(super) struct Body {
    pub side: Side,
    /// Whether something is to be said of it.
    pub has_caption: bool,
    /// A box that is turned as the part is.
    pub outline: Outline,
    /// What is seen of it from the other side.
    pads: Rect,
}

impl Body {
    pub fn of(board: &Board, f: &Footprint) -> Self {
        let own = Placement::default();
        let is_drawn = |layer: LayerId| {
            let kind = board.layers.get(layer.0 as usize).map(|l| l.kind);
            matches!(kind, Some(LayerKind::Silk | LayerKind::Fab))
        };
        let drawn = f.shapes.iter().filter(|s| is_drawn(s.layer));
        let drawn = drawn.flat_map(|s| drawing(s, &own));
        let pads = |place: &Placement| {
            let pads = f.pads.iter().flat_map(|p| pad(p, place, 0));
            pads.fold(Rect::EMPTY, |all, part| all.union(part.bounds()))
        };
        let bounds = drawn.fold(pads(&own), |all, part| all.union(part.bounds()));
        let outline = match bounds.is_empty() {
            true => Part::new(Core::Point(f.place.at), 0.0),
            false => {
                let corners = corners(&bounds).map(|p| f.place.apply(p));
                Part::area(vec![corners.to_vec()], 0.0)
            }
        };
        Self {
            side: f.side,
            has_caption: false,
            outline: Outline::new(vec![outline]),
            pads: pads(&f.place),
        }
    }

    /// The room it takes up on a layer.
    pub fn on(&self, board: &Board, layer: LayerId) -> Rect {
        let is_its = board.layers.get(layer.0 as usize).is_none_or(|l| l.side == self.side);
        if is_its || self.pads.is_empty() {
            self.outline.bounds
        } else {
            self.pads
        }
    }
}

fn corners(r: &Rect) -> [ecad_model::Point; 4] {
    let point = ecad_model::Point::new;
    [r.min, point(r.max.x, r.min.y), r.max, point(r.min.x, r.max.y)]
}

/// An upright box as an outline.
pub(super) fn boxed(r: &Rect) -> Outline {
    Outline::new(vec![Part::area(vec![corners(r).to_vec()], 0.0)])
}
