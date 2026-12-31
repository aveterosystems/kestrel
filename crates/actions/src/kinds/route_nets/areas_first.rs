//! Areas for the supplies and the vias under chips first, and everything else round them. They give way where that leaves more open, or a supply that tracks
//! join.

use std::time::Instant;

use ecad_model::NetId;

use super::{RouteOptions, Tracks, tracks};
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
pub(super) fn run(options: &RouteOptions, run: &Run) -> Result<Done, String> {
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
    // zz: runs somebody drew: `!net layer width x,y x,y`, in mm
    let runs = std::env::var("ZZ_LANES")
        .ok()
        .and_then(|path| std::fs::read_to_string(path).ok());
    let drawn: Vec<ecad_model::Track> = runs
        .iter()
        .flat_map(|text| text.lines())
        .filter_map(|line| {
            let words: Vec<&str> = line.strip_prefix('!')?.split_whitespace().collect();
            let at = |word: &str| {
                let (x, y) = word.split_once(',')?;
                Some(ecad_model::Point::new(
                    (x.parse::<f64>().ok()? * 1e6) as i64,
                    (y.parse::<f64>().ok()? * 1e6) as i64,
                ))
            };
            let points: Vec<_> = words[3..].iter().filter_map(|word| at(word)).collect();
            Some(
                points
                    .windows(2)
                    .map(|leg| ecad_model::Track {
                        shape: ecad_model::TrackShape::Line {
                            start: leg[0],
                            end: leg[1],
                        },
                        width: (words[2].parse::<f64>().unwrap() * 1e6) as i64,
                        layer: ecad_model::LayerId(words[1].parse().unwrap()),
                        net: NetId(words[0].parse().unwrap()),
                        locked: false,
                        src: Default::default(),
                    })
                    .collect::<Vec<_>>(),
            )
        })
        .flatten()
        .collect();
    if !drawn.is_empty() {
        let draw = ecad_edit::Command::Add(drawn.into_iter().map(ecad_edit::New::Track).collect());
        add(&|_| {
            Ok(Done {
                commands: vec![draw.clone()],
                ..Done::default()
            })
        })?;
    }
    if options.supply_areas {
        add(&|run| supply_areas::run(&SupplyOptions::default(), run))?;
    }
    if options.path_areas {
        add(&supply_areas::along_the_path)?;
    }
    if ecad_place::zz("groups", 1.0) > 0.0 {
        add(&|run| supply_areas::at_the_parts(&super::wide_supplies::carrying(run), run))?;
    }
    add(&pad_vias::under_chips)?;
    // zz: the areas and names of nets beside the plan
    if let Ok(path) = std::env::var("ZZ_PLAN") {
        let board = world.board();
        let mut out = String::new();
        for zone in board.zones[old_zones..].iter() {
            let points: Vec<String> = zone
                .fills
                .iter()
                .flat_map(|f| f.outline.iter().map(|p| format!("{},{}", p.x, p.y)))
                .collect();
            out += &format!("A {} {:?} {}\n", zone.net.0, zone.layers, points.join(" "));
        }
        for (n, net) in board.nets.iter().enumerate() {
            out += &format!("N {n} {net:?}\n");
        }
        out += &format!(
            "T {} {:?}\n",
            board.tracks.len(),
            board.layers.iter().map(|l| l.name.clone()).take(5).collect::<Vec<_>>()
        );
        let _ = std::fs::write(path + ".areas", out);
    }
    if commands.is_empty() {
        return Ok(tracks(options, old_zones, run)?.done);
    }
    let with = tracks(options, old_zones, &Run { world: &world, ..*run })?;
    let mut rest = options.clone();
    rest.many.time = options.many.time.map(|time| time.saturating_sub(began.elapsed()));
    // Without any time left another go would only be a poor one that takes long all the same.
    if !with.open.is_empty()
        && rest.many.time.is_none_or(|time| !time.is_zero())
        && let Some(done) = given_way(&with.open, tracks(&rest, old_zones, run)?, &supply_areas::nets(run))
    {
        return Ok(done);
    }
    let mut done = with.done;
    done.commands.splice(..0, commands);
    said.push(done.said);
    done.said = said.join(" ");
    Ok(done)
}

/// The tracks without areas, if with areas more connections are open, or more of those of the supplies.
fn given_way(open_with_areas: &[NetId], without: Tracks, supplies: &[NetId]) -> Option<Done> {
    let of_supplies = |open: &[NetId]| open.iter().filter(|net| supplies.contains(net)).count();
    let more = |with: usize, without: usize| with.checked_sub(without).filter(|more| *more > 0);
    let more = more(open_with_areas.len(), without.open.len())
        .map(|more| counted(more, "connection"))
        .or_else(|| {
            more(of_supplies(open_with_areas), of_supplies(&without.open))
                .map(|more| counted(more, "supply connection"))
        })?;
    let mut done = without.done;
    done.said += &format!(" Supplies are laid as tracks: areas for them leave {more} more open.");
    Some(done)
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
        };
        given_way(with_areas, without, &[SUPPLY]).map(|done| done.said)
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
        assert_eq!(said(&[SUPPLY], &[SIGNAL, SIGNAL]).as_deref(), Some(why));
        assert_eq!((said(&[SUPPLY], &[SUPPLY]), said(&[SIGNAL], &[SUPPLY])), (None, None));
    }
}
