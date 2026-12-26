//! What the data sheet says of the parts that give off heat.

use ecad_sim::PartHeat;
use gpui::Context;

use crate::{
    simulate::{BodyFigure, Figure},
    workspace::Workspace,
};

impl BodyFigure {
    fn of(self, part: &mut PartHeat) -> &mut Option<f64> {
        match self {
            Self::ToBoard => &mut part.junction_to_board,
            Self::ToTop => &mut part.junction_to_case,
            Self::Metal => &mut part.metal_mm2,
            Self::Height => &mut part.height_mm,
        }
    }
}

impl Workspace {
    pub(super) fn body_figure(&self, part: usize, which: BodyFigure) -> Option<f64> {
        let name = self.part_reference(part);
        let mut found = self.simulation.setup.parts.iter().find(|p| p.part == name)?.clone();
        *which.of(&mut found)
    }

    /// Takes in a figure, or takes it out. The one to the top means nothing without the one to the board.
    pub(super) fn change_body(&mut self, part: usize, which: BodyFigure, value: Option<f64>, cx: &mut Context<Self>) {
        let name = self.part_reference(part);
        let without = which == BodyFigure::ToBoard && value.is_none();
        self.change_setup(cx, |s| {
            if let Some(p) = s.setup.parts.iter_mut().find(|p| p.part == name) {
                *which.of(p) = value;
                if without {
                    p.junction_to_case = None;
                }
            }
        });
        if without {
            let gone = Figure::Body(part, BodyFigure::ToTop);
            self.simulation.fields.remove(&gone);
        }
    }
}
