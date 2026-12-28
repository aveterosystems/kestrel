//! Laying one track with the router for a hand.

use std::sync::{Arc, atomic::AtomicBool};

use ecad_connect::Connectivity;
use ecad_edit::Command;
use ecad_model::{Board, LayerId, MM, NetId, Nm, Point};
use ecad_route::{Mode, Options, Route, World, route::Fixed, route::Through};
use ecad_rules::shape::pad_centre;

use super::{Drawing, End, Step, telling};
use crate::names::net_name;

/// How far from copper a place may be and still mean it.
const REACH: Nm = MM / 10;

/// A track that was laid.
pub(super) struct Laid {
    pub command: Command,
    pub net: NetId,
    /// Along its middle, and as the crow flies from place to place.
    pub length: f64,
    pub straight: f64,
    pub vias: usize,
    /// Where it ends, if that is on nothing of its net.
    pub open_end: Option<Point>,
}

/// The places a track is about.
pub(super) fn places(drawing: &Drawing, board: &Board) -> Vec<Point> {
    let mut all = vec![place(&drawing.from, None, board)];
    for step in &drawing.way {
        if let Step::To(end) = step {
            all.push(place(end, all.last().copied(), board));
        }
    }
    all
}

/// Where an end is: of several pads with one number the one that is nearest to where it comes from.
fn place(end: &End, from: Option<Point>, board: &Board) -> Point {
    match end {
        End::Place(at) => *at,
        End::Pads { part, pads } => {
            let part = &board.footprints[*part];
            let places = pads.iter().map(|pad| pad_centre(&part.pads[*pad], &part.place));
            let far = |at: &Point| from.map_or(0.0, |from| from.distance(*at));
            places.min_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or_default()
        }
    }
}

pub(super) fn lay(world: &Arc<World>, drawing: &Drawing) -> Result<Laid, String> {
    let board = world.board();
    let mut at = place(&drawing.from, None, board);
    let options = Options {
        mode: if drawing.push { Mode::Push } else { Mode::WalkAround },
        width: drawing.width,
        reach: REACH,
        ..Options::on(first_layer(drawing, board))
    };
    let mut route = Route::start(world.clone(), at, options).map_err(|why| why.to_string())?;
    let net = route.net();
    if net == NetId::NONE {
        return Err("There is no copper with a net where it starts.".into());
    }
    let mut straight = 0.0;
    let mut has_arrived = false;
    for (n, step) in drawing.way.iter().enumerate() {
        match step {
            _ if has_arrived => {
                return Err(format!(
                    "It meets {} at {} already.",
                    net_name(board, net),
                    telling::at(at)
                ));
            }
            Step::Layer(layer) if n == 0 => start_on(&mut route, *layer, board)?,
            // It was gone to with the place before.
            Step::Layer(_) => {}
            Step::Nearest => {
                route
                    .finish(&Connectivity::new(board), &Arc::new(AtomicBool::new(false)))
                    .map_err(|why| why.to_string())?;
                has_arrived = true;
            }
            Step::To(end) => {
                check_net(end, net, board)?;
                let next = place(end, Some(at), board);
                straight += at.distance(next);
                has_arrived = go(&mut route, next, drawing.way.get(n + 1), board)?;
                at = next;
            }
        }
    }
    let command = route.command().ok_or("There is nothing to draw.")?;
    let laid = route.preview().fixed;
    Ok(Laid {
        command,
        net,
        length: laid.length(),
        straight,
        vias: laid.vias.len(),
        open_end: (!has_arrived).then_some(at),
    })
}

/// The layer to start on: the one asked for, or that of the pad.
fn first_layer(drawing: &Drawing, board: &Board) -> LayerId {
    let pads = match &drawing.from {
        End::Pads { part, pads } => board.footprints[*part].pads.get(pads[0]),
        End::Place(_) => None,
    };
    let own = board
        .copper()
        .find(|layer| pads.is_some_and(|pad| pad.layers.contains(*layer)));
    match drawing.way.first() {
        Some(Step::Layer(layer)) => *layer,
        _ => own.or(board.copper().next()).unwrap_or(LayerId(0)),
    }
}

fn start_on(route: &mut Route, layer: LayerId, board: &Board) -> Result<(), String> {
    match route.layer() == layer {
        true => Ok(()),
        false => Err(format!(
            "What it starts on isn't on {}. Give a place for the via before the layer.",
            telling::layer(board, layer)
        )),
    }
}

/// Goes to a place and fixes the track there, with a via if a layer comes next. Whether it has arrived on its net.
fn go(route: &mut Route, to: Point, next: Option<&Step>, board: &Board) -> Result<bool, String> {
    let mut preview = route.move_to(to);
    // After the move, as before it the via it starts on would lead there without another.
    if let Some(Step::Layer(layer)) = next {
        preview = route.change_layer(*layer, Through::All);
    }
    if !preview.arrives {
        let blocking = route.in_the_way();
        return Err(telling::stopped(preview.end, to, route.layer(), &blocking, board));
    }
    let fixed = route.fix();
    if let Some(Step::Layer(layer)) = next
        && route.layer() != *layer
    {
        let (layer, to) = (telling::layer(board, *layer), telling::at(to));
        return Err(format!("It can't go on to {layer} at {to}."));
    }
    match fixed {
        Fixed::Nothing => Err(format!("It can't be fixed at {}.", telling::at(to))),
        Fixed::GoesOn => Ok(false),
        Fixed::Arrived => Ok(true),
    }
}

fn check_net(end: &End, net: NetId, board: &Board) -> Result<(), String> {
    let End::Pads { part, pads } = end else {
        return Ok(());
    };
    let pad = &board.footprints[*part].pads[pads[0]];
    match pad.net == net {
        true => Ok(()),
        false => Err(format!(
            "{}.{} is on {}, and it starts on {}.",
            board.footprints[*part].reference(),
            pad.number,
            net_name(board, pad.net),
            net_name(board, net)
        )),
    }
}
