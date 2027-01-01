//! What is written over the board: each source ringed in the colour of its margin to the limit with the worst one named so,
//! the strongest place of the field, and the field under the pointer.

use ecad_model::{LayerId, Point};
use gpui::App;

use super::{field_text, margin_text, near_text};
use crate::{
    drawings::{DrawingId, pointer::UnderPointer},
    simulate::{ResultKind, signals::Ring},
    workspace::Workspace,
};

/// Closer to the limit than this, in dB, is too close to trust an estimate with.
const CLOSE: f64 = 6.;

impl Workspace {
    pub(in crate::simulate) fn emission_rings(&self, seen: &[LayerId]) -> Vec<Ring> {
        let emitters = &self.simulation.emitters;
        let worst = emitters
            .ranked()
            .first()
            .copied()
            .filter(|w| emitters.found.as_ref().and_then(|all| all.get(*w)?.worst()).is_some());
        let theme = &self.theme;
        let all = emitters.found.iter().flatten().enumerate();
        let sources = all.filter_map(|(i, emitter)| {
            let margin = emitter.worst()?.margin;
            let ink = match margin {
                m if m < 0. => theme.err,
                m if m < CLOSE => theme.warn,
                _ => theme.ok,
            };
            let label = match worst == Some(i) {
                true => format!("{} {}, worst", emitter.name, margin_text(margin)),
                false => format!("{} {}", emitter.name, margin_text(margin)),
            };
            self.ring_at(*emitter.parts.first()?, seen, label, ink)
        });
        // The first keeps its label where two are close.
        self.strongest_ring().into_iter().chain(sources).collect()
    }

    /// Where the field over the board is strongest, at its height.
    fn strongest_ring(&self) -> Option<Ring> {
        let field = self.simulation.emitters.field.as_ref()?;
        let (at, strongest) = field.strongest();
        let (layer, over) = self.field_plane()?;
        Some(Ring {
            layer,
            at,
            over,
            label: near_text(strongest),
            ink: self.theme.ink,
        })
    }

    /// The outer copper that the field on show is over, and how many nanometres above it.
    fn field_plane(&self) -> Option<(LayerId, f64)> {
        let field = self.simulation.emitters.field.as_ref()?;
        let mut copper = self.design.facts.copper.iter().copied();
        let over = field.height() * 1e9;
        match field.is_below() {
            true => Some((copper.next_back()?, -over)),
            false => Some((copper.next()?, over)),
        }
    }

    /// Whether the colours on the board are those of a field over it.
    pub(in crate::simulate) fn shows_field(&self) -> bool {
        self.result_kind == ResultKind::Emissions && self.simulation.emitters.field.is_some()
    }

    /// The field under the pointer, in 3D where the line of sight meets the plane it is on.
    pub(in crate::simulate) fn field_note(&self, drawing: DrawingId, at: Point, cx: &App) -> Option<UnderPointer> {
        let field = self.simulation.emitters.field.as_ref()?;
        let at = match drawing {
            DrawingId::Solid => {
                let (layer, over) = self.field_plane()?;
                let pointer = self.canvas_position(drawing, self.pointer.position);
                self.board_3d.canvas.read(cx).drawer().meets(pointer, layer, over)?
            }
            _ => at,
        };
        let side = if field.is_below() { "under" } else { "over" };
        Some(UnderPointer {
            name: near_text(field.at(at)?),
            about: format!("{:.1} mm {side} the board", field.height() * 1e3),
        })
    }

    /// The field where the source on show radiates the most, such as "11.2 dBµV/m at 3 m".
    pub(crate) fn pattern_words(&self) -> Option<String> {
        let worst = self.simulation.emitters.chosen()?.worst()?;
        let metres = self.simulation.setup.emissions.metres;
        Some(format!("Up to {} at {metres} m", field_text(worst.field)))
    }
}
