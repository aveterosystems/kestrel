//! What a footprint asks of a body, for whoever is about to describe one.

use ecad_model::{Footprint, Layer};
use ecad_render::three::{generic, pads};

use super::feet::{Foot, feet, holes};
use super::from_generic;

/// Its pads with their holes, the body that it draws, its courtyard, and the generic model as lines to go on from. In
/// millimetres from its origin, with y down.
pub fn facts(footprint: &Footprint, layers: &[Layer]) -> String {
    let all = feet(footprint);
    let pads: Vec<String> = all.iter().map(pad).collect();
    let mut text = format!("Pads, as number at x,y size x,y: {}.", pads.join("; "));
    let is_plated = |at: [f64; 2]| all.iter().any(|foot| foot.hole.is_some_and(|hole| hole.at == at));
    let pegs = holes(footprint).into_iter().filter(|hole| !is_plated(hole.at));
    let pegs: Vec<String> = pegs
        .map(|hole| format!("{} of {}", pair(hole.at), pair(hole.size)))
        .collect();
    if !pegs.is_empty() {
        text += &format!("\nOther holes: {}.", pegs.join("; "));
    }
    let room =
        |min: [f64; 2], max: [f64; 2]| format!("x {:.2} to {:.2}, y {:.2} to {:.2}", min[0], max[0], -max[1], -min[1]);
    text += &match pads::outline(footprint, layers, false) {
        Some(body) => format!("\nBody drawn: {}.", room(body.min, body.max)),
        None => "\nIt draws no body.".to_owned(),
    };
    if let Some([min, max]) = pads::courtyard(footprint, layers) {
        text += &format!("\nCourtyard: {}.", room(min, max));
    }
    if let Some(generic) = generic(footprint, layers) {
        let body = from_generic(&generic, footprint, layers);
        text += &format!("\nA generic model, whose sizes are not from the drawing:\n{body}");
    }
    text
}

fn pad(foot: &Foot) -> String {
    let hole = foot.hole.map(|hole| format!(" hole {}", pair(hole.size)));
    let size = foot.half.map(|half| half * 2.0);
    format!(
        "{} at {} size {}{}",
        foot.number,
        pair(foot.at),
        pair(size),
        hole.unwrap_or_default()
    )
}

fn pair([x, y]: [f64; 2]) -> String {
    let round = |v: f64| (v * 1e4).round() / 1e4 + 0.0;
    format!("{},{}", round(x), round(y))
}
