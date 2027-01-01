//! Changing how copper areas that are there are filled, so that nothing has to be drawn again or over them.

use ecad_edit::{AreaSetting, Command, Setting};
use ecad_model::{Nm, PadJoin};
use serde_json::json;

use super::{areas, remove_area};
use crate::{Action, Done, Kind, Run, given::Given, names::net_name, words::counted};

pub(crate) const KIND: Kind = Kind {
    name: "set_area",
    about: "Changes copper areas of a net that are there.",
    takes: || {
        let mut takes = remove_area::which();
        takes["clearance_mm"] = json!({ "type": "number", "description": "To other nets." });
        takes["spokes"] = json!({ "type": "boolean", "description": "true: on all pads. false: on none." });
        takes
    },
    needs: &["net"],
    verbs: ("Changing", "Changed", "Couldn't change"),
    object: "an area",
    needs_board: true,
    read,
};

/// What changes in which areas.
#[derive(Clone, Debug, PartialEq)]
pub struct AreaChange {
    pub areas: remove_area::Areas,
    pub clearance: Option<Nm>,
    pub join: Option<PadJoin>,
}

fn read(given: &Given) -> Result<Action, String> {
    let clearance = given.length("clearance_mm", 0, 0.05..=5.0)?;
    let change = AreaChange {
        areas: remove_area::Areas::read(given)?,
        clearance: (clearance > 0).then_some(clearance),
        join: areas::joining(given)?,
    };
    if change.settings().next().is_none() {
        return Err("Give clearance_mm or spokes.".into());
    }
    Ok(Action::SetArea(change))
}

impl AreaChange {
    fn settings(&self) -> impl Iterator<Item = AreaSetting> {
        let clearance = self.clearance.map(AreaSetting::Clearance);
        clearance.into_iter().chain(self.join.map(AreaSetting::Join))
    }
}

pub(crate) fn run(change: &AreaChange, run: &Run) -> Result<Done, String> {
    let items = change.areas.items(run.world.board())?;
    let net = net_name(run.world.board(), change.areas.net);
    let said = format!("Changed {} of {net}.", counted(items.len(), "area"));
    let commands = change.settings().map(|to| Command::Set {
        items: items.clone(),
        to: Setting::Area(to),
    });
    Ok(Done::new(commands.collect::<Vec<_>>(), said))
}
