//! What the simulation says of the supplies once they are routed: the voltage that the copper loses, and the vias that
//! carry more than they may. Before that nobody knows how the current shares itself out.

use ecad_model::Board;
use ecad_nets::net_short;
use ecad_route::current::{PLATING, of_via};
use ecad_sim::{Aim, Control, Failure, Power, Results, Setup, Solver, Study};

use crate::{
    Place, Run,
    loads::{MOST_LOST, loads_of},
    words::{counted, listed, trimmed},
};

/// A net or two are said, and the others are only counted.
const MOST_NAMED: usize = 3;
/// A few per cent are near enough here, and take a fraction of the time.
const AIM: Aim = Aim {
    error: 0.05,
    squares: 1_000_000,
    halvings: 0,
};

/// What was found, and the places to look at.
#[derive(Default)]
pub(super) struct Proven {
    pub said: Option<String>,
    pub places: Vec<Place>,
}

/// Solves the routed board with the loads that are set. Nothing without any.
pub(super) fn prove(board: &Board, run: &Run) -> Proven {
    let mut setup = Setup::default();
    setup.set_loads(loads_of(board));
    if setup.sources.is_empty() || setup.loads.is_empty() {
        return Proven::default();
    }
    run.watch.tell("checking supplies by simulation".to_owned());
    let control = Control {
        stop: run.watch.stop,
        progress: None,
    };
    let solved = Solver::new(board).solve(&setup, Study::Power, &AIM, &control, |_| {});
    let power = match solved {
        Ok(Results { power: Some(power), .. }) => power,
        Ok(_) | Err(Failure::Stopped) => return Proven::default(),
        Err(why) => {
            return Proven {
                said: Some(format!("Supplies couldn't be simulated: {}", in_words(why))),
                places: Vec::new(),
            };
        }
    };
    let lost = lost(&setup, &power);
    let Some((most, load)) = lost.iter().copied().max_by(|a, b| a.0.total_cmp(&b.0)) else {
        return Proven::default();
    };
    let name = |load: usize| {
        let from = &setup.loads[load].from;
        format!("{} at {}", net_short(&from.net), from.part)
    };
    let mut said = format!(
        "Simulated: at most {} % of a supply lost, {}.",
        trimmed(most * 100.0, 1),
        name(load)
    );
    let mut places = Vec::new();
    let over: Vec<&(f64, usize)> = lost.iter().filter(|(share, _)| *share > MOST_LOST).collect();
    if !over.is_empty() {
        let names = listed(over.iter().map(|(_, load)| name(*load)), MOST_NAMED);
        said += &format!(
            " Over the limit of {} %: {names}. Give them an area or wider tracks.",
            trimmed(MOST_LOST * 100.0, 1)
        );
        places.extend(over.iter().map(|&&(share, load)| {
            let text = format!("{} % lost: {}", trimmed(share * 100.0, 1), name(load));
            Place::new(text, power.loads[load].at, None)
        }));
    }
    let hot = hot_vias(board, &power);
    if !hot.is_empty() {
        said += &format!(" {} carry more than they may.", counted(hot.len(), "via"));
        places.extend(hot);
    }
    Proven {
        said: Some(said),
        places,
    }
}

fn in_words(why: Failure) -> String {
    match why {
        Failure::Problems(all) => all.first().map_or(String::new(), |problem| problem.text.clone()),
        _ => "the solver didn't converge.".to_owned(),
    }
}

/// For each load the share of its supply's voltage that doesn't reach it.
fn lost(setup: &Setup, power: &Power) -> Vec<(f64, usize)> {
    let one = |(n, load): (usize, &ecad_sim::Load)| {
        let source = setup
            .sources
            .iter()
            .position(|source| source.from.net == load.from.net)?;
        let volts = power.sources.get(source)?.volts.abs();
        let share = (volts - power.loads.get(n)?.volts.abs()) / volts;
        share.is_finite().then_some((share, n))
    };
    setup.loads.iter().enumerate().filter_map(one).collect()
}

fn hot_vias(board: &Board, power: &Power) -> Vec<Place> {
    let vias = power.holes.iter().filter(|hole| hole.via);
    let over = vias.filter_map(|hole| {
        let most = of_via((hole.drill_mm * 1e6) as i64, PLATING);
        let net = net_short(&board.nets.get(hole.net.0 as usize)?.name);
        let text = format!(
            "Via of {net}: {} A, may carry {} A",
            trimmed(hole.amps, 2),
            trimmed(most, 2)
        );
        (hole.amps > most).then(|| Place::new(text, hole.at, None))
    });
    over.collect()
}
