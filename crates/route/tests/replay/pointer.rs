//! A hand that moves the pointer and clicks.

use std::sync::Arc;
use std::time::Duration;

use ecad_model::*;
use ecad_route::*;

use super::{Dice, Timed, timed};

/// A place to go to, and the layer that the track there is on if that is known.
pub type Place = (Point, Option<LayerId>);
pub type Places = [Place];

/// What came of a route, and how long each move took.
pub struct Went {
    pub route: Route,
    pub arrived: bool,
    pub start: Duration,
    pub moves: Vec<Duration>,
}

/// Goes along some places at the speed of a hand, a little beside them, and clicks at the last one. It changes
/// the layer where the places do.
pub fn follow(world: &Arc<World>, places: &Places, options: Options, dice: &mut Dice) -> Option<Went> {
    /// How far the pointer goes between two pictures.
    const STEP: f64 = 400_000.0;
    /// How far a hand is off what it means to follow.
    const OFF: Nm = 100_000;
    let first = places.iter().find_map(|p| p.1).unwrap_or(options.layer);
    let options = Options {
        layer: first,
        ..options
    };
    let Timed { result, time } = timed(|| Route::start(world.clone(), places[0].0, options));
    let route = result.inspect_err(|why| println!("could not start on {first:?}: {why:?}"));
    let mut went = Went {
        route: route.ok()?,
        arrived: false,
        start: time,
        moves: Vec::new(),
    };
    let last = places.len() - 1;
    for (n, pair) in places.windows(2).enumerate() {
        let (a, b) = (pair[0].0, pair[1].0);
        if let Some(layer) = pair[1].1.filter(|&layer| layer != went.route.layer()) {
            went.moves
                .push(timed(|| went.route.change_layer(layer, Through::All)).time);
            // People look where they put a via.
            went.moves.push(timed(|| went.route.move_to(a)).time);
            went.route.fix();
        }
        let steps = (a.distance(b) / STEP).ceil().max(1.0) as i64;
        for step in 1..=steps {
            let at = a + Point::new((b.x - a.x) * step / steps, (b.y - a.y) * step / steps);
            let is_end = step == steps && n + 1 == last;
            let at = if is_end { at } else { dice.near(at, OFF) };
            went.moves.push(timed(|| went.route.move_to(at)).time);
        }
    }
    went.arrived = went.route.fix() == Fixed::Arrived;
    Some(went)
}
