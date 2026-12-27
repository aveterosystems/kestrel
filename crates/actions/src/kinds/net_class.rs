//! Making net classes, and putting nets in them.

use std::sync::Arc;

use ecad_edit::{Command, NetEdit};
use ecad_model::{ClassSettings, NetClass, Nm};
use serde_json::json;

use crate::{
    Action, Done, Kind, Run,
    given::Given,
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
    about: "Sets the track width, clearance and vias that nets are routed with. Makes the class if there is none of that \
            name, and puts the nets in it. Do it before routing: supplies and other nets with much current need wider \
            tracks than signals. Tracks that are there keep their width. \"Default\" is the class of all other nets.",
    takes: || {
        let mut takes = json!({
            "class": { "type": "string" },
            "nets": { "type": "array", "items": { "type": "string" }, "description": "Nets to put in it." },
        });
        for (key, ..) in LENGTHS {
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
    if nets.is_empty() && values == NetClass::default() {
        return Err("Give nets to put in the class, or a length to set.".into());
    }
    Ok(Action::SetNetClass(ClassChange {
        class: class.into(),
        nets: nets
            .iter()
            .map(|net| given.board.nets[net.0 as usize].name.clone())
            .collect(),
        values,
    }))
}

pub(crate) fn run(change: &ClassChange, run: &Run) -> Result<Done, String> {
    let known = run.world.board().net_settings.class(&change.class).cloned();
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
    let mut edits = vec![match known {
        Some(class) => NetEdit::Class(Box::new(ClassSettings { values, ..class })),
        None => NetEdit::AddClass(Box::new(ClassSettings::new(values, 0))),
    }];
    if !change.nets.is_empty() {
        let (nets, class) = (change.nets.clone(), change.class.clone());
        edits.push(NetEdit::Move { nets, class });
        set.push(counted(change.nets.len(), "net"));
    }
    let said = format!("Class {}: {}.", change.class, listed(set, 10));
    Ok(Done::new(edits.into_iter().map(Command::Nets), said))
}
