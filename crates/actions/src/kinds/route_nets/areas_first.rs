//! Areas for the supplies and the vias under chips first, and everything else round them. They give way where tracks alone
//! leave fewer open, or as many but fewer supplies.

use std::time::Instant;

use ecad_model::NetId;
use ecad_route::{Watch, rough_route};

use super::{Jobs, Tracks, is_enough, tracks};
use crate::{
    Done, Run,
    kinds::{
        areas::filled,
        pad_vias,
        supply_areas::{self, SupplyOptions},
    },
    words::counted,
};

/// Areas and tracks in one step, or tracks alone where there is nothing to pour.
pub(super) fn run(jobs: &Jobs, run: &Run) -> Result<Tracks, String> {
    let options = jobs.options;
    let began = Instant::now();
    let old_zones = run.world.board().zones.len();
    let mut world = run.world.clone();
    let (mut commands, mut said) = (Vec::new(), Vec::new());
    let mut add = |areas: &dyn Fn(&Run) -> Result<Done, String>| {
        let run = &Run { world: &world, ..*run };
        if let Ok(areas) = areas(run) {
            world = filled(&areas.commands, run)?;
            commands.extend(areas.commands);
            said.push(areas.said);
        }
        Ok::<_, String>(())
    };
    if options.supply_areas {
        add(&|run| supply_areas::run(&SupplyOptions::default(), run))?;
    }
    if options.path_areas {
        add(&supply_areas::along_the_path)?;
    }
    if !options.many.is_plain {
        add(&|run| supply_areas::at_the_parts(&super::wide_supplies::carrying(run), run))?;
        add(&pad_vias::under_chips)?;
    }
    if commands.is_empty() {
        return tracks(jobs, old_zones, run);
    }
    let with_areas = &Run { world: &world, ..*run };
    let left = || options.many.time.map(|time| time.saturating_sub(began.elapsed()));
    let mut rest = options.clone();
    let watch = Watch {
        stop: run.watch.stop,
        ..Watch::default()
    };
    let roughly = |run: &Run| rough_route(run.world, &options.many, watch).map(|rough| rough.open);
    if are_in_the_way(
        run.world.board().copper().count(),
        || roughly(with_areas),
        || roughly(run),
    ) {
        rest.many.time = left();
        let jobs = Jobs {
            options: &rest,
            ..*jobs
        };
        let mut without = tracks(&jobs, old_zones, run)?;
        without.done.said += " Supplies are laid as tracks: with areas for them a short go leaves more open.";
        return Ok(without);
    }
    rest.many.time = left();
    let mut with = tracks(
        &Jobs {
            options: &rest,
            ..*jobs
        },
        old_zones,
        with_areas,
    )?;
    rest.many.time = left();
    if !with.open.is_empty()
        && is_enough(rest.many.time, options.many.time)
        && let Some(without) = given_way(
            &with.open,
            tracks(
                &Jobs {
                    options: &rest,
                    ..*jobs
                },
                old_zones,
                run,
            )?,
            &supply_areas::nets(run),
        )
    {
        return Ok(without);
    }
    with.done.commands.splice(..0, commands);
    said.push(with.done.said);
    with.done.said = said.join(" ");
    Ok(with)
}

/// Whether a short go leaves more open with the areas than without. Only asked on two layers, where areas take the side that
/// the signals need and there isn't the time for a whole go at both.
fn are_in_the_way(
    layers: usize,
    open_with: impl FnOnce() -> Option<usize>,
    open_without: impl FnOnce() -> Option<usize>,
) -> bool {
    layers <= 2
        && open_without()
            .zip(open_with())
            .is_some_and(|(without, with)| without < with)
}

/// The tracks without areas, if they leave fewer open.
fn given_way(open_with_areas: &[NetId], mut without: Tracks, supplies: &[NetId]) -> Option<Tracks> {
    let more = more_open(open_with_areas, &without.open, supplies)?;
    without.done.said += &format!(" Supplies are laid as tracks: areas for them leave {more} more open.");
    Some(without)
}

/// How many connections more one go leaves open than another, or if as many, how many more of supplies.
pub(super) fn more_open(open: &[NetId], other: &[NetId], supplies: &[NetId]) -> Option<String> {
    let of_supplies = |open: &[NetId]| open.iter().filter(|net| supplies.contains(net)).count();
    let more = |one: usize, other: usize, what| (one > other).then(|| counted(one - other, what));
    match open.len() == other.len() {
        true => more(of_supplies(open), of_supplies(other), "supply connection"),
        false => more(open.len(), other.len(), "connection"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUPPLY: NetId = NetId(1);
    const SIGNAL: NetId = NetId(2);

    fn said(with_areas: &[NetId], without: &[NetId]) -> Option<String> {
        let without = Tracks {
            done: Done::new(Vec::new(), "Routed 9 connections.".into()),
            open: without.to_vec(),
            as_pairs: Vec::new(),
        };
        given_way(with_areas, without, &[SUPPLY]).map(|without| without.done.said)
    }

    #[test]
    fn areas_are_in_the_way_on_two_layers_where_a_short_go_leaves_more_open() {
        let asked = |layers, with, without| are_in_the_way(layers, || with, || without);
        assert!(asked(2, Some(5), Some(4)));
        assert!(!asked(2, Some(4), Some(4)) && !asked(4, Some(5), Some(4)));
        // Stopped on the way, it says nothing about the areas.
        assert!(!asked(2, Some(5), None) && !asked(2, None, Some(4)));
    }

    #[test]
    fn areas_give_way_where_they_leave_more_open() {
        let why = "Routed 9 connections. Supplies are laid as tracks: areas for them leave 2 connections more open.";
        assert_eq!(said(&[SIGNAL; 3], &[SIGNAL]).as_deref(), Some(why));
        assert_eq!(
            (said(&[SIGNAL], &[SIGNAL]), said(&[SIGNAL], &[SIGNAL; 2])),
            (None, None)
        );
    }

    #[test]
    fn areas_give_way_where_they_leave_a_supply_open_that_tracks_join() {
        let why =
            "Routed 9 connections. Supplies are laid as tracks: areas for them leave 1 supply connection more open.";
        assert_eq!(said(&[SUPPLY], &[SIGNAL]).as_deref(), Some(why));
        assert_eq!((said(&[SUPPLY], &[SUPPLY]), said(&[SIGNAL], &[SUPPLY])), (None, None));
        // Eleven signals are no fair price for one pin of a supply.
        assert_eq!(said(&[SUPPLY], &[SIGNAL; 11]), None);
    }
}
