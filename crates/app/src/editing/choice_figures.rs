//! Boxes for what a tool or a popover will make next, rather than for what is selected: the size of a mounting hole,
//! how many copies an array has and where they go, how a DXF drawing is imported, and those of `copper_jobs` and `routing`.

use ecad_model::MM;
use gpui::{Context, Window};

use super::{amount, boxes::Figure};
use crate::workspace::Workspace;

/// The bounds of a mounting hole, as `ecad_edit` keeps to them.
const HOLES: std::ops::RangeInclusive<i64> = MM / 10..=100 * MM;

impl Figure {
    /// Whether it is a size of what is laid next.
    pub(crate) fn is_for_laying(self) -> bool {
        matches!(
            self,
            Self::NextWidth
                | Self::NextGap
                | Self::NextVia
                | Self::NextHole
                | Self::TestPointSize
                | Self::TestPointHole
                | Self::BendHeight
                | Self::BendSpacing
        )
    }

    /// Whether it is a choice for what is made next.
    pub(super) fn is_choice(self) -> bool {
        self.is_for_laying()
            || matches!(
                self,
                Self::HoleSize
                    | Self::Rows
                    | Self::Columns
                    | Self::PitchX
                    | Self::PitchY
                    | Self::Count
                    | Self::Step
                    | Self::CentreX
                    | Self::CentreY
                    | Self::DxfScale
                    | Self::DxfWidth
                    | Self::DxfX
                    | Self::DxfY
                    | Self::TeardropLength
                    | Self::TeardropLongest
                    | Self::TeardropWidth
                    | Self::TeardropWidest
                    | Self::Pitch
                    | Self::SupplyClearance
                    | Self::GridStep
                    | Self::GridX
                    | Self::GridY
                    | Self::DrillX
                    | Self::DrillY
                    | Self::MatchLength
                    | Self::MatchWithin
                    | Self::PartRoom
                    | Self::SupplyWidth
                    | Self::RouteMinutes
                    | Self::MarkingHeight
            )
    }
}

impl Workspace {
    /// What is chosen now.
    pub(super) fn choice_figure(&self, figure: Figure) -> Option<f64> {
        let array = &self.editing.array;
        Some(match figure {
            Figure::HoleSize => self.settings.outlines.hole_drill as f64,
            Figure::Rows => f64::from(array.rows),
            Figure::Columns => f64::from(array.columns),
            Figure::PitchX => array.pitch.x as f64,
            Figure::PitchY => array.pitch.y as f64,
            Figure::Count => f64::from(array.count),
            Figure::Step => array.step,
            Figure::CentreX => array.centre.x as f64,
            Figure::CentreY => array.centre.y as f64,
            Figure::DxfScale => self.dxf.scale,
            Figure::DxfWidth => self.dxf.width as f64,
            Figure::DxfX => self.dxf.offset.x as f64,
            Figure::DxfY => self.dxf.offset.y as f64,
            Figure::TeardropLength => self.teardrop_setup().round.length_ratio,
            Figure::TeardropLongest => self.teardrop_setup().round.max_length as f64,
            Figure::TeardropWidth => self.teardrop_setup().round.width_ratio,
            Figure::TeardropWidest => self.teardrop_setup().round.max_width as f64,
            Figure::Pitch => self.copper_jobs.pitch as f64,
            Figure::SupplyClearance => self.copper_jobs.supplies.clearance as f64,
            Figure::SupplyWidth => self.autorouting.supply_width as f64,
            Figure::RouteMinutes => self.autorouting.minutes,
            Figure::MatchLength => return self.copper_jobs.matching.0.map(|length| length as f64),
            Figure::MatchWithin => self.copper_jobs.matching.1 as f64,
            Figure::PartRoom => self.autoplacing.room as f64,
            Figure::MarkingHeight => self.silkscreen.height.unwrap_or(ecad_model::MM) as f64,
            _ => return self.laying_figure(figure).or_else(|| self.grid_figure(figure)),
        })
    }

    /// Takes what was typed as the next choice, or says why it cannot be.
    pub(super) fn choice_entered(
        &mut self,
        figure: Figure,
        words: &str,
        shown: &str,
        leaving: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The keys go back to the board, where what is laid goes on.
        let is_done = figure.is_for_laying() && !leaving;
        if words == shown {
            if is_done {
                self.panes_focus[1].focus(window, cx);
            }
            return;
        }
        let set = self
            .set_laying_figure(figure, words, cx)
            .or_else(|| self.set_grid_figure(figure, words, cx));
        match set.unwrap_or_else(|| self.set_choice(figure, words)) {
            Ok(()) => {
                let now = self
                    .choice_figure(figure)
                    .map_or(String::new(), |v| figure.show(v, self.unit()));
                self.fill_figure_box(figure, now, window, cx);
                if is_done {
                    self.panes_focus[1].focus(window, cx);
                }
            }
            Err(why) if leaving => {
                self.flash(format!("{why} {} wasn't changed.", figure.name()), cx);
                self.fill_figure_box(figure, shown.to_owned(), window, cx);
            }
            Err(why) => self.editing.boxes.refuse(&figure, why.into()),
        }
        cx.notify();
    }

    fn set_choice(&mut self, figure: Figure, words: &str) -> Result<(), &'static str> {
        let unit = self.unit();
        let length = || amount::length(words, unit);
        let count = || match amount::plain(words) {
            Ok(n) if n.fract() == 0.0 && (1.0..=1000.0).contains(&n) => Ok(n as u32),
            _ => Err("The count must be 1 to 1000."),
        };
        if let Some(set) = self.set_copper_choice(figure, words)? {
            return Ok(set);
        }
        match figure {
            Figure::SupplyWidth => return self.set_supply_width(words),
            Figure::RouteMinutes => return self.set_route_minutes(words),
            _ => {}
        }
        let array = &mut self.editing.array;
        match figure {
            Figure::HoleSize => {
                let drill = length()?;
                if !HOLES.contains(&drill) {
                    return Err("The hole diameter must be 0.1 to 100 mm.");
                }
                self.settings.outlines.hole_drill = drill;
            }
            Figure::Rows => array.rows = count()?,
            Figure::Columns => array.columns = count()?,
            Figure::Count => array.count = count()?,
            Figure::PitchX => array.pitch.x = length()?,
            Figure::PitchY => array.pitch.y = length()?,
            Figure::CentreX => array.centre.x = length()?,
            Figure::CentreY => array.centre.y = length()?,
            Figure::Step => array.step = amount::angle(words)?,
            Figure::DxfScale => match amount::plain(words) {
                Ok(scale) if scale > 0. && scale.is_finite() => self.dxf.scale = scale,
                _ => return Err("The scale must be greater than 0."),
            },
            Figure::DxfWidth => match length()? {
                width if width > 0 => self.dxf.width = width,
                _ => return Err("The line width must be greater than 0."),
            },
            Figure::PartRoom => self.autoplacing.set_room(length()?)?,
            Figure::MarkingHeight => self.silkscreen.set_height(length()?)?,
            Figure::DxfX => self.dxf.offset.x = length()?,
            Figure::DxfY => self.dxf.offset.y = length()?,
            _ => {}
        }
        Ok(())
    }
}
