//! What the user chose of how the board is drawn to see one thing among many: through the layer in front, the lit net
//! beside the rest, and nets in their colours. It is kept from one start to the next.

use ecad_render::{NetStyle, Rest};
use gpui::Context;
use serde::{Deserialize, Serialize};

use crate::workspace::Workspace;

/// How weak the layer in front can be made. Below this it could no longer be told from the others.
pub(crate) const WEAKEST_FRONT: f32 = 0.2;

/// How much of what the user asks for the rest steps back when it goes grey and when it fades: all of it would leave
/// nothing to find one's way by, and grey copper is out of the way sooner.
const GREY: f32 = 0.72;
const FADED: f32 = 0.92;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Seeing {
    /// The current layer lets those below it show through, and how strong it still is.
    pub through: bool,
    pub front: f32,
    /// Beside a lit net the rest of the board goes grey rather than keep its colours, and how far it steps back.
    pub grey_rest: bool,
    pub rest: f32,
    /// The pointer has a line drawn round the whole net it is over.
    pub traces_nets: bool,
    pub net_style: Style,
    /// Copper keeps that style from afar.
    pub keeps_style: bool,
}

impl Default for Seeing {
    fn default() -> Self {
        Self {
            through: false,
            front: 0.6,
            grey_rest: true,
            rest: 0.8,
            traces_nets: true,
            net_style: Style::Checks,
            keeps_style: false,
        }
    }
}

/// How copper has the colour of its net.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Style {
    Solid,
    Checks,
    Stripes,
    Outline,
    Centre,
}

impl Style {
    pub(crate) const ALL: [(Self, &str); 5] = [
        (Self::Solid, "Solid"),
        (Self::Checks, "Checks"),
        (Self::Stripes, "Stripes"),
        (Self::Outline, "Outline"),
        (Self::Centre, "Centre"),
    ];

    pub(crate) fn drawn(self) -> NetStyle {
        match self {
            Self::Solid => NetStyle::Solid,
            Self::Checks => NetStyle::Checks,
            Self::Stripes => NetStyle::Stripes,
            Self::Outline => NetStyle::Outline,
            Self::Centre => NetStyle::Centre,
        }
    }
}

/// What the rest of the board does beside a lit net.
pub(crate) const RESTS: [(bool, &str); 2] = [(true, "Grey"), (false, "Fade")];

impl Seeing {
    /// The same within its limits, as it may come from a file.
    pub(crate) fn checked(self) -> Self {
        let within = |value: f32, least: f32, usual: f32| {
            if value.is_finite() {
                value.clamp(least, 1.)
            } else {
                usual
            }
        };
        let usual = Self::default();
        Self {
            front: within(self.front, WEAKEST_FRONT, usual.front),
            rest: within(self.rest, 0., usual.rest),
            ..self
        }
    }

    /// How solid the layer in front is.
    pub(crate) fn front_now(&self) -> f32 {
        if self.through { self.front } else { 1. }
    }

    pub(crate) fn rest_drawn(&self) -> Rest {
        Rest {
            grey: self.grey_rest,
            by: self.rest * if self.grey_rest { GREY } else { FADED },
        }
    }
}

impl Workspace {
    /// Changes how the board is drawn, and keeps that.
    pub(crate) fn see(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Seeing)) {
        change(&mut self.settings.seeing);
        self.settings.seeing = self.settings.seeing.checked();
        self.save_settings_soon(cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strengths_from_a_file_stay_within_their_limits() {
        let read = |front, rest| {
            Seeing {
                front,
                rest,
                ..Default::default()
            }
            .checked()
        };
        assert_eq!((read(0., 7.).front, read(0., 7.).rest), (WEAKEST_FRONT, 1.));
        assert_eq!((read(f32::NAN, f32::NAN).front, read(1., f32::NAN).rest), (0.6, 0.8));
    }

    #[test]
    fn the_layer_in_front_is_solid_until_it_is_to_be_seen_through() {
        let mut seeing = Seeing::default();
        assert_eq!(seeing.front_now(), 1.);
        seeing.through = true;
        assert_eq!(seeing.front_now(), 0.6);
    }

    #[test]
    fn the_rest_never_goes_away_altogether() {
        for grey_rest in [true, false] {
            let seeing = Seeing {
                grey_rest,
                rest: 1.,
                ..Default::default()
            };
            assert!(seeing.rest_drawn().by < 1. && seeing.rest_drawn().grey == grey_rest);
        }
    }
}
