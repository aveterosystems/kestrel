//! Saying what feeds each net, what parts take from it and the heat they give off, each with where that is from.

use std::collections::BTreeSet;

use ecad_edit::Command;
use ecad_model::{Board, NetId, Schematic};
use ecad_needs::{Circuit, Rail};
use ecad_sim::{Basis, Demand, Setup};
use serde_json::{Value, json};

use crate::{
    Action, Done, Kind, Run,
    given::Given,
    loads::{Subject, Supplies, gaps, loads_of},
    names,
    words::{counted, listed},
};

/// One thing that is said of the loads.
#[derive(Clone, Debug, PartialEq)]
pub struct LoadSaying {
    pub part: usize,
    /// Nothing for the heat a part gives off.
    pub net: Option<NetId>,
    pub figure: LoadFigure,
    pub basis: Basis,
}

/// What is said of a part, on a net or by itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LoadFigure {
    /// It feeds the net at so many volts.
    Feeds(f64),
    /// It takes this from the net.
    Takes(Demand),
    /// It gives off so many watts of heat.
    Warms(f64),
    /// What was said before no longer holds.
    Nothing,
}

pub(crate) const KIND: Kind = Kind {
    name: "set_loads",
    about: "Sets what feeds each net, what parts take from it and their heat, for simulate and the proposal.",
    takes: || {
        json!({ "loads": {
            "type": "array",
            "items": { "type": "object", "required": ["part"], "properties": {
                "part": { "type": "string" },
                "net": { "type": "string", "description": "Leave out for heat." },
                "volts": { "type": "number", "description": "The part feeds the net." },
                "amps": { "type": "number", "description": "Taken from the net." },
                "watts": { "type": "number", "description": "Power from the net, or heat if there is no net." },
                "source": { "type": "string", "description": "Title of the document, user or assistant." },
                "page": { "type": "string" },
                "why": { "type": "string", "description": "How it follows." },
                "remove": { "type": "boolean" },
            } },
        } })
    },
    needs: &["loads"],
    verbs: ("Setting", "Set", "Couldn't set"),
    object: "loads",
    needs_board: true,
    read,
};

const FIELDS: [&str; 9] = [
    "part", "net", "volts", "amps", "watts", "source", "page", "why", "remove",
];
/// No board has more volts, amperes or watts.
const MOST: f64 = 10_000.;

fn read(given: &Given) -> Result<Action, String> {
    let all = read_all(given.board, &given.given["loads"], true)?;
    if all.is_empty() {
        return Err(
            "loads has to be a list, such as [{\"part\": \"U1\", \"net\": \"+3V3\", \"amps\": 0.3, \
                    \"source\": \"assistant\", \"why\": \"typical while sending\"}]."
                .to_owned(),
        );
    }
    Ok(Action::SetLoads(all))
}

fn read_all(board: &Board, given: &Value, needs_source: bool) -> Result<Vec<LoadSaying>, String> {
    let all = given.as_array().map_or(&[][..], Vec::as_slice);
    let read = |one: &Value| {
        let name = one["part"].as_str().unwrap_or("A load");
        saying(board, one, needs_source).map_err(|why| match one["net"].as_str() {
            Some(net) => format!("{name} on {net}: {why}"),
            None => format!("{name}: {why}"),
        })
    };
    all.iter().map(read).collect()
}

fn saying(board: &Board, one: &Value, needs_source: bool) -> Result<LoadSaying, String> {
    let fields = one.as_object().ok_or("each load has to say its part.")?;
    if let Some(field) = fields.keys().find(|field| !FIELDS.contains(&field.as_str())) {
        return Err(format!("There is no {field}. It takes {}.", FIELDS.join(", ")));
    }
    let part = names::part(board, one["part"].as_str().ok_or("part is missing.")?)?;
    let net = one["net"].as_str().map(|net| names::net(board, net)).transpose()?;
    let is_on = |net| board.footprints[part].pads.iter().any(|pad| pad.net == net);
    if net.is_some_and(|net| !is_on(net)) {
        let own: BTreeSet<String> = board.footprints[part]
            .pads
            .iter()
            .filter(|pad| pad.net != NetId::NONE)
            .map(|pad| names::net_name(board, pad.net))
            .collect();
        return Err(format!("it has no pin there. It is on {}.", listed(own, 12)));
    }
    let figure = figure(one, net.is_some())?;
    let basis = match figure {
        // Whose word it is that something goes counts as well.
        LoadFigure::Nothing if one["source"] != "user" => Basis::Assumed(String::new()),
        LoadFigure::Nothing => Basis::default(),
        _ if needs_source => basis(one)?,
        _ => Basis::default(),
    };
    Ok(LoadSaying {
        part,
        net,
        figure,
        basis,
    })
}

fn figure(one: &Value, is_on_net: bool) -> Result<LoadFigure, String> {
    if one["remove"] == true {
        return Ok(LoadFigure::Nothing);
    }
    let number = |key: &str| match &one[key] {
        Value::Null => Ok(None),
        value => match value.as_f64().filter(|figure| (0.0..=MOST).contains(&figure.abs())) {
            Some(figure) if figure > 0. || key == "volts" && figure != 0. => Ok(Some(figure)),
            _ => Err(format!("{key} has to be a number above 0, and is {value}.")),
        },
    };
    match (number("volts")?, number("amps")?, number("watts")?) {
        (Some(volts), None, None) if is_on_net => Ok(LoadFigure::Feeds(volts)),
        (None, Some(amps), None) if is_on_net => Ok(LoadFigure::Takes(Demand::Amps(amps))),
        (None, None, Some(watts)) if is_on_net => Ok(LoadFigure::Takes(Demand::Watts(watts))),
        (None, None, Some(watts)) => Ok(LoadFigure::Warms(watts)),
        (None, None, None) => Err("give volts, amps or watts, or remove.".to_owned()),
        _ if !is_on_net => Err("volts and amps need a net.".to_owned()),
        _ => Err("give one of volts, amps and watts. What feeds a net and takes from another is two loads.".to_owned()),
    }
}

fn basis(one: &Value) -> Result<Basis, String> {
    let text = |key: &str| {
        let text = match &one[key] {
            Value::Number(number) => number.to_string(),
            value => value.as_str()?.trim().to_owned(),
        };
        (!text.is_empty()).then_some(text)
    };
    let why = text("why");
    match text("source").as_deref() {
        None => Err("source is missing: the title of the document, user, or assistant for what you assume.".to_owned()),
        Some("user") => Ok(Basis::User(why.unwrap_or_default())),
        Some("assistant") => match why {
            Some(why) => Ok(Basis::Assumed(why)),
            None => Err("why is missing: what the assumption rests on.".to_owned()),
        },
        Some(title) => match text("page") {
            Some(page) => Ok(Basis::Document {
                title: title.to_owned(),
                page,
                note: why.unwrap_or_default(),
            }),
            None => Err(format!("page is missing: where {title} says so.")),
        },
    }
}

pub(crate) fn run(all: &[LoadSaying], run: &Run) -> Result<Done, String> {
    let board = run.world.board();
    let before = loads_of(board);
    let mut setup = Setup::default();
    setup.set_loads(before.clone());
    let mut left = guard(all, board, &setup)?;
    apply(all, board, run.schematic, &mut setup)?;
    if setup.loads() == before {
        return Err("All of that is set already.".to_owned());
    }
    left.extend(gaps(board, run.schematic, &setup));
    let count = |is: fn(&LoadFigure) -> bool| all.iter().filter(|one| is(&one.figure)).count();
    let parts = [
        (count(|f| matches!(f, LoadFigure::Feeds(_))), "supply"),
        (count(|f| matches!(f, LoadFigure::Takes(_))), "load"),
        (count(|f| matches!(f, LoadFigure::Warms(_))), "heat source"),
    ];
    let set = parts.into_iter().filter(|(count, _)| *count > 0);
    let set: Vec<String> = set
        .map(|(count, one)| match (count, one) {
            (2.., "supply") => format!("{count} supplies"),
            _ => counted(count, one),
        })
        .collect();
    let removed = count(|f| *f == LoadFigure::Nothing);
    let is_assumed = |one: &&LoadSaying| one.basis.is_assumed() && one.figure != LoadFigure::Nothing;
    let assumed = all.iter().filter(is_assumed).count();
    let said = [
        (!set.is_empty()).then(|| format!("Set {}.", listed(set, 3))),
        (removed > 0).then(|| format!("Removed {}.", counted(removed, "load"))),
        (assumed > 0).then(|| format!("{assumed} assumed.")),
    ];
    let said = said.into_iter().flatten().collect::<Vec<_>>().join(" ");
    let text = setup.loads().text().map(Into::into);
    Ok(Done {
        left,
        ..Done::new([Command::Loads(text)], said)
    })
}

/// A setup with more loads, which are only tried and not kept.
pub fn tried(given: &Value, board: &Board, schematic: &Schematic, setup: &mut Setup) -> Result<(), String> {
    apply(&read_all(board, given, false)?, board, schematic, setup)
}

/// Refuses to change what the user has said unless they have said this too, and tells what else is changed.
fn guard(all: &[LoadSaying], board: &Board, setup: &Setup) -> Result<Vec<String>, String> {
    let mut changed = vec![];
    for one in all {
        for subject in subjects(one, board, setup) {
            let (Some(basis), Some(was)) = (subject.basis(setup), subject.figure(setup)) else {
                continue;
            };
            let name = subject.in_words();
            if basis.is_user() && !one.basis.is_user() {
                return Err(format!(
                    "Nothing was set: the user has set {name}, {was}. Ask them first, and give user as the source if they \
                     agree."
                ));
            }
            changed.push(format!("Before, {name} was {was}. Source: {}.", basis.in_words()));
        }
    }
    Ok(changed)
}

/// The figures there are that this one takes the place of.
fn subjects(one: &LoadSaying, board: &Board, setup: &Setup) -> Vec<Subject> {
    let part = board.footprints[one.part].reference().to_owned();
    let Some(net) = one.net.and_then(|net| board.nets.get(net.0 as usize)) else {
        return vec![Subject::Heat(part)];
    };
    let net = net.name.to_string();
    let load = Subject::Load { part, net: net.clone() };
    match one.figure {
        // What feeds a net can't take from it as well.
        LoadFigure::Feeds(_) => vec![Subject::Supply(net), load],
        _ => vec![load],
    }
    .into_iter()
    .filter(|subject| subject.basis(setup).is_some())
    .collect()
}

/// Supplies come first, whatever the order, as a load needs one.
fn apply(all: &[LoadSaying], board: &Board, schematic: &Schematic, setup: &mut Setup) -> Result<(), String> {
    let mut supplies = Supplies {
        board,
        schematic,
        setup,
    };
    let is_supply = |one: &&LoadSaying| matches!(one.figure, LoadFigure::Feeds(_));
    let (first, rest): (Vec<_>, Vec<_>) = all.iter().partition(is_supply);
    let circuit = Circuit::read(board, schematic);
    for one in first.into_iter().chain(rest) {
        let part = board.footprints[one.part].reference().to_owned();
        let net_name = |net: NetId| board.nets[net.0 as usize].name.to_string();
        let subject = match (one.net, one.figure) {
            (Some(net), LoadFigure::Feeds(volts)) => {
                supplies.feed(net, one.part, volts);
                Subject::Supply(net_name(net))
            }
            (Some(net), LoadFigure::Takes(draws)) => {
                supplies.draw(&rail(&circuit, net), one.part, Some(draws));
                let net = net_name(net);
                if Subject::Supply(net.clone()).basis(supplies.setup).is_none() {
                    let net = ecad_nets::net_short(&net);
                    return Err(format!(
                        "It isn't known what feeds {net}. Give that too, with its part and volts."
                    ));
                }
                Subject::Load { part, net }
            }
            (None, LoadFigure::Warms(watts)) => {
                supplies.warm(one.part, Some(watts));
                Subject::Heat(part)
            }
            (net, _) => {
                let subject = net.map_or(Subject::Heat(part.clone()), |net| Subject::Load {
                    part: part.clone(),
                    net: net_name(net),
                });
                if subject.basis(supplies.setup).is_none() {
                    return Err(format!("There is nothing to remove: {} isn't set.", subject.in_words()));
                }
                match net {
                    Some(net) => supplies.draw(&rail(&circuit, net), one.part, None),
                    None => supplies.warm(one.part, None),
                }
                continue;
            }
        };
        subject.set_basis(supplies.setup, one.basis.clone());
    }
    Ok(())
}

/// What the design says of a net.
fn rail(circuit: &Circuit, net: NetId) -> Rail {
    let found = circuit.rails([net]).pop();
    found.unwrap_or(Rail {
        net,
        volts: None,
        source: None,
        loads: vec![],
    })
}
