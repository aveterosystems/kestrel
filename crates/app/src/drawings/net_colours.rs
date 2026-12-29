//! The colours of nets in the drawings: which of the copper, connections and wires take them, and what they are.

use std::sync::Arc;

use ecad_model::{Board, ClassSettings, NetClass, NetSettings};
use ecad_render::NetColours;
use gpui::Context;
use serde::{Deserialize, Serialize};

use crate::workspace::{View, Workspace};

/// What of the board takes the colours of its nets. Wires on the schematic do unless it is off.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum NetColourMode {
    #[default]
    Copper,
    Ratsnest,
    Off,
}

impl NetColourMode {
    /// In the order the key goes through them, with what they are called.
    pub(crate) const ALL: [(Self, &str); 3] = [
        (Self::Copper, "All copper"),
        (Self::Ratsnest, "Ratsnest"),
        (Self::Off, "Off"),
    ];

    pub(crate) fn place(self) -> usize {
        self as usize
    }
}

impl Workspace {
    pub(crate) fn set_net_colours(&mut self, mode: NetColourMode, cx: &mut Context<Self>) {
        self.settings.net_colours = mode;
        self.sheet_style_changed(cx);
    }

    /// Goes on to the next mode, and says which that is as nothing may show it.
    pub(crate) fn cycle_net_colours(&mut self, cx: &mut Context<Self>) {
        let modes = NetColourMode::ALL;
        let (mode, name) = modes[(self.settings.net_colours.place() + 1) % modes.len()];
        self.set_net_colours(mode, cx);
        let none = if self.design.board.net_settings.has_colours() {
            ""
        } else {
            " No net has a colour yet."
        };
        self.flash(format!("Net colours: {}.{none}", name.to_lowercase()), cx);
    }

    /// The colours that the drawing of the board takes. Results have colours of their own.
    pub(crate) fn net_colours(&self) -> Option<NetColours> {
        let mode = self.settings.net_colours;
        if mode == NetColourMode::Off || self.view == View::Simulate {
            return None;
        }
        Some(NetColours {
            of: Arc::new(of_board(&self.design.board)?),
            on_copper: mode == NetColourMode::Copper,
            style: self.settings.seeing.net_style.drawn(),
            keeps_style: self.settings.seeing.keeps_style,
        })
    }
}

/// The colour of each net of a board, by its number. `None` if no net can have one.
fn of_board(board: &Board) -> Option<Vec<Option<u32>>> {
    let settings = &board.net_settings;
    if !settings.has_colours() {
        return None;
    }
    let of_class: Vec<_> = board
        .classes
        .iter()
        .map(|c| settings.board_colour("", &c.name))
        .collect();
    let of_net = |net: &ecad_model::Net| {
        let own = settings.colours.get(&net.name).copied();
        own.or_else(|| of_class.get(net.class as usize).copied().flatten())
    };
    Some(board.nets.iter().map(of_net).collect())
}

/// What gives the wires of a schematic their colours: of all the settings, only what those follow from, so that no
/// sheet has to be drawn again for another clearance.
pub(crate) fn of_sheets(settings: &NetSettings) -> Arc<NetSettings> {
    if settings.colours.is_empty() && settings.classes.iter().all(|class| class.sheet_colour.is_none()) {
        return Arc::default();
    }
    let only_colour = |class: &ClassSettings| ClassSettings {
        values: NetClass {
            name: class.values.name.clone(),
            ..Default::default()
        },
        board_colour: None,
        ..class.clone()
    };
    Arc::new(NetSettings {
        classes: settings.classes.iter().map(only_colour).collect(),
        ..settings.clone()
    })
}
