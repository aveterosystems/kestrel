//! Writing what the silkscreen has to say: the references of the parts, and what connectors, their pins, buttons, lights
//! and the board are for. What that is comes from the design, by `ecad_needs`, and where it goes from `ecad_place`.
//!
//! - `asked`: reading what was asked for by name
//! - `wanted`: every marking of the board, what it is to say and its texts on the board now
//! - `captions`: those as captions to place, and what comes back as texts with a uuid
//! - `said`: what is said of it
//! - `wordings`: the texts as a list to correct

mod asked;
mod captions;
mod said;
mod wanted;
mod wordings;

use ecad_edit::Command;
use ecad_model::Nm;
use ecad_needs::MarkingKind;
use ecad_place::{Captions, place_names};
use serde_json::json;

use crate::{Done, Kind, Run};

pub(super) use captions::HEIGHT;
pub use wordings::{Wording, wordings};

pub(crate) const KIND: Kind = Kind {
    name: "place_names",
    about: "Writes the silkscreen after routing: references, and what connectors, pins, buttons, LEDs and the board are \
            for, by nets, values and loads. Says what it can't work out. Again replaces only its own texts.",
    takes: || {
        json!({
            "parts": { "type": "array", "items": { "type": "string" } },
            "kinds": { "type": "array", "items": { "enum": TextKind::ALL.map(TextKind::name) } },
            "text_mm": { "type": "number", "description": "Default 1." },
            "side": { "enum": OnSide::ALL.map(OnSide::name), "description": "Of through-hole parts." },
            "texts": {
                "type": "object",
                "description": "Other words: {\"J1\": \"24 V IN\", \"J2.1\": \"COM\", \"J1 warning\": \"HOT\", \
                                \"board\": \"Relay board\\nRev A\"}."
            }
        })
    },
    needs: &[],
    verbs: ("Placing", "Placed", "Couldn't place"),
    object: "silkscreen texts",
    needs_board: true,
    read: asked::read,
};

/// What to write on the silkscreen.
#[derive(Clone, Debug, PartialEq)]
pub struct Lettering {
    /// Only about these parts. Without them about all, and the board.
    pub parts: Option<Vec<u32>>,
    /// Texts of other kinds stay as they are.
    pub kinds: Vec<TextKind>,
    /// How tall letters at pins are. The others go by it.
    pub height: Option<Nm>,
    pub side: OnSide,
    /// Words to use instead of those from the design, by the name of what they are about. Empty for none.
    pub texts: Vec<(String, String)>,
}

impl Default for Lettering {
    fn default() -> Self {
        Self {
            parts: None,
            kinds: TextKind::ALL.to_vec(),
            height: None,
            side: OnSide::default(),
            texts: Vec::new(),
        }
    }
}

/// A sort of text on the silkscreen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextKind {
    References,
    Functions,
    Pins,
    Polarity,
    Warnings,
    Board,
}

impl TextKind {
    /// In the order they are shown.
    pub const ALL: [Self; 6] = [
        Self::References,
        Self::Functions,
        Self::Pins,
        Self::Polarity,
        Self::Warnings,
        Self::Board,
    ];

    /// What the assistant calls it.
    pub fn name(self) -> &'static str {
        match self {
            Self::References => "references",
            Self::Functions => "functions",
            Self::Pins => "pins",
            Self::Polarity => "polarity",
            Self::Warnings => "warnings",
            Self::Board => "board",
        }
    }

    fn of(kind: MarkingKind) -> Self {
        match kind {
            MarkingKind::Function => Self::Functions,
            MarkingKind::Pin => Self::Pins,
            MarkingKind::Mark => Self::Polarity,
            MarkingKind::Warning => Self::Warnings,
            MarkingKind::Title => Self::Board,
        }
    }
}

/// The side of the board for texts about parts whose pins go through it. Others are read where the part is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OnSide {
    /// Where the part is, or on the other side when there is no room.
    #[default]
    Part,
    Other,
    Both,
}

impl OnSide {
    /// In the order they are shown.
    pub const ALL: [Self; 3] = [Self::Part, Self::Other, Self::Both];

    /// What the assistant calls it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Part => "part",
            Self::Other => "other",
            Self::Both => "both",
        }
    }
}

pub(crate) fn run(asked: &Lettering, run: &Run) -> Result<Done, String> {
    let board = run.world.board();
    let wanted = wanted::Wanted::new(board, run.schematic, asked)?;
    let planned = captions::planned(board, &wanted, asked);
    let captions: Vec<_> = planned.iter().map(|plan| plan.caption.clone()).collect();
    let replaced = wanted.replaced(asked);
    let captions = Captions {
        all: &captions,
        replaced: &replaced,
    };
    let which = match asked.kinds.contains(&TextKind::References) {
        true => asked.parts.as_deref(),
        false => Some(&[][..]),
    };
    let watch = run.watch;
    let goes_on = || !watch.is_stopped();
    let names = place_names(run.world.rules(), which, captions, &goes_on).ok_or("Stopped. Nothing was changed.")?;

    let mut add = captions::texts(board, &planned, &names.captions);
    let mut remove = replaced;
    // What comes out the same isn't written again.
    remove.retain(|&text| {
        let is_same = |new: &(ecad_model::Text, u128)| captions::is_there(board, text, new);
        let same = add.iter().position(is_same);
        same.map(|same| add.remove(same)).is_none()
    });
    let said = said::Said {
        board,
        names: &names,
        wanted: &wanted,
        planned: &planned,
        written: add.len(),
        removed: remove.len(),
    };
    let (said, left, places) = (said.what(), said.left(), said.places());
    let commands = [
        (!names.hidden.is_empty()).then_some(Command::HideNames(names.hidden)),
        (!names.places.is_empty()).then_some(Command::PlaceNames(names.places)),
        (!add.is_empty() || !remove.is_empty()).then_some(Command::Mark { remove, add }),
    ];
    let commands: Vec<_> = commands.into_iter().flatten().collect();
    if commands.is_empty() {
        return Err([&[said], &left[..]].concat().join(" "));
    }
    Ok(Done {
        commands,
        said,
        left,
        places,
        ..Done::default()
    })
}
