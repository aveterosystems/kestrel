//! Which of the copper areas that lie over each other is filled first. The smaller one is, or the plane it lies in would
//! take its place, and KiCad reports areas of the same priority that meet as an error (`zones_intersect`).

use std::sync::Arc;

use ecad_model::{Board, Point, Rect, Zone};

use super::{AreaSetting, Command, New, Setting, small_pads::join_gently};
use crate::Item;

/// Adds a new area with a priority above those it lies in or meets, and lifts those that lie in it above it. The
/// pads of small parts in it get narrow spokes. The commands are one step. What comes last adds the area.
pub fn add_area(board: &Board, new: New) -> Vec<Command> {
    let New::Zone(mut zone) = new else {
        return vec![Command::Add(vec![new])];
    };
    if zone.keepout.is_some() {
        return vec![Command::Add(vec![New::Zone(zone)])];
    }
    let own = extent(&zone);
    let others = (0..).zip(board.zones.iter()).filter(|(_, other)| meets(&zone, other));
    let (inside, round): (Vec<_>, Vec<_>) = others.partition(|(_, other)| lies_in(&extent(other), &own));
    let above = round.iter().map(|(_, other)| other.priority + 1).max();
    let priority = zone.priority.max(above.unwrap_or(0));
    Arc::make_mut(&mut zone).priority = priority;
    // All go up by the same, so that they keep their order.
    let lowest = inside.iter().map(|(_, other)| other.priority).min();
    let by = lowest.map_or(0, |lowest| (priority + 1).saturating_sub(lowest));
    let lifted = inside.iter().filter(|_| by > 0).map(|(n, other)| Command::Set {
        items: vec![Item::Zone(*n)],
        to: Setting::Area(AreaSetting::Priority(other.priority + by)),
    });
    let pads = join_gently(board, &zone);
    lifted
        .chain(pads)
        .chain([Command::Add(vec![New::Zone(zone)])])
        .collect()
}

/// Whether two areas of different nets want the same copper, going by the boxes round them.
fn meets(zone: &Zone, other: &Zone) -> bool {
    other.keepout.is_none()
        && !other.teardrop
        && other.net != zone.net
        && zone.layers.iter().any(|layer| other.layers.contains(layer))
        && extent(zone).intersects(&extent(other))
}

/// Whether a box lies in another that is larger. Of two of the same size neither does.
fn lies_in(inner: &Rect, outer: &Rect) -> bool {
    inner != outer && outer.contains(inner.min) && outer.contains(inner.max)
}

fn extent(zone: &Zone) -> Rect {
    Rect::around(zone.outline.iter().flatten().copied().collect::<Vec<Point>>())
}

#[cfg(test)]
mod tests {
    use ecad_model::{LayerId, LayerSet, NetId, mm};

    use super::*;

    fn area(net: u32, layer: u8, from: f64, to: f64) -> New {
        let at = |x, y| Point::new(mm(x), mm(y));
        let ring = vec![at(from, from), at(to, from), at(to, to), at(from, to)];
        New::area(LayerSet::from_iter([LayerId(layer)]), NetId(net), ring, None)
    }

    /// The priorities of all areas after each was added in turn.
    fn priorities(areas: impl IntoIterator<Item = New>) -> Vec<u32> {
        let mut board = Board::default();
        for new in areas {
            for command in add_area(&board, new) {
                match command {
                    Command::Add(new) => {
                        let New::Zone(zone) = &new[0] else { panic!() };
                        Arc::make_mut(&mut board.zones).push(zone.clone());
                    }
                    Command::Set {
                        items,
                        to: Setting::Area(AreaSetting::Priority(to)),
                    } => {
                        let [Item::Zone(n)] = items[..] else { panic!() };
                        Arc::make_mut(&mut Arc::make_mut(&mut board.zones)[n as usize]).priority = to;
                    }
                    _ => panic!(),
                }
            }
        }
        board.zones.iter().map(|zone| zone.priority).collect()
    }

    #[test]
    fn the_smaller_area_goes_first_whichever_was_drawn_first() {
        assert_eq!(priorities([area(1, 0, 0., 50.), area(2, 0, 10., 20.)]), [0, 1]);
        assert_eq!(priorities([area(2, 0, 10., 20.), area(1, 0, 0., 50.)]), [1, 0]);
        // One within one within a plane that comes last.
        let nested = [area(2, 0, 10., 30.), area(3, 0, 15., 20.), area(1, 0, 0., 50.)];
        assert_eq!(priorities(nested), [1, 2, 0]);
    }

    #[test]
    fn areas_that_do_not_compete_keep_the_usual_priority() {
        assert_eq!(priorities([area(1, 0, 0., 50.), area(1, 0, 10., 20.)]), [0, 0]);
        assert_eq!(priorities([area(1, 0, 0., 50.), area(2, 1, 10., 20.)]), [0, 0]);
        assert_eq!(priorities([area(1, 0, 0., 10.), area(2, 0, 20., 30.)]), [0, 0]);
    }
}
