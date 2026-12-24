//! The current across a line that the user drew.

use ecad_model::Board;

use super::network::{Network, Warmth};
use crate::mesh::{Xy, stiffness};
use crate::setup::Neck;

impl Network {
    /// Amps across a line. Exact for the mesh: it counts what flows from the corners on one side to
    /// those on the other.
    pub(super) fn across_neck(&self, board: &Board, neck: &Neck, x: &[f64], warm: &Warmth) -> f64 {
        let net = board.net(&neck.net);
        let layer = self.stack.copper.iter().position(|c| c.name == neck.layer);
        let Some(s) = self
            .sheets
            .iter()
            .find(|s| Some(s.net) == net && Some(s.layer) == layer)
        else {
            return 0.0;
        };
        let nodes = s.sheet.spread_out(&x[s.first..s.first + s.sheet.free]);
        let [a, b] = neck.ends.map(|p| [p.x as f64, p.y as f64]);
        let d = [b[0] - a[0], b[1] - a[1]];
        let length = d[0].hypot(d[1]);
        let side = |p: Xy| (d[0] * (p[1] - a[1]) - d[1] * (p[0] - a[0])) / length;
        let along = |p: Xy| (d[0] * (p[0] - a[0]) + d[1] * (p[1] - a[1])) / length;
        // A corner halfway along a larger square's side takes the mean of that side's ends, as its
        // value does.
        let mut step = vec![f64::NAN; s.sheet.free];
        for c in &s.sheet.cells {
            let sq = s.sheet.square(c);
            for (k, &n) in c.nodes.iter().enumerate() {
                if let [(i, _)] = s.sheet.ties(n) {
                    let p = sq.corner(k);
                    step[*i as usize] = (side(p) > 0.0) as u8 as f64;
                }
            }
        }
        let step = s.sheet.spread_out(&step);
        let mut amps = 0.0;
        for c in &s.sheet.cells {
            let sq = s.sheet.square(c);
            // A large square can reach past the neck's end, so the middle of its copper decides.
            let mid = s.sheet.middle(c);
            if !(0.0..=length).contains(&along(mid)) || side(mid).abs() > 3.0 * sq.side {
                continue;
            }
            let k = stiffness(&c.moments);
            let sigma = self.sheet_siemens(s.layer, warm.at(s.layer, mid));
            for a in 0..4 {
                let flow: f64 = (0..4).map(|b| k[a][b] * nodes[c.nodes[b] as usize]).sum();
                amps += sigma * flow * step[c.nodes[a] as usize];
            }
        }
        amps.abs()
    }
}
