//! The board's outline with its cut-outs, joined from the lines drawn on its edge.

use ecad_model::{Board, LayerId, LayerKind, Point};

use crate::image::{Ink, TOLERANCE, marks, twice_area};
use crate::options::Options;

/// Ends closer than this meet.
const REACH: i64 = 10_000;

/// Closed rings from the edge's lines, joined end to end, the largest first: the outline, then its cut-outs.
pub(crate) fn rings(board: &Board, options: &Options) -> Option<Vec<Vec<Point>>> {
    let edge = board.layers.iter().position(|l| l.kind == LayerKind::Edge)?;
    let (marks, _) = marks(board, LayerId(edge as u8), options);
    let (mut closed, mut open) = (vec![], vec![]);
    for mark in marks {
        let line = match mark.ink {
            Ink::Line { start, end, .. } => vec![start, end],
            Ink::Arc { arc, .. } => arc.flatten(TOLERANCE),
            Ink::Region(mut rings) if !rings.is_empty() => rings.swap_remove(0),
            _ => continue,
        };
        if line.len() > 2 && meets(line[0], line[line.len() - 1]) {
            closed.push(line);
        } else {
            open.push(line);
        }
    }
    closed.extend(chains(open)?);
    closed.sort_by_key(|ring| std::cmp::Reverse(twice_area(ring).abs()));
    (!closed.is_empty()).then_some(closed)
}

/// Joins open lines into rings. `None` when one of them leads nowhere.
fn chains(mut open: Vec<Vec<Point>>) -> Option<Vec<Vec<Point>>> {
    let mut rings = vec![];
    while let Some(mut ring) = open.pop() {
        loop {
            let end = *ring.last()?;
            if ring.len() > 2 && meets(end, ring[0]) {
                break;
            }
            let next = open
                .iter()
                .position(|l| meets(l[0], end) || meets(*l.last().unwrap_or(&l[0]), end))?;
            let mut line = open.swap_remove(next);
            if !meets(line[0], end) {
                line.reverse();
            }
            ring.extend(line.into_iter().skip(1));
        }
        ring.pop();
        rings.push(ring);
    }
    Some(rings)
}

fn meets(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() <= REACH && (a.y - b.y).abs() <= REACH
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_in_any_order_and_direction_close_into_a_ring() {
        let p = |x: i64, y: i64| Point::new(x * 1_000_000, y * 1_000_000);
        let lines = vec![
            vec![p(0, 0), p(10, 0)],
            vec![p(10, 10), p(10, 0)],
            vec![p(0, 10), p(0, 0)],
            vec![p(10, 10), p(0, 10)],
        ];
        let rings = chains(lines).unwrap();
        assert_eq!(rings.len(), 1);
        assert_eq!(rings[0].len(), 4);
        assert!(
            chains(vec![vec![p(0, 0), p(10, 0)]]).is_none(),
            "an open line has no inside"
        );
    }
}
