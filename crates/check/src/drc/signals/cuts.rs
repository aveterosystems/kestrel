//! Cutting the board across a stretch and solving the cut, each cut once, and kept from one check to the next.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use ecad_model::{LayerId, Nm};
use ecad_sim::impedance::{Crosstalk, Section, Strip, Surroundings, solve, solve_on_grid, step_noise};

use super::super::checks::coupling::Stretch;
use super::super::scene::Scene;

/// How far beyond the other track a cut looks for what lies around the two, in heights over the plane. Over a plane
/// the field of a track has faded to a sixteenth there.
const AROUND: f64 = 4.0;

/// Of the usual grid, for the cuts of a stretch with nothing else around and those with more than two tracks. Against
/// NGSolve it moves the noise by under 0.1 % of the step (`ecad-sim`'s `crosstalk_on_a_coarser_grid`), and a cut is
/// about ten times quicker than on the usual two grids. Weak coupling of two tracks alone it moves by up to 3 %, so
/// such a cut that gives the figure is solved on the usual grids.
const COARSER: f64 = 0.4;

/// The gap of a section with nothing else in it is rounded to this share of it.
const QUICK_STEP: f64 = 0.005;

/// As many solved cuts as are kept, some tens of megabytes.
const MOST_CUTS: usize = 50_000;

/// The shares at the near and the far end, signed.
type Ends = (f64, f64);

/// What one cut gives: the coefficients of the victim for a step on each other line, and its matrices.
pub(super) struct Solved {
    /// Of the victim, in seconds per metre.
    pub delay: f64,
    /// Into the victim, from each line of the section. Nothing from the victim itself.
    from: Vec<Option<Crosstalk>>,
    /// Of the lines in the cut, per metre.
    pub capacitance: Vec<Vec<f64>>,
    inductance: Vec<Vec<f64>>,
    /// The shares at the near and far end of the victim, signed, worked out by its lines, by the loud line, the metres and the
    /// rise time, the last two as bits. After an edit most nets are as long as they were.
    noise: Mutex<HashMap<(usize, u64, u64), Option<Ends>>>,
}

impl Solved {
    /// The shares at the near and far end of the victim, signed, for a step on `loud` over `metres` of the cut.
    pub fn noise(&self, loud: usize, metres: f64, rise: f64) -> Option<(f64, f64)> {
        let key = (loud, metres.to_bits(), rise.to_bits());
        if let Some(known) = self.noise.lock().ok()?.get(&key) {
            return *known;
        }
        let noise = step_noise(&self.capacitance, &self.inductance, loud, metres, rise);
        let shares = noise.map(|noise| (noise.near[0], noise.far[0]));
        self.noise.lock().ok()?.insert(key, shares);
        shares
    }
}

/// One stretch against one other net.
#[derive(Clone)]
pub(super) struct Coupling {
    /// Share of the step at the near end, once saturated.
    pub near: f64,
    /// Seconds per metre, as [`Crosstalk::far`].
    pub far: f64,
    pub solved: Arc<Solved>,
    /// The other net's first line in the section.
    pub loud: usize,
}

/// Cuts solved so far. A cut is the same on the board after an edit as long as the stackup is, and a change of the
/// stackup checks the board anew, so checks after an edit keep them.
#[derive(Default)]
pub(in crate::drc) struct Cuts(Mutex<HashMap<Section, Option<Arc<Solved>>>>);

/// Cuts the board and solves the cuts, each once.
pub(in crate::drc) struct Solver {
    cut: Option<Surroundings>,
    solved: Arc<Cuts>,
}

impl Solver {
    pub fn new(scene: &Scene) -> Self {
        let is_on = scene.rules.signal_checks().crosstalk;
        Self {
            cut: is_on.then(|| Surroundings::new(scene.board).ok()).flatten(),
            solved: scene.cuts.clone(),
        }
    }

    /// The stretch cut with all there is around it up to the planes.
    pub fn coupling(&self, stretch: &Stretch, planes: [Option<LayerId>; 2], height: f64) -> Option<Coupling> {
        let cut = self.cut.as_ref()?;
        let [(_, victim), (_, other)] = stretch.tracks;
        let across = stretch.gap.max(0.0) + (victim.width + other.width) as f64 / 2.0;
        let reach = across + other.width as f64 / 2.0 + AROUND * height;
        let conductors = cut.conductors(victim, stretch.middle, planes, reach)?;
        let louds: Vec<usize> = (1..conductors.nets.len())
            .filter(|&i| conductors.nets[i] == other.net)
            .collect();
        let precise = conductors.section.tracks.len() + conductors.section.floating.len() == 2;
        let solved = self.solved(cut, conductors.section, precise)?;
        let from = |i: &usize| solved.from.get(*i).copied().flatten();
        let near = louds.iter().filter_map(from).map(|c| c.near).sum();
        let far = louds.iter().filter_map(from).map(|c| c.far).sum();
        Some(Coupling {
            near,
            far,
            loud: *louds.first()?,
            solved,
        })
    }

    /// The stretch with nothing else in its cut but the planes: quick, and solved once for every stretch alike.
    pub fn pair(&self, stretch: &Stretch, planes: [Option<LayerId>; 2]) -> Option<Coupling> {
        let cut = self.cut.as_ref()?;
        let solved = self.solved(cut, pair_section(stretch, planes), false)?;
        let crosstalk = solved.from.get(1).copied().flatten()?;
        Some(Coupling {
            near: crosstalk.near,
            far: crosstalk.far,
            loud: 1,
            solved,
        })
    }

    /// On a coarser grid, as there are many, but for a `precise` one.
    fn solved(&self, cut: &Surroundings, section: Section, precise: bool) -> Option<Arc<Solved>> {
        if let Some(known) = self.solved.0.lock().ok()?.get(&section) {
            return known.clone();
        }
        let answer = match precise {
            true => solve(cut.stack(), &section),
            false => solve_on_grid(cut.stack(), &section, COARSER),
        };
        let found = answer.ok().and_then(|answer| {
            Some(Arc::new(Solved {
                delay: answer.tracks.first()?.delay,
                from: (0..section.tracks.len()).map(|i| answer.crosstalk(0, i)).collect(),
                capacitance: answer.capacitance,
                inductance: answer.inductance,
                noise: Mutex::default(),
            }))
        });
        let mut known = self.solved.0.lock().ok()?;
        // Edits go on for hours, and old cuts are seldom asked for again.
        if known.len() >= MOST_CUTS {
            known.clear();
        }
        known.insert(section, found.clone());
        found
    }
}

/// The cross-section of a stretch with nothing in it but the two tracks and the planes: the victim, then the other
/// track on its own layer, the gap across the board between them.
fn pair_section(stretch: &Stretch, planes: [Option<LayerId>; 2]) -> Section {
    let [(_, victim), (_, other)] = stretch.tracks;
    // In steps of a micrometre that double as the gap does past 0.2 mm, so that stretches that differ by a hair are
    // solved once. Crosstalk goes about as the inverse square of the gap, so it moves by under 1 %.
    let step = 1_000.0
        * (stretch.gap.abs() * QUICK_STEP / 1_000.0)
            .max(1.0)
            .log2()
            .floor()
            .exp2();
    let mut gap = ((stretch.gap / step).round() * step) as Nm;
    if other.layer == victim.layer {
        gap = gap.max(1_000);
    }
    let tracks = vec![
        Strip {
            layer: victim.layer,
            left: 0,
            right: victim.width,
        },
        Strip {
            layer: other.layer,
            left: victim.width + gap,
            right: victim.width + gap + other.width,
        },
    ];
    Section {
        tracks,
        returns: planes.into_iter().flatten().map(Strip::plane).collect(),
        floating: vec![],
        masked: true,
    }
}
