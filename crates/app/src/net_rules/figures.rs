//! The figures that a net can have of its own, and the rows of boxes for them.

use ecad_model::{MM, NeckDown, Nm};
use ecad_rules::{Constraint, InForce, NetRange, NetRules, Origin};

use crate::{editing::amount, settings::Unit};

/// How far a neck-down may run when only its width has been typed so far.
const USUAL_NECK: Nm = MM;

/// What a box is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum NetFigure {
    TrackMin,
    TrackUsual,
    TrackMax,
    Via,
    ViaHole,
    Clearance,
    LengthMin,
    LengthMax,
    MostVias,
    SpokeGap,
    SpokeWidth,
    Priority,
    NeckWidth,
    NeckLength,
}

/// Which of three figures of a rule.
#[derive(Clone, Copy)]
enum Limit {
    Min,
    Usual,
    Max,
}

/// Boxes beside each other, which are cleared together.
pub(super) struct FigureRow {
    pub name: &'static str,
    pub figures: &'static [NetFigure],
}

pub(super) const TRACK: FigureRow = row(
    "Track",
    &[NetFigure::TrackMin, NetFigure::TrackUsual, NetFigure::TrackMax],
);
pub(super) const VIA: FigureRow = row("Via", &[NetFigure::Via]);
pub(super) const VIA_HOLE: FigureRow = row("Via hole", &[NetFigure::ViaHole]);
pub(super) const CLEARANCE: FigureRow = row("Clearance", &[NetFigure::Clearance]);
pub(super) const LENGTH: FigureRow = row("Length", &[NetFigure::LengthMin, NetFigure::LengthMax]);
pub(super) const MOST_VIAS: FigureRow = row("Max vias", &[NetFigure::MostVias]);
pub(super) const SPOKES: FigureRow = row("Spokes", &[NetFigure::SpokeGap, NetFigure::SpokeWidth]);
pub(super) const PRIORITY: FigureRow = row("Priority", &[NetFigure::Priority]);
pub(super) const NECK: FigureRow = row("Neck-down", &[NetFigure::NeckWidth, NetFigure::NeckLength]);

/// All of them.
pub(super) const ROWS: [&FigureRow; 9] = [
    &TRACK, &VIA, &VIA_HOLE, &CLEARANCE, &LENGTH, &MOST_VIAS, &SPOKES, &PRIORITY, &NECK,
];

const fn row(name: &'static str, figures: &'static [NetFigure]) -> FigureRow {
    FigureRow { name, figures }
}

impl NetFigure {
    pub(super) const ALL: [Self; 14] = [
        Self::TrackMin,
        Self::TrackUsual,
        Self::TrackMax,
        Self::Via,
        Self::ViaHole,
        Self::Clearance,
        Self::LengthMin,
        Self::LengthMax,
        Self::MostVias,
        Self::SpokeGap,
        Self::SpokeWidth,
        Self::Priority,
        Self::NeckWidth,
        Self::NeckLength,
    ];

    pub(super) fn title(self) -> &'static str {
        match self {
            Self::TrackMin => "Minimum track width",
            Self::TrackUsual => "Track width",
            Self::TrackMax => "Maximum track width",
            Self::Via => "Via diameter",
            Self::ViaHole => "Via hole",
            Self::Clearance => "Clearance",
            Self::LengthMin => "Minimum length",
            Self::LengthMax => "Maximum length",
            Self::MostVias => "Maximum number of vias",
            Self::SpokeGap => "Spoke gap",
            Self::SpokeWidth => "Spoke width",
            Self::Priority => "Routing priority",
            Self::NeckWidth => "Neck-down width",
            Self::NeckLength => "Neck-down length",
        }
    }

    /// The rule that says it. `None` for what only the net itself can say.
    fn asked(self) -> Option<(Constraint, Limit)> {
        Some(match self {
            Self::TrackMin => (Constraint::TrackWidth, Limit::Min),
            Self::TrackUsual => (Constraint::TrackWidth, Limit::Usual),
            Self::TrackMax => (Constraint::TrackWidth, Limit::Max),
            Self::Via => (Constraint::ViaDiameter, Limit::Usual),
            Self::ViaHole => (Constraint::HoleSize, Limit::Usual),
            Self::Clearance => (Constraint::Clearance, Limit::Min),
            Self::LengthMin => (Constraint::Length, Limit::Min),
            Self::LengthMax => (Constraint::Length, Limit::Max),
            Self::MostVias => (Constraint::ViaCount, Limit::Max),
            Self::SpokeGap => (Constraint::SpokeGap, Limit::Min),
            Self::SpokeWidth => (Constraint::SpokeWidth, Limit::Usual),
            Self::Priority | Self::NeckWidth | Self::NeckLength => return None,
        })
    }

    pub(super) fn constraint(self) -> Option<Constraint> {
        self.asked().map(|(constraint, _)| constraint)
    }

    fn is_length(self) -> bool {
        !matches!(self, Self::MostVias | Self::Priority)
    }

    /// The figure that a net asks for itself.
    pub(super) fn of(self, rules: &NetRules) -> Option<Nm> {
        let Some((constraint, limit)) = self.asked() else {
            let routing = &rules.routing;
            return match self {
                Self::Priority => (routing.priority > 0).then_some(routing.priority.into()),
                Self::NeckWidth => routing.neck.map(|neck| neck.width),
                _ => routing.neck.map(|neck| neck.longest),
            };
        };
        let range = rules.range(constraint);
        match limit {
            Limit::Min => range.min,
            Limit::Usual => range.usual,
            Limit::Max => range.max,
        }
    }

    /// Gives a net the figure, or takes it away. The error says why it can't have it.
    pub(super) fn give(self, rules: &mut NetRules, to: Option<Nm>) -> Result<(), String> {
        if let Some((constraint, limit)) = self.asked() {
            if let Some(range) = rules.range_mut(constraint) {
                *limit.slot(range) = to;
            }
            return Ok(());
        }
        let routing = &mut rules.routing;
        match (self, to) {
            (Self::Priority, to) => {
                routing.priority = u8::try_from(to.unwrap_or(0)).map_err(|_| "Routing priority must be 0 to 100.")?;
            }
            (_, None) => routing.neck = None,
            (Self::NeckWidth, Some(width)) => {
                let longest = routing.neck.map_or(USUAL_NECK, |neck| neck.longest);
                routing.neck = Some(NeckDown { width, longest });
            }
            (_, Some(longest)) => {
                let neck = routing.neck.as_mut().ok_or("Enter the neck-down width first.")?;
                neck.longest = longest;
            }
        }
        Ok(())
    }

    /// What counts for the net, and who says so.
    pub(super) fn in_force(self, found: &InForce) -> Option<(Nm, Origin)> {
        match self.asked()?.1 {
            Limit::Min => found.min.clone(),
            Limit::Usual => {
                let (usual, by) = found.usual.clone()?;
                let counts = found.new_copper()?;
                // A limit on the other side of the usual figure decides instead.
                let limits = [&found.min, &found.max].into_iter().flatten();
                let limit = limits.filter(|_| counts != usual).find(|(limit, _)| *limit == counts);
                Some(limit.cloned().unwrap_or((usual, by)))
            }
            Limit::Max => found.max.clone(),
        }
    }

    pub(super) fn show(self, figure: Nm, unit: Unit) -> String {
        match self.is_length() {
            true => unit.show(figure as f64, 3),
            false => figure.to_string(),
        }
    }

    /// Reads what was typed. Nothing, or a dash, takes the figure away.
    pub(super) fn read(self, words: &str, unit: Unit) -> Result<Option<Nm>, &'static str> {
        if words.is_empty() || words == "–" || words == "-" {
            return Ok(None);
        }
        if self.is_length() {
            return amount::length(words, unit).map(Some);
        }
        let number = amount::plain(words)?;
        match number.fract() == 0. && (0. ..1e6).contains(&number) {
            true => Ok(Some(number as Nm)),
            false => Err("Not a whole number."),
        }
    }
}

impl Limit {
    fn slot(self, range: &mut NetRange) -> &mut Option<Nm> {
        match self {
            Self::Min => &mut range.min,
            Self::Usual => &mut range.usual,
            Self::Max => &mut range.max,
        }
    }
}

impl FigureRow {
    /// Takes away all that a net asks for in this row, also what has no box here.
    pub(super) fn clear(&self, rules: &mut NetRules) {
        for figure in self.figures {
            match figure.constraint() {
                Some(constraint) => {
                    if let Some(range) = rules.range_mut(constraint) {
                        *range = NetRange::default();
                    }
                }
                None if *figure == NetFigure::Priority => rules.routing.priority = 0,
                None => rules.routing.neck = None,
            }
        }
    }

    /// Whether a net asks for any of it.
    pub(super) fn is_set(&self, rules: &NetRules) -> bool {
        self.figures.iter().any(|figure| match figure.constraint() {
            Some(constraint) => rules.asks_for(constraint),
            None => figure.of(rules).is_some(),
        })
    }
}
