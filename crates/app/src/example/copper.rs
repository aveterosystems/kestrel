//! The copper of the example between its pads: tracks, vias and areas.

use std::sync::Arc;

use ecad_model::*;

use crate::example::{board::CLASSES, footprints::PadsOfNets};

pub(super) const GROUND: NetId = NetId(1);

/// Each net runs from pad to pad: a diagonal, then a straight, changing layer half way when long.
pub(super) fn routes(nets: &[Net], pads: &PadsOfNets) -> (Vec<Track>, Vec<Via>) {
    let (mut tracks, mut vias) = (vec![], vec![]);
    for (&net, ends) in pads.iter().filter(|(n, _)| **n != GROUND) {
        let class = &CLASSES[nets[net.0 as usize].class as usize];
        let mut ends = ends.clone();
        ends.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (i, pair) in ends.windows(2).enumerate() {
            let (a, b) = (pair[0], pair[1]);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let d = dx.abs().min(dy.abs());
            let knee = (a.0 + d * dx.signum(), a.1 + d * dy.signum());
            let far = dx.hypot(dy) > 9.;
            let under = [LayerId(7), LayerId(2), LayerId(4)][(net.0 as usize + i) % 3];
            let second = if far { under } else { LayerId(0) };
            if d > 0. {
                tracks.push(line(a, knee, class.2, LayerId(0), net));
            }
            tracks.push(line(knee, b, class.2, second, net));
            if far {
                for at in [knee, b] {
                    vias.push(via(at, class.3, class.4, net));
                }
            }
        }
    }
    (tracks, vias)
}

/// Joins the ground areas all over the board, and every ground pad straight down to them.
pub(super) fn ground_vias(pads: &PadsOfNets) -> Vec<Via> {
    let grid = (0..60).map(|i| (2. + (i % 20) as f64 * 2.85, 2.2 + (i / 20) as f64 * 9.));
    let pads = pads[&GROUND].iter().copied();
    grid.chain(pads).map(|at| via(at, 0.45, 0.2, GROUND)).collect()
}

/// An area of copper over the whole board, on these layers.
pub(super) fn plane(net: NetId, on: &[u8]) -> Arc<Zone> {
    let ring = |g: f64| {
        let (w, h) = (58.4 - g, 22.9 - g);
        vec![vec![Point::mm(g, g), Point::mm(w, g), Point::mm(w, h), Point::mm(g, h)]]
    };
    Arc::new(Zone {
        name: None,
        net,
        layers: on.iter().map(|l| LayerId(*l)).collect(),
        outline: ring(0.3),
        fills: on
            .iter()
            .map(|l| ZoneFill {
                layer: LayerId(*l),
                outline: ring(0.3).concat(),
                island: false,
            })
            .collect(),
        priority: 0,
        clearance: mm(0.2),
        min_width: mm(0.2),
        join: PadJoin::Spokes,
        spoke_gap: mm(0.3),
        spoke_width: mm(0.3),
        pour: Default::default(),
        keepout: None,
        teardrop: false,
        locked: false,
        uuid: 0,
        src: None,
    })
}

pub(crate) fn line(a: (f64, f64), b: (f64, f64), width: f64, layer: LayerId, net: NetId) -> Track {
    Track {
        shape: TrackShape::Line {
            start: Point::mm(a.0, a.1),
            end: Point::mm(b.0, b.1),
        },
        width: mm(width),
        layer,
        net,
        locked: false,
        src: None,
    }
}

fn via(at: (f64, f64), size: f64, drill: f64, net: NetId) -> Via {
    Via {
        at: Point::mm(at.0, at.1),
        size: mm(size),
        drill: mm(drill),
        kind: ViaKind::Through,
        span: (LayerId(0), LayerId(7)),
        pads: (0..8).map(LayerId).collect(),
        net,
        locked: false,
        src: None,
    }
}
