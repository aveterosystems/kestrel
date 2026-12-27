//! What the dimension tool makes next. It is remembered between runs.

use ecad_dimension::usual_past;
use ecad_model::*;
use serde::{Deserialize, Serialize};

/// How new dimensions are made. The width of their lines and the size of their text come from the layer.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct DimensionChoices {
    pub kind: Kind,
    /// `None` for the unit that the window has then, which it starts with in each run.
    #[serde(skip)]
    unit: Option<DimensionUnit>,
    #[serde(with = "SavedUnitShown")]
    unit_shown: UnitShown,
    precision: u8,
    is_short: bool,
    /// Whether the text of a linear one stands on the crossbar.
    is_inline: bool,
    is_aligned: bool,
    is_inward: bool,
    arrow: Nm,
    gap: Nm,
    #[serde(with = "SavedBorder")]
    frame: TextBorder,
}

impl Default for DimensionChoices {
    fn default() -> Self {
        Self {
            kind: Kind::default(),
            unit: None,
            unit_shown: UnitShown::Plain,
            precision: 2,
            is_short: false,
            is_inline: false,
            is_aligned: true,
            is_inward: false,
            // KiCad's, from `pcbnew/board_design_settings.cpp`.
            arrow: 1_270_000,
            gap: MM / 2,
            frame: TextBorder::None,
        }
    }
}

/// The kinds there are, without what only one that is placed has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Kind {
    /// Across or down.
    #[default]
    Linear,
    Aligned,
    Radius,
    Leader,
    Centre,
}

pub(crate) const KINDS: [(Kind, &str); 5] = [
    (Kind::Linear, "Linear"),
    (Kind::Aligned, "Aligned"),
    (Kind::Radius, "Radius"),
    (Kind::Leader, "Leader"),
    (Kind::Centre, "Centre mark"),
];

#[derive(Serialize, Deserialize)]
#[serde(remote = "UnitShown", rename_all = "lowercase")]
enum SavedUnitShown {
    No,
    Plain,
    InBrackets,
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "TextBorder", rename_all = "lowercase")]
enum SavedBorder {
    None,
    Box,
    Circle,
}

impl Kind {
    pub(crate) fn of(kind: DimensionKind) -> Self {
        match kind {
            DimensionKind::Orthogonal { .. } => Self::Linear,
            DimensionKind::Aligned => Self::Aligned,
            DimensionKind::Radial { .. } => Self::Radius,
            DimensionKind::Leader { .. } => Self::Leader,
            DimensionKind::Centre => Self::Centre,
        }
    }

    /// How many clicks make one: the measured places, and then the crossbar if it has one.
    pub(crate) fn clicks(self) -> usize {
        match self {
            Self::Linear | Self::Aligned => 3,
            _ => 2,
        }
    }

    pub(crate) fn note(self, clicks: usize) -> &'static str {
        match (self, clicks) {
            (Self::Linear | Self::Aligned, 0) => "Click the first point.",
            (Self::Linear | Self::Aligned, 1) => "Click the second point.",
            (Self::Linear | Self::Aligned, _) => "Click to place it.",
            (Self::Radius, 0) => "Click the centre.",
            (Self::Radius, _) => "Click the circle or arc.",
            (Self::Leader, 0) => "Click what it points at.",
            (Self::Leader, _) => "Click to place the text.",
            (Self::Centre, 0) => "Click the centre.",
            (Self::Centre, _) => "Click how far it reaches.",
        }
    }
}

impl DimensionChoices {
    /// The next dimension, that measures nothing yet. `text` and `line_width` are those of its layer, and `own` is the
    /// unit of the window.
    pub(super) fn dimension(&self, text: Text, line_width: Nm, own: DimensionUnit) -> Dimension {
        let kind = match self.kind {
            Kind::Linear => DimensionKind::Orthogonal { is_upright: false },
            Kind::Aligned => DimensionKind::Aligned,
            // As long as KiCad makes it.
            Kind::Radius => DimensionKind::Radial { on: 3 * self.arrow },
            Kind::Leader => DimensionKind::Leader { frame: self.frame },
            Kind::Centre => DimensionKind::Centre,
        };
        let is_leader = self.kind == Kind::Leader;
        Dimension {
            kind,
            start: text.at,
            end: text.at,
            height: 0,
            layer: text.layer,
            style: DimensionStyle {
                line_width,
                arrow: self.arrow,
                is_inward: self.is_inward,
                gap: self.gap,
                past: usual_past(self.arrow),
            },
            value: DimensionValue {
                said: is_leader.then(|| "".into()),
                prefix: if self.kind == Kind::Radius { "R " } else { "" }.into(),
                suffix: "".into(),
                unit: Some(self.unit.unwrap_or(own)),
                unit_shown: if is_leader { UnitShown::No } else { self.unit_shown },
                precision: self.precision,
                is_short: self.is_short,
            },
            text_place: match self.is_inline {
                true => TextPlace::Inline,
                false => TextPlace::Outside,
            },
            is_aligned: self.is_aligned && !is_leader,
            text: (self.kind != Kind::Centre).then_some(text),
        }
    }

    /// Makes the next ones like this one, which came from [`Self::dimension`].
    pub(super) fn follow(&mut self, like: &Dimension, own: DimensionUnit) {
        if let DimensionKind::Leader { frame } = like.kind {
            self.frame = frame;
        } else {
            (self.unit_shown, self.is_aligned) = (like.value.unit_shown, like.is_aligned);
        }
        self.unit = like.value.unit.filter(|unit| *unit != own);
        self.precision = like.value.precision;
        self.is_short = like.value.is_short;
        self.is_inline = like.text_place == TextPlace::Inline;
        self.is_inward = like.style.is_inward;
        (self.arrow, self.gap) = (like.style.arrow, like.style.gap);
    }
}
