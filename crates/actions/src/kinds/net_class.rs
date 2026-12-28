//! Making net classes, and putting nets in them. Widths can be asked for by the impedance they are to give.

use std::sync::Arc;

use ecad_edit::{Command, NetEdit};
use ecad_model::{ClassSettings, NetClass, NetId, Nm};
use ecad_sim::impedance::Arrangement;
use serde_json::json;

use crate::{
    Action, Done, Kind, Run,
    given::Given,
    widths::{OHMS, sized},
    words::{counted, listed, mm},
};

/// What to change of a class. It is made if there is none of this name.
#[derive(Clone, Debug, PartialEq)]
pub struct ClassChange {
    pub class: Arc<str>,
    /// The whole names of the nets to put in it.
    pub nets: Vec<Arc<str>>,
    /// What stays as it is, is `None`.
    pub values: NetClass,
    /// The impedance that the track width is to give, in ohms.
    pub track_ohms: Option<f64>,
    /// The same between the halves of a pair, for the pair width and gap.
    pub pair_ohms: Option<f64>,
}

type Length = fn(&mut NetClass) -> &mut Option<Nm>;

/// The lengths of a class, by what the assistant calls them and what people do.
const LENGTHS: [(&str, &str, Length); 6] = [
    ("track_mm", "track width", |class| &mut class.track_width),
    ("clearance_mm", "clearance", |class| &mut class.clearance),
    ("via_mm", "via size", |class| &mut class.via_size),
    ("hole_mm", "via hole", |class| &mut class.via_drill),
    ("pair_track_mm", "pair width", |class| &mut class.pair_width),
    ("pair_gap_mm", "pair gap", |class| &mut class.pair_gap),
];

pub(crate) const KIND: Kind = Kind {
    name: "set_net_class",
    about: "Sets the track width, clearance and vias that nets are routed with. Makes the class if there is \
            none. Do it before routing: tracks that are there keep their width. \"Default\" is \
            the class of all other nets. track_ohm and pair_ohm work the widths out from the stackup, such as 90 for USB.",
    takes: || {
        let mut takes = json!({
            "class": { "type": "string" },
            "nets": { "type": "array", "items": { "type": "string" } },
        });
        for (key, ..) in LENGTHS {
            takes[key] = json!({ "type": "number" });
        }
        for key in ["track_ohm", "pair_ohm"] {
            takes[key] = json!({ "type": "number" });
        }
        takes
    },
    needs: &["class"],
    verbs: ("Setting", "Set", "Couldn't set"),
    object: "a net class",
    needs_board: true,
    read,
};

fn read(given: &Given) -> Result<Action, String> {
    let class = given.given["class"].as_str().map(str::trim).unwrap_or_default();
    if class.is_empty() {
        return Err("class has to be the name of a net class.".into());
    }
    let nets = given.nets("nets")?;
    let mut values = NetClass::default();
    for (key, _, length) in LENGTHS {
        if !given.given[key].is_null() {
            *length(&mut values) = Some(given.length(key, 0, 0.01..=50.0)?);
        }
    }
    let (track_ohms, pair_ohms) = (ohms(given, "track_ohm")?, ohms(given, "pair_ohm")?);
    let both = [
        (track_ohms, "track_ohm", "track_mm"),
        (pair_ohms, "pair_ohm", "pair_track_mm"),
    ];
    if let Some((_, by, width)) = both
        .iter()
        .find(|(ohms, _, key)| ohms.is_some() && !given.given[*key].is_null())
    {
        return Err(format!("Give {by} or {width}, not both."));
    }
    let has_ohms = track_ohms.or(pair_ohms).is_some();
    if nets.is_empty() && values == NetClass::default() && !has_ohms {
        return Err("Give nets to put in the class, or a length to set.".into());
    }
    Ok(Action::SetNetClass(ClassChange {
        class: class.into(),
        nets: nets
            .iter()
            .map(|net| given.board.nets[net.0 as usize].name.clone())
            .collect(),
        values,
        track_ohms,
        pair_ohms,
    }))
}

fn ohms(given: &Given, key: &str) -> Result<Option<f64>, String> {
    let value = &given.given[key];
    if value.is_null() {
        return Ok(None);
    }
    let figure = value.as_f64().filter(|ohms| OHMS.contains(ohms));
    figure
        .map(Some)
        .ok_or_else(|| format!("{key} has to be a number from 10 to 300, and is {value}."))
}

pub(crate) fn run(change: &ClassChange, run: &Run) -> Result<Done, String> {
    let board = run.world.board();
    let known = board.net_settings.class(&change.class).cloned();
    let mut values = match &known {
        Some(class) => class.values.clone(),
        None => NetClass {
            name: change.class.clone(),
            ..NetClass::default()
        },
    };
    let mut wanted = change.values.clone();
    let mut set = Vec::new();
    for (_, name, length) in LENGTHS {
        if let Some(value) = *length(&mut wanted) {
            *length(&mut values) = Some(value);
            set.push(format!("{name} {}", mm(value)));
        }
    }
    // By the clearance that the class has now, as the halves of a pair keep that from each other.
    let clearance = values
        .clearance
        .or_else(|| board.net_settings.class("Default")?.values.clearance);
    let top = board.copper().next().ok_or("The board has no copper layers.")?;
    let on = &board.layers[top.0 as usize].name;
    let mut ground = None;
    if let Some(ohms) = change.track_ohms {
        let line = sized(board, top, ohms, false, clearance)?.line;
        values.track_width = Some(line.width);
        set.push(format!("track width {} for {ohms} Ω on {on}", mm(line.width)));
        ground = line.beside;
    }
    if let Some(ohms) = change.pair_ohms {
        let line = sized(board, top, ohms, true, clearance)?.line;
        ground = line.beside;
        values.pair_width = Some(line.width);
        set.push(format!("pair width {}", mm(line.width)));
        if let Arrangement::Pair { gap } = line.arrangement {
            values.pair_gap = Some(gap);
            set.push(format!("pair gap {} for {ohms} Ω on {on}", mm(gap)));
        }
    }
    let mut edits = vec![match known {
        Some(class) => NetEdit::Class(Box::new(ClassSettings { values, ..class })),
        None => NetEdit::AddClass(Box::new(ClassSettings::new(values, 0))),
    }];
    if !change.nets.is_empty() {
        let (nets, class) = (change.nets.clone(), change.class.clone());
        edits.push(NetEdit::Move { nets, class });
        set.push(counted(change.nets.len(), "net"));
    }
    let mut said = format!("Class {}: {}.", change.class, listed(set, 10));
    if change.pair_ohms.is_some() || change.values.pair_gap.is_some() {
        said += &without_mate(change, run);
    }
    let has_area = board
        .zones
        .iter()
        .any(|zone| zone.keepout.is_none() && zone.layers.contains(top));
    if let Some(space) = ground.filter(|_| !has_area) {
        let space = mm(space);
        said += &format!(" That counts ground beside it on {on}, {space} away. Without it the impedance is higher.");
    }
    Ok(Done::new(edits.into_iter().map(Command::Nets), said))
}

/// Names the nets that no pair can be laid with, as KiCad and we know the halves of a pair by their names.
fn without_mate(change: &ClassChange, run: &Run) -> String {
    let nets = &run.world.board().nets;
    let place = |name: &&Arc<str>| nets.iter().position(|net| net.name == **name);
    let alone = change.nets.iter().filter(|name| {
        let net = place(name).map(|at| NetId(at as u32));
        net.is_none_or(|net| run.world.rules().pair(net).is_none())
    });
    let alone: Vec<String> = alone.map(|name| name.trim_start_matches('/').to_owned()).collect();
    if alone.is_empty() {
        return String::new();
    }
    let names = listed(alone, 4);
    format!(
        " Not half of a pair by name: {names}. The names of a pair are the same but for P and N, or + and −, at the end."
    )
}
