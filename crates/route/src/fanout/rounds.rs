//! Laying many small things in rounds, each checked by the router against the board with all earlier rounds on it.
//!
//! The router sees a board as it was when its [`World`] was made, and making one for each pad would take too long
//! on a large board. So each round lays what does not come near anything else laid in that round, and what does
//! waits for the next, when the board has the round on it and the router sees it.

use std::sync::Arc;

use ecad_model::{Board, LayerSet, NetId, Nm, Via};
use ecad_rules::Constraint;
use ecad_rules::shape::{self, Outline};

use crate::route::Laid;
use crate::world::World;

/// The board as it grows, and what came on it.
pub(super) struct Rounds {
    pub world: Arc<World>,
    /// All that has been laid.
    pub laid: Laid,
    /// The farthest that any rule keeps two things apart, which makes things of one round safe from each other.
    margin: Nm,
}

impl Rounds {
    pub fn new(world: Arc<World>) -> Self {
        let rules = world.rules();
        let asked = [
            Constraint::Clearance,
            Constraint::HoleClearance,
            Constraint::HoleToHole,
            Constraint::PhysicalClearance,
            Constraint::PhysicalHoleClearance,
        ];
        let margin = asked.into_iter().map(|c| rules.largest(c)).max().unwrap_or(0);
        Self {
            world,
            laid: Laid::default(),
            margin: margin.max(0) + 1,
        }
    }

    /// Lays what `lay` gives for each job, round after round, and gives each job what became of it in their order.
    pub fn run<Job, Why>(
        &mut self,
        jobs: Vec<Job>,
        mut lay: impl FnMut(&Arc<World>, &Job) -> Result<Laid, Why>,
    ) -> Vec<(Job, Result<Laid, Why>)> {
        let mut done = Vec::with_capacity(jobs.len());
        let mut waiting: Vec<(usize, Job)> = jobs.into_iter().enumerate().collect();
        while !waiting.is_empty() {
            let (mut round, mut pieces_of_round) = (Laid::default(), Vec::<Piece>::new());
            let mut later = Vec::new();
            for (n, job) in waiting {
                match lay(&self.world, &job) {
                    Ok(laid) => {
                        let pieces = pieces(&laid);
                        if pieces
                            .iter()
                            .any(|p| pieces_of_round.iter().any(|q| self.too_near(p, q)))
                        {
                            later.push((n, job));
                            continue;
                        }
                        pieces_of_round.extend(pieces);
                        round.tracks.extend(laid.tracks.iter().cloned());
                        round.vias.extend(laid.vias.iter().cloned());
                        done.push((n, job, Ok(laid)));
                    }
                    Err(why) => done.push((n, job, Err(why))),
                }
            }
            self.grow(round);
            waiting = later;
        }
        done.sort_by_key(|(n, _, _)| *n);
        done.into_iter().map(|(_, job, result)| (job, result)).collect()
    }

    /// Puts what a round laid on the board, and lets the router see it.
    fn grow(&mut self, round: Laid) {
        if round == Laid::default() {
            return;
        }
        let mut board: Board = self.world.board().clone();
        Arc::make_mut(&mut board.tracks).extend(round.tracks.iter().cloned());
        Arc::make_mut(&mut board.vias).extend(round.vias.iter().cloned());
        self.laid.tracks.extend(round.tracks);
        self.laid.vias.extend(round.vias);
        let rules = self.world.rules().after(&board);
        self.world = Arc::new(World::new(Arc::new(rules)));
    }

    /// Whether two pieces of one round may be closer than a rule allows.
    fn too_near(&self, a: &Piece, b: &Piece) -> bool {
        let both_drilled = a.is_via && b.is_via;
        if a.net == b.net && !both_drilled {
            return false;
        }
        if a.layers.0 & b.layers.0 == 0 && !both_drilled {
            return false;
        }
        a.outline.nearest(&b.outline, self.margin as f64).is_some()
    }
}

/// One track or via, as far as being near another goes.
struct Piece {
    net: NetId,
    layers: LayerSet,
    is_via: bool,
    outline: Outline,
}

fn pieces(laid: &Laid) -> Vec<Piece> {
    let tracks = laid.tracks.iter().map(|t| Piece {
        net: t.net,
        layers: std::iter::once(t.layer).collect(),
        is_via: false,
        outline: shape::track(t),
    });
    let vias = laid.vias.iter().map(|v| Piece {
        net: v.net,
        layers: span(v),
        is_via: true,
        outline: Outline::new(vec![shape::Part::new(shape::Core::Point(v.at), v.size as f64 / 2.0)]),
    });
    tracks.chain(vias).collect()
}

fn span(via: &Via) -> LayerSet {
    (via.span.0.0..=via.span.1.0).map(ecad_model::LayerId).collect()
}
