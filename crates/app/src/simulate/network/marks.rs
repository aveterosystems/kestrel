//! The capacitors of the load on show, ringed on the board by how much of its current each carries at the chosen
//! frequency, and the load that is worst against the target.

use ecad_model::{LayerId, Point, Rect, Side};
use ecad_render::Item as Drawn;

use crate::{simulate::signals::Ring, workspace::Workspace};

/// A capacitor that carries this share or more does most of the work there.
const BUSY: f64 = 0.3;
/// Below this it does next to nothing.
const IDLE: f64 = 0.05;

impl Workspace {
    pub(in crate::simulate) fn network_rings(&self, seen: &[LayerId]) -> Vec<Ring> {
        let networks = &self.simulation.network;
        let (Some(found), Some(hertz)) = (networks.chosen(), self.network_hertz()) else {
            return vec![];
        };
        let Some(result) = found.result() else {
            return vec![];
        };
        let curve = &result.curve;
        let at = curve
            .hertz
            .iter()
            .position(|f| *f >= hertz)
            .unwrap_or(curve.hertz.len().saturating_sub(1));
        let theme = &self.theme;
        let capacitors = found.decoupling.network.capacitors.iter().enumerate();
        let mut out: Vec<Ring> = capacitors
            .filter_map(|(i, capacitor)| {
                let share = curve.shares.get(i)?.get(at).copied()?;
                let ink = match share {
                    s if s >= BUSY => theme.act,
                    s if s >= IDLE => theme.ink2,
                    _ => theme.ink3,
                };
                let name = self.part_reference(capacitor.passed.part);
                self.ring_at(
                    capacitor.passed.part,
                    seen,
                    format!("{name} {:.0} %", share * 100.),
                    ink,
                )
            })
            .collect();
        if let Some(worst) = self.worst_load() {
            let name = self.part_reference(worst);
            out.extend(self.ring_at(worst, seen, format!("{name} worst"), theme.err));
        }
        out
    }

    /// The load that is furthest over the target, or nearest to it, of those worked out.
    pub(in crate::simulate) fn worst_load(&self) -> Option<usize> {
        let net = self.simulation.net?;
        let all = self.simulation.network.found.iter().flatten();
        let judged = all.filter_map(|found| Some((found.part(), self.worst_of(net, found.result()?)?.over)));
        judged.max_by(|a, b| a.1.total_cmp(&b.1)).map(|(part, _)| part)
    }

    pub(in crate::simulate) fn ring_at(
        &self,
        part: usize,
        seen: &[LayerId],
        label: String,
        ink: gpui::Hsla,
    ) -> Option<Ring> {
        let footprint = self.design.board.footprints.get(part)?;
        let mut copper = self.design.facts.copper.iter().copied();
        let layer = match footprint.side {
            Side::Bottom => copper.next_back(),
            _ => copper.next(),
        }
        .filter(|l| seen.contains(l))?;
        let area: Rect = Drawn::Footprint(part as u32).bounds(&self.design.board);
        Some(Ring {
            layer,
            at: Point::new(area.min.x.midpoint(area.max.x), area.min.y.midpoint(area.max.y)),
            over: 0.,
            label,
            ink,
        })
    }
}
