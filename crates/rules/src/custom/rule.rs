//! One rule with its constraints.

use ecad_model::{Board, LayerId, LayerSet, Nm, PadJoin, Severity};

use super::brackets::Item;
use super::{CustomRule, Demand, Kinds, Problem};
use crate::Constraint;
use crate::expression::{self, Expression};
use crate::facts::Facts;

pub(super) fn read(list: &Item, facts: &Facts, problems: &mut Vec<Problem>) -> CustomRule {
    let mut rule = CustomRule {
        name: "".into(),
        condition: None,
        layers: None,
        severity: None,
        demands: Vec::new(),
    };
    let mut parts = list.rest();
    match parts.first().and_then(Item::word) {
        Some(name) => {
            rule.name = name.into();
            parts = &parts[1..];
        }
        None => problems.push(Problem::new(list.line, "the rule has no name")),
    }
    for part in parts {
        if let Err(text) = read_part(part, &mut rule, facts) {
            problems.push(Problem::new(part.line, text));
        }
    }
    rule
}

fn read_part(part: &Item, rule: &mut CustomRule, facts: &Facts) -> Result<(), String> {
    match part.head() {
        Some("constraint") => {
            let demand = demand(part)?;
            if rule.demands.iter().any(|d| d.constraint == demand.constraint) {
                return Err("the rule has this constraint twice".to_owned());
            }
            rule.demands.push(demand);
        }
        Some("condition") => {
            let source = only_word(part)?;
            // An empty condition always holds.
            rule.condition = match source.trim() {
                "" => None,
                _ => Some(Expression::parse(source)?),
            };
        }
        Some("layer") if rule.layers.is_some() => return Err("the rule has its layer twice".to_owned()),
        Some("layer") => rule.layers = Some(layers(only_word(part)?, facts)?),
        Some("severity") => rule.severity = Some(severity(only_word(part)?)?),
        _ => return Err("only \"constraint\", \"condition\", \"layer\" and \"severity\" can be in a rule".to_owned()),
    }
    Ok(())
}

fn only_word<'a>(part: &'a Item) -> Result<&'a str, String> {
    match part.rest() {
        [one] if one.word().is_some() => Ok(one.word().unwrap_or("")),
        _ => Err(format!("\"{}\" needs one value", part.head().unwrap_or(""))),
    }
}

fn layers(name: &str, facts: &Facts) -> Result<LayerSet, String> {
    let found = match name {
        "outer" => outer(&facts.board),
        "inner" => {
            let outer = outer(&facts.board);
            facts.board.copper().filter(|&l| !outer.contains(l)).collect()
        }
        _ => facts.layers_named(name),
    };
    // A layer that KiCad knows but this board has not is no mistake.
    let is_inner = name.strip_prefix("In").and_then(|n| n.strip_suffix(".Cu")).is_some();
    if found == LayerSet::default() && !is_inner && name != "inner" {
        return Err(format!("there is no layer \"{name}\""));
    }
    Ok(found)
}

fn outer(board: &Board) -> LayerSet {
    let ends: [Option<LayerId>; 2] = [board.copper().next(), board.copper().last()];
    ends.into_iter().flatten().collect()
}

fn severity(name: &str) -> Result<Severity, String> {
    Ok(match name {
        "ignore" => Severity::Ignore,
        "warning" => Severity::Warning,
        "error" => Severity::Error,
        "exclusion" => Severity::Excluded,
        _ => {
            return Err(format!(
                "\"{name}\" is not a severity: use ignore, warning, error or exclusion"
            ));
        }
    })
}

fn demand(part: &Item) -> Result<Demand, String> {
    let Some((name, values)) = part
        .rest()
        .split_first()
        .and_then(|(name, rest)| Some((name.word()?, rest)))
    else {
        return Err("the constraint has no kind".to_owned());
    };
    let constraint = Constraint::named(name).ok_or_else(|| format!("\"{name}\" is not a constraint"))?;
    let mut demand = Demand {
        constraint,
        min: None,
        opt: None,
        max: None,
        in_time: false,
        within_pairs: false,
        forbids: Kinds::default(),
        join: PadJoin::Spokes,
        test: None,
    };
    let word = |item: Option<&Item>| item.and_then(Item::word).unwrap_or("").to_owned();
    match constraint {
        Constraint::Disallow => {
            for item in values {
                demand.forbids = demand.forbids.and(kinds(&word(Some(item)))?);
            }
        }
        Constraint::ZoneConnection => demand.join = join(&word(values.first()))?,
        Constraint::MinimumSpokes => {
            let count = word(values.first());
            demand.min = Some(
                count
                    .parse()
                    .map_err(|_| format!("\"{count}\" is not a whole number"))?,
            );
        }
        Constraint::Assertion => demand.test = Some(Expression::parse(&word(values.first()))?),
        _ => values.iter().try_for_each(|item| limit(item, &mut demand))?,
    }
    Ok(demand)
}

fn kinds(name: &str) -> Result<Kinds, String> {
    Ok(match name {
        "track" => Kinds::TRACKS,
        "via" => Kinds::VIAS,
        "through_via" => Kinds::THROUGH_VIAS,
        "blind_via" => Kinds::BLIND_VIAS,
        "buried_via" => Kinds::BURIED_VIAS,
        "micro_via" => Kinds::MICRO_VIAS,
        "pad" => Kinds::PADS,
        "zone" => Kinds::ZONES,
        "text" => Kinds::TEXTS,
        "graphic" => Kinds::GRAPHICS,
        "hole" => Kinds::HOLES,
        "footprint" => Kinds::FOOTPRINTS,
        _ => return Err(format!("\"{name}\" is not something a rule can forbid")),
    })
}

fn join(name: &str) -> Result<PadJoin, String> {
    Ok(match name {
        "solid" => PadJoin::Solid,
        "thermal_reliefs" => PadJoin::Spokes,
        "none" => PadJoin::None,
        _ => {
            return Err(format!(
                "\"{name}\" is not a connection: use solid, thermal_reliefs or none"
            ));
        }
    })
}

/// `(min 0.2mm)`, `(opt …)`, `(max …)` or `(within_diff_pairs)`.
fn limit(item: &Item, demand: &mut Demand) -> Result<(), String> {
    if item.head() == Some("within_diff_pairs") && demand.constraint == Constraint::Skew {
        demand.within_pairs = true;
        return Ok(());
    }
    let (value, in_time) = value(&item.text_after_head(), demand.constraint)?;
    let is_first = demand.min.or(demand.opt).or(demand.max).is_none();
    if !is_first && in_time != demand.in_time {
        return Err("a constraint cannot have both lengths and times".to_owned());
    }
    demand.in_time = in_time;
    match item.head() {
        Some("min") => demand.min = Some(value),
        Some("opt") => demand.opt = Some(value),
        Some("max") => demand.max = Some(value),
        _ => return Err("only \"min\", \"opt\" and \"max\" can be here".to_owned()),
    }
    Ok(())
}

/// A number, and whether it is a time.
fn value(source: &str, constraint: Constraint) -> Result<(Nm, bool), String> {
    use Constraint::*;
    let number = expression::number(source)?;
    let has_units = source.contains(char::is_alphabetic);
    let is_plain = matches!(
        constraint,
        ViaCount | MinimumSpokes | TrackAngle | ViaDangling | BridgedMask
    );
    let in_time = source.contains("ps") || source.contains("fs");
    if is_plain && has_units {
        return Err(format!("\"{source}\" must have no unit"));
    }
    if !is_plain && !has_units && number != 0.0 {
        return Err(format!("\"{source}\" needs a unit, such as mm"));
    }
    if in_time && !matches!(constraint, Length | Skew) {
        return Err("only lengths and skews can be times".to_owned());
    }
    Ok((number.round() as Nm, in_time))
}
