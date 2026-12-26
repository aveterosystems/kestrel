//! Which settings of a net make no sense, in words for the user.

use ecad_model::{NetId, Nm, PadJoin, to_mm};

use super::{InForce, NetRange, NetRules, Origin, RANGES};
use crate::{Constraint, Rules};

/// A length as it is written in messages.
pub(super) fn length(length: Nm) -> String {
    format!("{} mm", to_mm(length))
}

/// What a setting is called.
pub(super) fn title(constraint: Constraint) -> &'static str {
    match constraint {
        Constraint::TrackWidth => "Track width",
        Constraint::ViaDiameter => "Via diameter",
        Constraint::HoleSize => "Via hole",
        Constraint::Clearance => "Clearance",
        Constraint::Length => "Length",
        Constraint::ViaCount => "Via count",
        Constraint::SpokeGap => "Spoke gap",
        _ => "Spoke width",
    }
}

/// Why a net can't have these settings whatever the other rules say. Only what is different from `was` is looked at.
pub(super) fn alone(rules: &Rules, net: NetId, was: &NetRules, to: &NetRules) -> Result<(), String> {
    for (((_, constraint), was), to) in RANGES.into_iter().zip(was.ranges()).zip(to.ranges()) {
        if was != to {
            range(rules, constraint, to)?;
        }
    }
    if to.join == Some(PadJoin::SpokesOnHoles) {
        return Err("A net can't have spokes on through-hole pads only. Choose spokes, solid or none.".into());
    }
    if was.layers_off != to.layers_off && rules.board().copper().all(|layer| to.layers_off.contains(layer)) {
        return Err("No layer is left for tracks. Leave one on.".into());
    }
    match was.routing == to.routing {
        true => Ok(()),
        false => routing(rules, net, to),
    }
}

fn range(rules: &Rules, constraint: Constraint, to: &NetRange) -> Result<(), String> {
    let title = title(constraint);
    let said = |figure: Nm| match constraint {
        Constraint::ViaCount => figure.to_string(),
        _ => length(figure),
    };
    let figures = || [to.min, to.usual, to.max].into_iter().flatten();
    let may_be_none = matches!(
        constraint,
        Constraint::ViaCount | Constraint::Clearance | Constraint::Length
    );
    if figures().any(|figure| figure < 0 || (figure == 0 && !may_be_none)) {
        return Err(format!("{title} must be above 0."));
    }
    let pairs = [
        (("minimum", to.min), ("maximum", to.max)),
        (("minimum", to.min), ("usual one", to.usual)),
        (("usual one", to.usual), ("maximum", to.max)),
    ];
    for ((lower, a), (upper, b)) in pairs {
        if let (Some(a), Some(b)) = (a, b)
            && a > b
        {
            let (a, b) = (said(a), said(b));
            return Err(format!(
                "{title}: the {lower}, {a}, is over the {upper}, {b}. Lower it."
            ));
        }
    }
    let limits = &rules.facts.limits;
    let least = match constraint {
        Constraint::TrackWidth => limits.track_width,
        Constraint::ViaDiameter => limits.via_size,
        Constraint::HoleSize => limits.hole,
        Constraint::Clearance => limits.clearance,
        _ => 0,
    };
    match figures().min() {
        Some(figure) if figure < least => Err(below_board(title, figure, least)),
        _ => Ok(()),
    }
}

fn below_board(title: &str, figure: Nm, least: Nm) -> String {
    let (figure, least) = (length(figure), length(least));
    format!("{title} {figure} is below the board's {least}. Raise it, or lower the limit in the board setup.")
}

fn routing(rules: &Rules, net: NetId, to: &NetRules) -> Result<(), String> {
    let routing = &to.routing;
    if routing.priority > 100 {
        return Err("Routing priority must be 0 to 100.".into());
    }
    if let Some(start) = routing.topology.start() {
        let mut parts = rules
            .board()
            .footprints
            .iter()
            .filter(|part| part.uuid == start.footprint);
        let is_there = !start.footprint.is_empty()
            && parts.any(|part| part.pads.iter().any(|pad| pad.net == net && pad.number == start.number));
        if !is_there {
            return Err("The start pad isn't on this net. Choose another.".into());
        }
    }
    let Some(neck) = routing.neck else { return Ok(()) };
    let least = rules.facts.limits.track_width;
    if neck.width < least {
        return Err(below_board("Neck-down width", neck.width, least));
    }
    match neck.longest > 0 {
        true => Ok(()),
        false => Err("Neck-down length must be above 0.".into()),
    }
}

/// Why a net can't have its settings with what other rules ask of it. `rules` have them already.
pub(super) fn with_others(rules: &Rules, net: NetId, was: &NetRules, to: &NetRules) -> Result<(), String> {
    let changed = |constraint| {
        let of = |settings: &NetRules| settings.clone().range_mut(constraint).map(|range| *range);
        of(was) != of(to)
    };
    for constraint in [Constraint::TrackWidth, Constraint::ViaDiameter, Constraint::HoleSize] {
        if changed(constraint) {
            usual(constraint, &rules.in_force(net, constraint, None))?;
        }
    }
    if changed(Constraint::ViaDiameter) || changed(Constraint::HoleSize) {
        via(rules, net)?;
    }
    if (changed(Constraint::TrackWidth) || was.routing.neck != to.routing.neck)
        && let Some(neck) = to.routing.neck
        && let Some(width) = rules.in_force(net, Constraint::TrackWidth, None).new_copper()
        && neck.width >= width
    {
        let (neck, width) = (length(neck.width), length(width));
        return Err(format!(
            "Neck-down width {neck} must be below the track width, {width}."
        ));
    }
    Ok(())
}

/// The net's own usual figure has to be one that the other rules allow.
fn usual(constraint: Constraint, in_force: &InForce) -> Result<(), String> {
    let Some((usual, Origin::Net)) = &in_force.usual else {
        return Ok(());
    };
    let of = |origin: &Origin| match origin {
        Origin::Net => "this net".to_owned(),
        Origin::Class(name) => format!("net class {name}"),
        Origin::Rule(name) => format!("rule {name}"),
        Origin::Board | Origin::Area => "the board setup".to_owned(),
    };
    let (title, said) = (title(constraint), length(*usual));
    match (&in_force.min, &in_force.max) {
        (Some((min, by)), _) if usual < min => {
            let (min, by) = (length(*min), of(by));
            Err(format!(
                "{title} {said} is below the minimum of {by}, {min}. Set a minimum too."
            ))
        }
        (_, Some((max, by))) if usual > max => {
            let (max, by) = (length(*max), of(by));
            Err(format!(
                "{title} {said} is over the maximum of {by}, {max}. Set a maximum too."
            ))
        }
        _ => Ok(()),
    }
}

/// A new via must have copper around its hole.
fn via(rules: &Rules, net: NetId) -> Result<(), String> {
    let size = |constraint| rules.in_force(net, constraint, None).new_copper();
    let (Some(via), Some(hole)) = (size(Constraint::ViaDiameter), size(Constraint::HoleSize)) else {
        return Ok(());
    };
    if hole >= via {
        let (hole, via) = (length(hole), length(via));
        return Err(format!("Via hole {hole} must be smaller than the via, {via}."));
    }
    let least = rules
        .in_force(net, Constraint::AnnularWidth, None)
        .min
        .map_or(0, |(min, _)| min);
    let ring = (via - hole) / 2;
    match ring < least {
        true => {
            let (ring, least) = (length(ring), length(least));
            Err(format!(
                "Annular ring {ring} is below {least}. Use a larger via or a smaller hole."
            ))
        }
        false => Ok(()),
    }
}
