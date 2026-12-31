//! Areas for the supplies and the vias under chips first, and everything else round them. They give way where tracks alone
//! leave fewer open, or as many but fewer supplies.

use std::time::Instant;

use ecad_model::NetId;

use super::{Jobs, Tracks, tracks};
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
    add(&|run| supply_areas::at_the_parts(&super::wide_supplies::carrying(run), run))?;
    add(&pad_vias::under_chips)?;
    if commands.is_empty() {
        return tracks(jobs, old_zones, run);
    }
    // On two layers the areas take the side that the signals need. So half of the time stays for a go without them.
    let mut first = options.clone();
    let is_shared = run.world.board().copper().count() <= 2;
    first.many.time = first.many.time.map(|time| if is_shared { time / 2 } else { time });
    let jobs_first = Jobs {
        options: &first,
        ..*jobs
    };
    let mut with = tracks(&jobs_first, old_zones, &Run { world: &world, ..*run })?;
    let mut rest = options.clone();
    rest.many.time = options.many.time.map(|time| time.saturating_sub(began.elapsed()));
    // Without any time left another go would only be a poor one that takes long all the same.
    if !with.open.is_empty()
        && rest.many.time.is_none_or(|time| !time.is_zero())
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

/// The tracks without areas, if with areas more connections are open, or as many and more of them are of supplies.
fn given_way(open_with_areas: &[NetId], mut without: Tracks, supplies: &[NetId]) -> Option<Tracks> {
    let of_supplies = |open: &[NetId]| open.iter().filter(|net| supplies.contains(net)).count();
    let more = |with: usize, without: usize| with.checked_sub(without).filter(|more| *more > 0);
    let more = more(open_with_areas.len(), without.open.len())
        .map(|more| counted(more, "connection"))
        .or_else(|| {
            let is_as_many = open_with_areas.len() == without.open.len();
            more(of_supplies(open_with_areas), of_supplies(&without.open))
                .filter(|_| is_as_many)
                .map(|more| counted(more, "supply connection"))
        })?;
    without.done.said += &format!(" Supplies are laid as tracks: areas for them leave {more} more open.");
    Some(without)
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
