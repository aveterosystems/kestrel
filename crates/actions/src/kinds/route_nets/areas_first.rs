//! Areas for the supplies first, and everything else round them. They give way where that leaves more open.

use std::time::Instant;

use super::{RouteOptions, Tracks, tracks};
use crate::{
    Done, Run,
    kinds::{
        areas::filled,
        supply_areas::{self, SupplyOptions},
    },
    words::counted,
};

/// Areas and tracks in one step, or tracks alone where there is nothing to pour.
pub(super) fn run(options: &RouteOptions, run: &Run) -> Result<Done, String> {
    let began = Instant::now();
    let Ok(areas) = supply_areas::run(&SupplyOptions::default(), run) else {
        return Ok(tracks(options, run)?.done);
    };
    let world = filled(&areas.commands, run)?;
    let with = tracks(options, &Run { world: &world, ..*run })?;
    if with.open > 0 {
        let mut rest = options.clone();
        rest.many.time = options.many.time.map(|time| time.saturating_sub(began.elapsed()));
        if let Some(done) = given_way(with.open, tracks(&rest, run)?) {
            return Ok(done);
        }
    }
    let mut done = with.done;
    done.commands.splice(..0, areas.commands);
    done.said = format!("{} {}", areas.said, done.said);
    Ok(done)
}

/// The tracks without areas, if they leave less open than so many connections.
fn given_way(open_with_areas: usize, without: Tracks) -> Option<Done> {
    let more = open_with_areas.checked_sub(without.open).filter(|more| *more > 0)?;
    let mut done = without.done;
    let more = counted(more, "connection");
    done.said += &format!(" Supplies are laid as tracks: areas for them leave {more} more open.");
    Some(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn areas_give_way_only_where_they_leave_more_open() {
        let without = |open| Tracks {
            done: Done::new(Vec::new(), "Routed 9 connections.".into()),
            open,
        };
        let said = |open_with_areas, open| given_way(open_with_areas, without(open)).map(|done| done.said);
        let why = "Routed 9 connections. Supplies are laid as tracks: areas for them leave 2 connections more open.";
        assert_eq!(said(3, 1).as_deref(), Some(why));
        assert_eq!((said(1, 1), said(1, 2)), (None, None));
    }
}
