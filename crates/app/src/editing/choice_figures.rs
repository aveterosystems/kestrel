//! Boxes for what a tool or the array popover will make next, rather than for what is selected: the size of a
//! mounting hole, and how many copies an array has and where they go.

use ecad_model::MM;
use gpui::{Context, Window};

use super::{amount, boxes::Figure};
use crate::workspace::Workspace;

/// The bounds of a mounting hole, as `ecad_edit` keeps to them.
const HOLES: std::ops::RangeInclusive<i64> = MM / 10..=100 * MM;

impl Figure {
    /// Whether it is a choice for what is made next.
    pub(super) fn is_choice(self) -> bool {
        matches!(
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
            _ => return None,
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
        if words == shown {
            return;
        }
        match self.set_choice(figure, words) {
            Ok(()) => {
                let now = self
                    .choice_figure(figure)
                    .map_or(String::new(), |v| figure.show(v, self.unit()));
                self.fill_figure_box(figure, now, window, cx);
            }
            Err(why) if leaving => {
                self.flash(format!("{why} {} stays as it was.", figure.name()), cx);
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
            _ => Err("A count is a whole number from 1 to 1000."),
        };
        let array = &mut self.editing.array;
        match figure {
            Figure::HoleSize => {
                let drill = length()?;
                if !HOLES.contains(&drill) {
                    return Err("A mounting hole has to be from 0.1 mm to 100 mm across.");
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
            _ => {}
        }
        Ok(())
    }
}
