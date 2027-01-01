//! Taking copper areas away.

use ecad_edit::{Command, Item};
use ecad_model::{Board, LayerId, NetId, Point, Zone};
use ecad_rules::shape::Area;
use serde_json::{Value, json};

use crate::{Action, Done, Kind, Run, given::Given, names::net_name, words::counted};

pub(crate) const KIND: Kind = Kind {
    name: "remove_area",
    about: "Removes copper areas of a net, but for locked ones.",
    takes: which,
    needs: &["net"],
    verbs: ("Removing", "Removed", "Couldn't remove"),
    object: "an area",
    needs_board: true,
    read,
};

/// What says which areas are meant.
pub(super) fn which() -> Value {
    json!({
        "net": { "type": "string" },
        "layer": { "type": "string", "description": "Only on this one." },
        "at_mm": { "type": "array", "items": { "type": "number" }, "description": "Only the one round this place: [x, y]." },
    })
}

/// Which areas are meant.
#[derive(Clone, Debug, PartialEq)]
pub struct Areas {
    pub net: NetId,
    pub layer: Option<LayerId>,
    /// Only those round this place.
    pub at: Option<Point>,
}

fn read(given: &Given) -> Result<Action, String> {
    Areas::read(given).map(Action::RemoveArea)
}

pub(crate) fn run(areas: &Areas, run: &Run) -> Result<Done, String> {
    let items = areas.items(run.world.board())?;
    let net = net_name(run.world.board(), areas.net);
    let said = format!("Removed {} of {net}.", counted(items.len(), "area"));
    Ok(Done::new([Command::Delete { items }], said))
}

impl Areas {
    pub(super) fn read(given: &Given) -> Result<Self, String> {
        let at = match &given.given["at_mm"] {
            Value::Null => None,
            value => {
                let both = value.as_array().filter(|both| both.len() == 2);
                let both = both.and_then(|both| Some(Point::mm(both[0].as_f64()?, both[1].as_f64()?)));
                Some(both.ok_or("at_mm takes a place as [x, y] in mm.")?)
            }
        };
        Ok(Self {
            net: given.net("net")?.ok_or("It needs net.")?,
            layer: given.layers("layer")?.first().copied(),
            at,
        })
    }

    /// Those that aren't locked, of which there is one at least.
    pub(super) fn items(&self, board: &Board) -> Result<Vec<Item>, String> {
        let its = (0..).zip(board.zones.iter()).filter(|(_, zone)| self.has(zone));
        let items: Vec<Item> = its
            .map(|(n, _)| Item::Zone(n))
            .filter(|item| !item.is_locked(board))
            .collect();
        let net = net_name(board, self.net);
        if items.is_empty() {
            return Err(format!(
                "There is no such area of {net}, or it is locked. {}",
                left(board, self.net)
            ));
        }
        Ok(items)
    }

    fn has(&self, zone: &Zone) -> bool {
        zone.keepout.is_none()
            && zone.net == self.net
            && self.layer.is_none_or(|layer| zone.layers.contains(layer))
            && self.at.is_none_or(|at| Area::new(zone.outline.clone()).contains(at))
    }
}

/// How many areas a net has.
fn left(board: &Board, net: NetId) -> String {
    let its = board
        .zones
        .iter()
        .filter(|zone| zone.net == net && zone.keepout.is_none());
    format!("It has {} in all.", counted(its.count(), "area"))
}
