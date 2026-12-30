//! Routing whole nets: those that are selected, or all that are open. What that means is up to `ecad_actions`; this
//! holds what is chosen for it, and `popover` shows it. `unrouting` takes the tracks and vias of nets away again.

mod popover;
mod unrouting;

use std::time::Duration;

use ecad_actions::{
    Action, ROUTE_MINUTES, RouteOptions, SUPPLY_WIDTH, USUAL_ROUTE_MINUTES, USUAL_SUPPLY_WIDTH, has_power_layer,
    path_wants_areas,
};
use ecad_edit::Item;
use ecad_model::{LayerSet, NetId, Nm};
use ecad_route::ManyOptions;
use gpui::{Context, Window};

use crate::{
    editing::amount,
    overlays::Popover,
    workspace::{Workspace, drawn},
};

/// What is chosen for routing nets, and for unrouting them.
pub(crate) struct Autorouting {
    /// Every net, even though some are selected.
    pub all: bool,
    /// The layers not to use.
    pub without: LayerSet,
    /// Differential pairs are laid as single nets.
    pub pairs_apart: bool,
    /// Whether the supplies get areas first when all nets are routed, or as the layers of the board suggest.
    pub supply_areas: Option<bool>,
    /// Whether the way of the whole current gets areas when all nets are routed, or as the board suggests.
    pub path_areas: Option<bool>,
    /// How wide the tracks of supplies are, or 0 for the width of their class.
    pub supply_width: Nm,
    /// After so many minutes the best so far counts.
    pub minutes: f64,
}

impl Default for Autorouting {
    fn default() -> Self {
        Self {
            all: false,
            without: LayerSet::default(),
            pairs_apart: false,
            supply_areas: None,
            path_areas: None,
            supply_width: USUAL_SUPPLY_WIDTH,
            minutes: USUAL_ROUTE_MINUTES,
        }
    }
}

impl Workspace {
    /// Opens the choices for routing nets.
    pub(crate) fn ask_to_autoroute(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(why) = self.why_not_act() {
            return self.flash(why, cx);
        }
        self.autorouting.all = self.open_nets_selected().is_empty();
        self.open_popover(Popover::Autoroute, None, window, cx);
    }

    /// Why nets cannot be routed now.
    pub(crate) fn why_not_autoroute(&self) -> Option<&'static str> {
        (self.to_route() == Some(0)).then_some("Everything is routed.")
    }

    /// The nets of what is selected that have connections left to route.
    fn open_nets_selected(&self) -> Vec<NetId> {
        let connections = self.connections.as_ref();
        connections.map_or(Vec::new(), |known| known.state.nets_to_route(self.nets_selected()))
    }

    /// The nets of what is selected. Those of a part are the nets of its pads.
    pub(crate) fn nets_selected(&self) -> Vec<NetId> {
        let board = &self.design.board;
        let mut nets = self.lit_nets();
        for item in self.selected_on_board() {
            match item {
                Item::Footprint(n) => {
                    let part = board.footprints.get(n as usize);
                    nets.extend(part.iter().flat_map(|part| part.pads.iter()).map(|pad| pad.net));
                }
                item => nets.push(drawn(item).net(board)),
            }
        }
        nets.sort_unstable();
        nets.dedup();
        nets.retain(|net| *net != NetId::NONE);
        nets
    }

    /// Routes the chosen nets.
    pub(crate) fn autoroute(&mut self, cx: &mut Context<Self>) {
        let layers = self.editing.history().board().copper();
        let layers = layers.filter(|&layer| !self.autorouting.without.contains(layer));
        let many = ManyOptions {
            layers: layers.collect(),
            nets: match self.autorouting.all {
                true => Vec::new(),
                false => self.open_nets_selected(),
            },
            time: Some(Duration::from_secs_f64(self.autorouting.minutes * 60.)),
            ..ManyOptions::default()
        };
        let options = RouteOptions {
            many,
            pairs: !self.autorouting.pairs_apart,
            supply_areas: self.autorouting.all && self.adds_supply_areas(),
            path_areas: self.autorouting.all && self.adds_path_areas(),
            supply_width: self.autorouting.supply_width,
        };
        self.act(Action::RouteNets(options), cx);
    }

    fn adds_supply_areas(&self) -> bool {
        let usual = || has_power_layer(&self.design.board);
        self.autorouting.supply_areas.unwrap_or_else(usual)
    }

    fn adds_path_areas(&self) -> bool {
        let usual = || path_wants_areas(&self.design.board);
        self.autorouting.path_areas.unwrap_or_else(usual)
    }

    /// Takes the width that was typed.
    pub(crate) fn set_supply_width(&mut self, words: &str) -> Result<(), &'static str> {
        match amount::length(words, self.unit())? {
            width if SUPPLY_WIDTH.contains(&width) => self.autorouting.supply_width = width,
            _ => return Err("The width must be 0 to 5 mm. 0 is the net class's."),
        }
        Ok(())
    }

    /// Takes the minutes that were typed.
    pub(crate) fn set_route_minutes(&mut self, words: &str) -> Result<(), &'static str> {
        match amount::plain(words) {
            Ok(minutes) if ROUTE_MINUTES.contains(&minutes) => self.autorouting.minutes = minutes,
            _ => return Err("The time limit must be 0.5 to 120 minutes."),
        }
        Ok(())
    }
}
