//! Which of several layouts to take. No estimate of a layout says well enough how it routes, so the router has a short go
//! at each. The one with the fewest connections open counts, and among those the one with the shortest tracks and fewest
//! vias, which is the tidiest to look at as well.

use std::sync::Arc;
use std::time::{Duration, Instant};

use ecad_model::{Board, NetId, Nm};
use ecad_nets::is_ground;
use ecad_place::Layout;
use ecad_route::{ManyOptions, Rough, Watch, World, rough_route};

use super::left_behind;
use crate::{Run, kinds::route_nets::usually};

/// So many searches are made at most, and so many layouts of each compared. The best of a search is often only its
/// second or third to route. The measures are in `docs/PLACEMENT.md`.
pub(super) const SEARCHES: usize = 3;
pub(super) const OF_EACH: usize = 4;
/// After so long no more are begun, and the best so far counts.
const LONGEST: Duration = Duration::from_secs(300);

/// Overlaps, then connections open and needs missed, then what the tracks cost. Less is better.
type Worth = (usize, usize, Nm);

/// The best of several layouts, of which those of the `first` search are there already. `another` makes the n-th search,
/// told whether anything stays open so far, and `missed` counts the needs that a layout misses. `None` when it was stopped.
pub(super) fn easiest(
    first: Vec<Layout>,
    run: &Run,
    missed: impl Fn(&Layout) -> usize,
    another: impl Fn(usize, bool) -> Vec<Layout>,
) -> Option<Layout> {
    let until = Instant::now() + LONGEST;
    let is_over = || run.watch.is_stopped() || Instant::now() > until;
    let mut best: Option<(Worth, Layout)> = None;
    let mut next = first;
    for search in 1..=SEARCHES {
        // One at a time, as a go of the router uses all the cores, and all the memory that it may have.
        for (n, layout) in next.into_iter().enumerate() {
            if best.is_some() && is_over() {
                break;
            }
            run.watch
                .tell(format!("trying to route layout {}", (search - 1) * OF_EACH + n + 1));
            // A need that isn't met is as bad as a connection that stays open.
            let (open, cost) =
                roughly(&layout, run).map_or((usize::MAX, 0), |rough| (rough.open + missed(&layout), rough.cost));
            let worth = (layout.measures.overlaps, open, cost);
            if std::env::var("ZZ_ALL").is_ok() {
                let board = run.world.board();
                let places = layout.places.iter().map(|p| {
                    let (at, angle) = (p.place.at, p.place.angle);
                    format!(
                        "[\"{}\",{},{},{angle}]",
                        board.footprints[p.part as usize].reference(),
                        at.x,
                        at.y
                    )
                });
                let m = &layout.measures;
                println!(
                    "ZZ LAYOUT {{\"n\":{},\"over\":{},\"open\":{open},\"cost\":{cost},\"score\":{:.0},\"wire\":{},\"cross\":{},\"places\":[{}]}}",
                    (search - 1) * OF_EACH + n,
                    m.overlaps,
                    m.score,
                    m.wire_length / 1_000_000,
                    m.crossings,
                    places.collect::<Vec<_>>().join(",")
                );
            }
            if best.as_ref().is_none_or(|(least, _)| worth < *least) {
                best = Some((worth, layout));
            }
        }
        if search == SEARCHES || is_over() {
            break;
        }
        let is_open = best.as_ref().is_none_or(|((_, open, _), _)| *open > 0);
        next = another(search, is_open);
    }
    best.filter(|_| !run.watch.is_stopped()).map(|(_, layout)| layout)
}

/// What a short go gives. `None` when it was stopped.
fn roughly(layout: &Layout, run: &Run) -> Option<Rough> {
    let placed = after(layout, run)?;
    let (world, options) = usually(&Run { world: &placed, ..*run });
    let options = ManyOptions {
        nets: nets(world.board()),
        ..options
    };
    let watch = Watch {
        stop: run.watch.stop,
        ..Watch::default()
    };
    rough_route(&world, &options, watch)
}

/// The board with the parts of a layout in place and its areas filled round them.
fn after(layout: &Layout, run: &Run) -> Option<Arc<World>> {
    let placed: Vec<usize> = layout.places.iter().map(|place| place.part as usize).collect();
    let mut commands = vec![layout.command()];
    left_behind(run, &mut commands, &placed).ok()?;
    let mut board = run.world.board().clone();
    for command in commands {
        board = command.on(&board).ok()?.board;
    }
    run.world.filled(&board, run.watch.stop)
}

/// All but grounds that have no area yet, as nobody joins those with tracks.
fn nets(board: &Board) -> Vec<NetId> {
    let has_area = |net: NetId| board.zones.iter().any(|zone| zone.net == net);
    let all = (1..board.nets.len() as u32).map(NetId);
    all.filter(|&net| has_area(net) || !is_ground(&board.nets[net.0 as usize].name))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::sync::atomic::AtomicBool;

    use ecad_edit::PartPlace;
    use ecad_model::{Point, mm};

    use super::*;
    use crate::kinds::spokes::sketch;
    use crate::world_of;

    /// A pad to join, and a square of another net on both layers that nothing gets out of.
    fn board() -> Board {
        let corners = [(2., -2.), (6., -2.), (6., 2.), (2., 2.), (2., -2.)];
        let square = [0, 1].map(|layer| {
            corners
                .windows(2)
                .map(move |ends| sketch::track(2, layer, ends[0], ends[1]))
        });
        let part = |at| Arc::new(sketch::part(at, vec![sketch::pad(1, (0., 0.))]));
        Board {
            tracks: Arc::new(square.into_iter().flatten().collect()),
            footprints: Arc::new(vec![part((-6., 0.)), part((-6., 5.))]),
            ..sketch::board(2, 2)
        }
    }

    fn layout(x: f64) -> Layout {
        let place = ecad_model::Placement {
            at: Point::new(mm(x), 0),
            angle: 0.0,
        };
        let (part, side) = (1, ecad_model::Side::Top);
        Layout {
            places: vec![PartPlace { part, place, side }],
            measures: Default::default(),
        }
    }

    /// The one that is taken, and how many were searched for after the first.
    fn chosen(layouts: &[&Layout], missed: &[&Layout], stop: Option<&AtomicBool>) -> (Option<Layout>, usize) {
        let searched = Cell::new(0);
        let run = Run {
            world: &world_of(&board(), &Default::default()),
            schematic: &Default::default(),
            watch: crate::Watch {
                stop,
                ..Default::default()
            },
            length: &crate::words::mm,
        };
        let another = |n: usize, _: bool| {
            searched.set(n);
            layouts.get(n).map(|&one| one.clone()).into_iter().collect()
        };
        let missed = |layout: &Layout| missed.iter().filter(|one| **one == layout).count();
        (easiest(vec![layouts[0].clone()], &run, missed, another), searched.get())
    }

    #[test]
    fn the_layout_that_leaves_the_least_open_is_taken() {
        let (shut_in, free, further) = (layout(4.), layout(-3.), layout(-4.));
        let of = |layouts: &[&Layout]| chosen(layouts, &[], None).0;
        assert_eq!(of(&[&shut_in, &free]), Some(free.clone()));
        assert_eq!(
            of(&[&shut_in, &further, &free]),
            Some(further.clone()),
            "both join, and it has the shorter track"
        );
        assert_eq!(of(&[&free, &further]), Some(further.clone()));
        assert_eq!(of(&[&shut_in]), Some(shut_in.clone()));
    }

    #[test]
    fn a_need_that_is_missed_counts_like_a_connection_that_stays_open() {
        let (shut_in, free) = (layout(4.), layout(-3.));
        let layouts = [&shut_in, &free];
        assert_eq!(chosen(&layouts, &[], None).0, Some(free.clone()));
        assert_eq!(chosen(&layouts, &[&free, &free], None).0, Some(shut_in.clone()));
    }

    #[test]
    fn it_searches_so_many_times_unless_it_is_stopped() {
        let (shut_in, free) = (layout(4.), layout(-3.));
        assert_eq!(chosen(&[&shut_in; 9], &[], None).1, SEARCHES - 1);
        assert_eq!(chosen(&[&shut_in, &free], &[], Some(&AtomicBool::new(true))).0, None);
    }
}
