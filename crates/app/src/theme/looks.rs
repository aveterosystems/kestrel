//! What the user chose: dark or light, a scheme, and the colours of layers.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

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

const DARK_LAYERS: [u32; 8] = [
    0xe2533f, 0x5dbb63, 0xb18af0, 0x35b7cb, 0xe477b5, 0xb2bd40, 0x8a97f7, 0x3f86f2,
];

const LIGHT_LAYERS: [u32; 8] = [
    0xc4472a, 0x2a8a4a, 0x7a4cc2, 0x17809a, 0xb03f7f, 0x667a16, 0x5061c8, 0x1b62c2,
];

/// What the user chose, as it is saved.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub(crate) struct Looks {
    pub mode: Mode,
    /// The user's own values, or `None` while a built-in scheme is on.
    pub own: Option<Scheme>,
    pub scheme: String,
    /// Layer colours the user changed, by position in the stack.
    pub dark_layers: BTreeMap<usize, u32>,
    pub light_layers: BTreeMap<usize, u32>,
}

impl Looks {
    pub(crate) fn read(value: &Value) -> Self {
        let mut l = Self::default();
        take(value, "mode", &mut l.mode);
        take(value, "own", &mut l.own);
        take(value, "scheme", &mut l.scheme);
        take(value, "dark_layers", &mut l.dark_layers);
        take(value, "light_layers", &mut l.light_layers);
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

    pub(crate) fn my_layers(&mut self) -> &mut BTreeMap<usize, u32> {
        match self.mode {
            Mode::Dark => &mut self.dark_layers,
            Mode::Light => &mut self.light_layers,
        }
    }

    /// The colour of a copper layer. The last layer keeps the bottom's blue on boards of any size.
    pub(crate) fn layer(&self, i: usize, count: usize) -> u32 {
        let (mine, stock) = match self.mode {
            Mode::Dark => (&self.dark_layers, DARK_LAYERS),
            Mode::Light => (&self.light_layers, LIGHT_LAYERS),
        };
        mine.get(&i).copied().unwrap_or_else(|| {
            if i > 0 && i + 1 == count {
                stock[7]
            } else if i == 0 {
                stock[0]
            } else {
                stock[1 + (i - 1) % 6]
            }
        })
    }
}
