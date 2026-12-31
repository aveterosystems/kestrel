//! Which of several layouts to take. No estimate of a layout says well enough how it routes, so the router has a short go
//! at each. The one with the shortest tracks and fewest vias counts, which is the tidiest to look at as well, with a high
//! price on each connection that is left open.

use std::sync::Arc;
use std::time::{Duration, Instant};

use ecad_model::{Board, NetId, Nm};
use ecad_nets::is_ground;
use ecad_place::Layout;
use ecad_route::{ManyOptions, Rough, Watch, World, rough_route};

use super::left_behind;
use crate::Run;

/// So many searches are made at most, and so many layouts of each compared. The best of a search is often only its
/// second or third to route. The measures are in `docs/PLACEMENT.md`.
pub(super) const SEARCHES: usize = 3;
pub(super) const OF_EACH: usize = 4;
/// After so long no more are begun, and the best so far counts.
const LONGEST: Duration = Duration::from_secs(300);

/// What a connection that a short go leaves open counts, in average ones. A whole go joins most of those, by longer ways
/// and by moving others.
const DEAR: f64 = 10.0;
/// Up to one open connection for so many on the board, a layout is as good as routed.
const OF_NOTE: usize = 50;

/// A layout with what the router made of it.
#[cfg_attr(test, derive(Clone))]
struct Tried {
    layout: Layout,
    open: usize,
    missed: usize,
    cost: Nm,
}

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
    let connections = connections(run.world.board());
    let mut tried: Vec<Tried> = Vec::new();
    let mut next = first;
    for search in 1..=SEARCHES {
        // One at a time, as a go of the router uses all the cores, and all the memory that it may have.
        for (n, layout) in next.into_iter().enumerate() {
            if !tried.is_empty() && is_over() {
                break;
            }
            run.watch
                .tell(format!("trying to route layout {}", (search - 1) * OF_EACH + n + 1));
            let (open, cost) = roughly(&layout, run).map_or((0, Nm::MAX), |rough| (rough.open, rough.cost));
            let missed = missed(&layout);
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
            tried.push(Tried {
                layout,
                open,
                missed,
                cost,
            });
        }
        if search == SEARCHES || is_over() {
            break;
        }
        let is_open = tried
            .iter()
            .all(|one| one.open.saturating_add(one.missed) > connections / OF_NOTE);
        next = another(search, is_open);
    }
    tidiest(tried, connections).filter(|_| !run.watch.is_stopped())
}

/// The layout with the least track, where each connection that is left open and each need that isn't met counts as
/// `DEAR` average ones.
fn tidiest(tried: Vec<Tried>, connections: usize) -> Option<Layout> {
    let routed = || tried.iter().filter(|one| one.cost < Nm::MAX);
    let cost: f64 = routed().map(|one| one.cost as f64).sum();
    let joined: usize = routed().map(|one| connections.saturating_sub(one.open)).sum();
    let price = DEAR * cost / joined.max(1) as f64;
    let worth = |one: &Tried| one.cost as f64 + price * (one.open as f64 + one.missed as f64);
    let best = tried.into_iter().min_by(|a, b| {
        let overlaps = a.layout.measures.overlaps.cmp(&b.layout.measures.overlaps);
        overlaps.then(worth(a).total_cmp(&worth(b)))
    });
    best.map(|one| one.layout)
}

/// How many connections it takes to join all pads but those of the ground, which goes down to its area.
fn connections(board: &Board) -> usize {
    let mut pads = vec![0_usize; board.nets.len()];
    for pad in board.footprints.iter().flat_map(|part| &part.pads) {
        if let Some(count) = pads.get_mut(pad.net.0 as usize) {
            *count += 1;
        }
    }
    let nets = pads.iter().zip(board.nets.iter()).skip(1);
    let nets = nets.filter(|(_, net)| !is_ground(&net.name));
    nets.map(|(count, _)| count.saturating_sub(1)).sum()
}

/// What a short go gives. `None` when it was stopped.
fn roughly(layout: &Layout, run: &Run) -> Option<Rough> {
    let world = after(layout, run)?;
    let watch = Watch {
        stop: run.watch.stop,
        ..Watch::default()
    };
    rough_route(&world, &nets(world.board()), watch)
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
fn nets(board: &Board) -> ManyOptions {
    let has_area = |net: NetId| board.zones.iter().any(|zone| zone.net == net);
    let all = (1..board.nets.len() as u32).map(NetId);
    ManyOptions {
        nets: all
            .filter(|&net| has_area(net) || !is_ground(&board.nets[net.0 as usize].name))
            .collect(),
        ..ManyOptions::default()
    }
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
    fn an_open_connection_is_weighed_against_the_length_of_the_tracks() {
        let one = |x, open, missed, cost| Tried {
            layout: layout(x),
            open,
            missed,
            cost,
        };
        // An average connection is about 11 long, so an open one counts about 110.
        let taken = |others: Vec<Tried>| tidiest([vec![one(1., 0, 0, 1150)], others].concat(), 100);
        assert_eq!(taken(vec![one(2., 1, 0, 1000)]), Some(layout(2.)));
        assert_eq!(taken(vec![one(2., 2, 0, 1000)]), Some(layout(1.)));
        assert_eq!(
            taken(vec![one(2., 1, 1, 1000)]),
            Some(layout(1.)),
            "a need counts the same"
        );
    }

    #[test]
    fn it_searches_so_many_times_unless_it_is_stopped() {
        let (shut_in, free) = (layout(4.), layout(-3.));
        assert_eq!(chosen(&[&shut_in; 9], &[], None).1, SEARCHES - 1);
        assert_eq!(chosen(&[&shut_in, &free], &[], Some(&AtomicBool::new(true))).0, None);
    }
}
