//! Drawing single tracks where one says, the way a hand does it. Each goes round what is in its way within the rules, or
//! isn't drawn and says what stopped it.
//!
//! - `reading`: what was asked for
//! - `drawing`: laying one of them with the router for a hand
//! - `telling`: what came of each, with what is still open

mod drawing;
mod reading;
mod telling;

use std::sync::Arc;

use ecad_model::{LayerId, MM, Nm, Point, Rect};
use ecad_route::World;
use serde_json::json;

use crate::{Action, Done, Kind, Run};

pub(crate) const KIND: Kind = Kind {
    name: "draw_tracks",
    about: "Draws tracks where you say, like a hand would. Each starts at a pad or a place on copper and goes by the \
            places of its way. A layer in the way puts a via at the place before it. Between two places it keeps to \
            45° and goes round what is there, within every rule. One that has no room isn't drawn, and the answer says \
            where it stopped and what is in the way. Drawing a connection anew takes the old way out. Draw a few that \
            belong together at a time: the answer comes with a picture of the copper there.",
    takes: || {
        let place = json!({ "description": "A pad such as U1.3, or [x, y] in mm." });
        json!({ "tracks": { "type": "array", "items": {
            "type": "object",
            "properties": {
                "from": place,
                "way": { "type": "array",
                    "description": "In order: places, and layers such as B.Cu to go on there. It ends at a pad, at \
                                    copper of its net, or with nearest for the nearest open pad. Such as [[12, 30.5], \
                                    \"B.Cu\", [20, 30.5], \"F.Cu\", \"C4.1\"]." },
                "width_mm": { "type": "number", "description": "Default that of its net class." },
                "push": { "type": "boolean", "description": "Push other tracks aside in place of going round." },
            },
            "required": ["from", "way"],
        } } })
    },
    needs: &["tracks"],
    verbs: ("Drawing", "Drew", "Couldn't draw"),
    object: "tracks",
    needs_board: true,
    read: |given| Ok(Action::DrawTracks(reading::read(given)?)),
};

/// One track to draw.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawing {
    pub from: End,
    pub way: Vec<Step>,
    /// `None` takes what the rules prefer.
    pub width: Option<Nm>,
    /// Whether other tracks are pushed aside.
    pub push: bool,
}

/// A place to start at or to go to.
#[derive(Clone, Debug, PartialEq)]
pub enum End {
    /// The pads of one number of a part, by the numbers of the board.
    Pads {
        part: usize,
        pads: Vec<usize>,
    },
    Place(Point),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    To(End),
    /// On to another layer, through a via at the place before.
    Layer(LayerId),
    /// The nearest thing of the net that isn't joined yet.
    Nearest,
}

/// Room round what was drawn, in the picture of it.
const ROOM: Nm = MM;

pub(crate) fn run(drawings: &[Drawing], run: &Run) -> Result<Done, String> {
    let mut world: Arc<World> = run.world.clone();
    let mut done = Done::default();
    let (mut lines, mut drawn, mut around) = (Vec::new(), 0, Vec::new());
    for drawing in drawings {
        around.extend(drawing::places(drawing, world.board()));
        let name = telling::name(drawing, world.board());
        match drawing::lay(&world, drawing) {
            Ok(laid) => {
                let after = laid.command.on(world.board()).map_err(|why| why.to_string())?.board;
                world = world
                    .filled(&after, run.watch.stop)
                    .ok_or("Stopped. Nothing was changed.")?;
                lines.push(format!("{name}: {}", telling::drawn(&laid, world.board())));
                done.commands.push(laid.command);
                drawn += 1;
            }
            Err(why) => lines.push(format!("{name}: NOT DRAWN. {why}")),
        }
    }
    done.said = format!("Drew {drawn} of {}.", crate::words::counted(drawings.len(), "track"));
    done.left = lines;
    done.look = (!around.is_empty()).then(|| Rect::around(around).grown(ROOM));
    Ok(done)
}
