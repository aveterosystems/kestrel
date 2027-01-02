//! A plain go where the tidy one leaves connections open. Areas along the power path, broad supplies, bundles, level tracks
//! and vias in rows all take room, and a full board doesn't have it.

use std::{sync::Arc, time::Instant};

use ecad_model::{NetId, Nm};
use ecad_route::World;

use super::{Jobs, RouteOptions, Tracks, areas_first, is_enough, tracks, wide_supplies};
use crate::{Run, kinds::supply_areas};

/// Less than any class has, so only supplies whose loads need more than their class get wider tracks.
const BY_LOADS: Nm = 1;

/// The tidy go in half of the time, and a plain one in the rest if that leaves fewer open.
pub(super) fn run(options: &RouteOptions, known: &[[NetId; 2]], run: &Run) -> Result<Tracks, String> {
    let began = Instant::now();
    let mut tidy = options.clone();
    tidy.many.time = options.many.time.map(|time| time / 2);
    let tidy = go(&tidy, known, run)?;
    let left = options.many.time.map(|time| time.saturating_sub(began.elapsed()));
    if tidy.open.is_empty() || !is_enough(left, options.many.time) {
        return Ok(tidy);
    }
    let mut plain = plain(options);
    plain.many.time = left;
    Ok(better(tidy, go(&plain, known, run)?, &supply_areas::nets(run)))
}

fn plain(options: &RouteOptions) -> RouteOptions {
    let mut plain = RouteOptions {
        path_areas: false,
        supply_width: options.supply_width.min(BY_LOADS),
        ..options.clone()
    };
    plain.many.is_plain = true;
    plain
}

fn go(options: &RouteOptions, known: &[[NetId; 2]], run: &Run) -> Result<Tracks, String> {
    let wide: Arc<World> = wide_supplies::with_width(options.supply_width, run);
    let run = &Run { world: &wide, ..*run };
    let jobs = Jobs { options, known };
    let has_areas = options.supply_areas || options.path_areas;
    match has_areas && options.many.nets.is_empty() {
        true => areas_first::run(&jobs, run),
        false => tracks(&jobs, run.world.board().zones.len(), run),
    }
}

/// The tidy tracks, unless they leave more open.
fn better(tidy: Tracks, mut plain: Tracks, supplies: &[NetId]) -> Tracks {
    let Some(more) = areas_first::more_open(&tidy.open, &plain.open, supplies) else {
        return tidy;
    };
    plain.done.said += &format!(
        " There's little room, so tracks go the shortest way and supplies are thinner: otherwise {more} more stay open."
    );
    plain
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Done;

    fn laid(said: &str, open: usize) -> Tracks {
        Tracks {
            done: Done::new(Vec::new(), said.into()),
            open: vec![NetId(2); open],
            as_pairs: Vec::new(),
        }
    }

    #[test]
    fn the_plain_go_only_counts_if_it_leaves_fewer_open() {
        let said = |tidy, plain| better(laid("Tidy.", tidy), laid("Plain.", plain), &[]).done.said;
        assert_eq!((said(2, 2), said(2, 3)), ("Tidy.".into(), "Tidy.".into()));
        let why = "Plain. There's little room, so tracks go the shortest way and supplies are thinner: \
                   otherwise 2 connections more stay open.";
        assert_eq!(said(3, 1), why);
    }
}
