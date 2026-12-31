//! What the user chose: dark or light, a scheme, and the colours of layers.

use std::collections::BTreeMap;

use ecad_render::{Ready, copper_colour};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{BoardColour, ready_made};
use crate::settings::take;

/// Dark or light.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Mode {
    #[default]
    Dark,
    Light,
}

/// The three values a scheme is made of. `chroma` is in thousandths.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Scheme {
    pub hue: f32,
    pub chroma: f32,
    pub accent: u32,
}

pub(crate) const fn scheme(hue: f32, chroma: f32, accent: u32) -> Scheme {
    Scheme { hue, chroma, accent }
}

pub(crate) const SCHEMES: [(&str, Scheme); 6] = [
    ("Graphite", scheme(262., 8., 0xf0b93a)),
    ("Midnight", scheme(262., 30., 0x7db0ff)),
    ("Forest", scheme(168., 18., 0x79d3a2)),
    ("Plum", scheme(325., 22., 0xe0a3ea)),
    ("Clay", scheme(45., 14., 0xf08a5d)),
    ("Plain", scheme(0., 0., 0xc9ced4)),
];

/// What the user chose, as it is saved.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub(crate) struct Looks {
    pub mode: Mode,
    /// The mode is that of the system, and changes with it.
    pub follows_system: bool,
    /// The user's own values, or `None` while a built-in scheme is on.
    pub own: Option<Scheme>,
    pub scheme: String,
    /// Layer colours the user changed, by position in the stack.
    pub dark_layers: BTreeMap<usize, u32>,
    pub light_layers: BTreeMap<usize, u32>,
    /// The same for everything else on the board.
    pub dark_board: BTreeMap<BoardColour, u32>,
    pub light_board: BTreeMap<BoardColour, u32>,
    /// The ready-made colours that those start from, by name. Empty for the first.
    pub dark_ready: String,
    pub light_ready: String,
}

impl Looks {
    pub(crate) fn read(value: &Value) -> Self {
        let mut l = Self::default();
        take(value, "mode", &mut l.mode);
        take(value, "follows_system", &mut l.follows_system);
        take(value, "own", &mut l.own);
        take(value, "scheme", &mut l.scheme);
        take(value, "dark_layers", &mut l.dark_layers);
        take(value, "light_layers", &mut l.light_layers);
        take_colours(value, "dark_board", &mut l.dark_board);
        take_colours(value, "light_board", &mut l.light_board);
        take(value, "dark_ready", &mut l.dark_ready);
        take(value, "light_ready", &mut l.light_ready);
        if let Some(s) = &mut l.own {
            s.hue = s.hue.clamp(0., 360.);
            s.chroma = s.chroma.clamp(0., 50.);
            s.accent &= 0xffffff;
        }
        l
    }

    pub(crate) fn scheme(&self) -> Scheme {
        self.own
            .unwrap_or_else(|| SCHEMES.iter().find(|(n, _)| *n == self.scheme).unwrap_or(&SCHEMES[0]).1)
    }

    /// Whether the user has changed a colour of the board in this mode.
    pub(crate) fn has_own_colours(&self) -> bool {
        !self.own_layers().is_empty() || !self.own_board().is_empty()
    }

    /// Goes back to the ready-made colours.
    pub(crate) fn reset_colours(&mut self) {
        self.my_layers().clear();
        self.my_board().clear();
    }

    /// The colours of copper layers the user changed in this mode.
    pub(crate) fn own_layers(&self) -> &BTreeMap<usize, u32> {
        match self.mode {
            Mode::Dark => &self.dark_layers,
            Mode::Light => &self.light_layers,
        }
    }

    pub(crate) fn my_layers(&mut self) -> &mut BTreeMap<usize, u32> {
        match self.mode {
            Mode::Dark => &mut self.dark_layers,
            Mode::Light => &mut self.light_layers,
        }
    }

    /// The same for everything but copper.
    pub(crate) fn own_board(&self) -> &BTreeMap<BoardColour, u32> {
        match self.mode {
            Mode::Dark => &self.dark_board,
            Mode::Light => &self.light_board,
        }
    }

    pub(crate) fn my_board(&mut self) -> &mut BTreeMap<BoardColour, u32> {
        match self.mode {
            Mode::Dark => &mut self.dark_board,
            Mode::Light => &mut self.light_board,
        }
    }

    /// Which of the ready-made colours of this mode it starts from, by its place.
    pub(crate) fn ready_place(&self) -> usize {
        let name = match self.mode {
            Mode::Dark => &self.dark_ready,
            Mode::Light => &self.light_ready,
        };
        ready_made(self.mode).iter().position(|(n, _)| n == name).unwrap_or(0)
    }

    pub(crate) fn ready(&self) -> Ready {
        ready_made(self.mode)[self.ready_place()].1
    }

    /// Starts from others. What the user changed stays as it is.
    pub(crate) fn start_from(&mut self, place: usize) {
        let name = ready_made(self.mode).get(place).map_or("", |(name, _)| name);
        match self.mode {
            Mode::Dark => self.dark_ready = name.to_owned(),
            Mode::Light => self.light_ready = name.to_owned(),
        }
    }

    /// The colour of a copper layer.
    pub(crate) fn layer(&self, i: usize, count: usize) -> u32 {
        let own = self.own_layers().get(&i).copied();
        own.unwrap_or_else(|| copper_colour(self.ready(), self.mode == Mode::Dark, i, count))
    }
}

/// Takes each colour that still means something, so that one from a later version costs only itself.
fn take_colours(value: &Value, key: &str, to: &mut BTreeMap<BoardColour, u32>) {
    let saved = value.get(key).and_then(Value::as_object);
    to.extend(saved.into_iter().flatten().filter_map(|(name, colour)| {
        let what = BoardColour::deserialize(&Value::from(name.as_str())).ok()?;
        Some((what, u32::try_from(colour.as_u64()?).ok()? & 0xffffff))
    }));
}
