//! How current spreads over the copper when it changes so fast that inductance alone decides.
//!
//! It then runs so that the energy of its field is the least there is, with what goes into each place coming out of it
//! again. That also makes the currents that run in planes and other copper nearby. Found with conjugate gradients that
//! keep to the balance on every step (N. Gould, M. Hribar and J. Nocedal, "On the solution of equality constrained
//! quadratic programming problems arising in optimization", SIAM J. Sci. Comput. 23, 2001).

use rayon::prelude::*;

use super::induction::{Grid, Induction, Pair};
use super::kernel::{strip, tubes};
use super::network::{Bar, End, Flat, Link, Network, Seat, Sheet};
use crate::Failure;
use crate::control::Control;
use crate::equations::{Csr, Multigrid, solve};
use crate::sets::Sets;

/// The current in each piece, for one volt-second at the source.
pub(super) struct Spread {
    pub currents: Vec<f64>,
    /// Of the whole loop.
    pub henries: f64,
}

/// The energy left to find when the search ends, as a share. The inductance is as close as that.
const GOAL: f64 = 1e-4;
const MOST_STEPS: usize = 400;

/// Everything that stays the same while the currents are found.
struct Search<'a> {
    network: &'a Network,
    induction: &'a mut Induction,
    sheets: &'a [Sheet],
    seats: &'a [Seat],
    /// Squares on a level.
    squares: usize,
    /// The current and then the flux in each square of each level, kept from one step to the next.
    levels: Vec<Vec<Pair>>,
    /// Henries that a narrow piece has more than a whole square.
    more: Vec<f64>,
    /// Between every two bars. A dense board has thousands, so they are kept short.
    between_bars: Vec<f32>,
    balance: Csr<f64>,
    multigrid: Multigrid,
}

/// `None` when no current can go round.
pub(super) fn spread(
    network: &Network,
    induction: &mut Induction,
    grid: &Grid,
    sheets: &[Sheet],
    seats: &[Seat],
    control: &Control,
) -> Result<Option<Spread>, Failure> {
    let count = network.ends.len();
    let mut drive = vec![0.0; count];
    for (drive, link) in drive[network.flats.len()..].iter_mut().zip(&network.links) {
        if seats[link.seat as usize].end == End::Driven {
            *drive = 1.0;
        }
    }
    if !goes_round(network, &drive) {
        return Ok(None);
    }
    let mut search = Search::new(network, induction, grid, sheets, seats, control)?;
    let mut left = drive.clone();
    let mut potential = vec![0.0; network.places];
    // The first time only takes off what the source has in common everywhere, which is far more than what is left.
    search.balanced(&mut left, &mut potential, control)?;
    let mut step = search.balanced(&mut left, &mut potential, control)?;
    let mut way = step.clone();
    let mut size = dot(&left, &step);
    let mut currents = vec![0.0; count];
    let mut energy = 0.0;
    for _ in 1..=MOST_STEPS {
        control.check()?;
        let flux = search.flux(&way);
        let curve = dot(&way, &flux);
        if curve.is_nan() || curve <= 0.0 {
            return Err(Failure::NotSolved);
        }
        let far = size / curve;
        currents.iter_mut().zip(&way).for_each(|(i, w)| *i += far * w);
        left.iter_mut().zip(&flux).for_each(|(l, f)| *l -= far * f);
        energy += far * size;
        step = search.balanced(&mut left, &mut potential, control)?;
        let next = dot(&left, &step);
        if next <= GOAL * energy {
            return Ok(Some(Spread {
                henries: 1.0 / dot(&drive, &currents),
                currents,
            }));
        }
        let keep = next / size;
        way.iter_mut().zip(&step).for_each(|(w, s)| *w = s + keep * *w);
        size = next;
    }
    Err(Failure::NotSolved)
}

/// Whether copper leads from one side of the source back to the other.
fn goes_round(network: &Network, drive: &[f64]) -> bool {
    let mut sets = Sets::new(network.places);
    let pieces = || network.ends.iter().zip(drive);
    pieces()
        .filter(|(_, d)| **d == 0.0)
        .for_each(|([a, b], _)| sets.join(*a, *b));
    pieces().any(|([a, b], d)| *d != 0.0 && sets.find(*a) == sets.find(*b))
}

impl<'a> Search<'a> {
    fn new(
        network: &'a Network,
        induction: &'a mut Induction,
        grid: &Grid,
        sheets: &'a [Sheet],
        seats: &'a [Seat],
        control: &Control,
    ) -> Result<Self, Failure> {
        let mut entries = Vec::with_capacity(network.ends.len() * 4);
        for (ends, own) in network.ends.iter().zip(&network.own) {
            let [a, b] = *ends;
            let g = 1.0 / own;
            entries.extend([(a, a, g), (b, b, g), (a, b, -g), (b, a, -g)]);
        }
        let mut balance = Csr::from_entries(network.places, &entries);
        // One place of each piece of copper is held, or its potential could be anything. Those without copper as well.
        let mut sets = Sets::new(network.places);
        network.ends.iter().for_each(|[a, b]| sets.join(*a, *b));
        let mut held = vec![];
        for place in 0..network.places as u32 {
            if sets.find(place) == place {
                held.push((place, place, 1.0 / strip(grid.side, grid.side)));
            }
        }
        balance = Csr::stacked(network.places, &[(0, balance)], &held);
        let multigrid = Multigrid::new(&balance, control)?;
        let whole = strip(grid.side, grid.side);
        let depths = |bar: &Bar| bar.sheets.map(|s| grid.depths[sheets[s].level]);
        let bars = &network.bars;
        let between = |a: &Bar, b: &Bar| {
            let apart = (a.at[0] - b.at[0]).hypot(a.at[1] - b.at[1]) * 1e-9;
            tubes(depths(a), depths(b), apart.max(a.radius.max(b.radius))) as f32
        };
        let mut between_bars = vec![0.0; bars.len() * bars.len()];
        let rows = between_bars.par_chunks_mut(bars.len().max(1)).zip(bars);
        rows.for_each(|(row, a)| row.iter_mut().zip(bars).for_each(|(value, b)| *value = between(a, b)));
        Ok(Self {
            more: network.own[..network.flats.len()]
                .iter()
                .map(|own| own - whole)
                .collect(),
            squares: grid.columns * grid.rows,
            levels: vec![vec![Pair::default(); grid.columns * grid.rows]; grid.depths.len()],
            network,
            induction,
            sheets,
            seats,
            between_bars,
            balance,
            multigrid,
        })
    }

    /// The flux through each piece from all currents.
    fn flux(&mut self, currents: &[f64]) -> Vec<f64> {
        let (flats, rest) = currents.split_at(self.network.flats.len());
        let (links, bars) = rest.split_at(self.network.links.len());
        let mut out = self.flat_flux(flats);
        out.extend(self.link_flux(links));
        let rows = self.between_bars.par_chunks(bars.len().max(1));
        out.par_extend(rows.map(|row| row.iter().zip(bars).map(|(l, i)| f64::from(*l) * i).sum::<f64>()));
        out
    }

    fn flat_flux(&mut self, currents: &[f64]) -> Vec<f64> {
        let all = &mut self.levels;
        all.iter_mut().for_each(|level| level.fill(Pair::default()));
        let flats = &self.network.flats;
        for (flat, current) in flats.iter().zip(currents) {
            let at = &mut all[self.sheets[flat.sheet as usize].level][flat.square as usize];
            *(if flat.down { &mut at.im } else { &mut at.re }) += current;
        }
        self.induction.flat(all);
        let one = |((flat, current), more): ((&Flat, &f64), &f64)| {
            let at = all[self.sheets[flat.sheet as usize].level][flat.square as usize];
            (if flat.down { at.im } else { at.re }) + more * current
        };
        flats.iter().zip(currents).zip(&self.more).map(one).collect()
    }

    /// Parts on top and those below stand far enough apart that they are taken by themselves.
    fn link_flux(&mut self, currents: &[f64]) -> Vec<f64> {
        let links = &self.network.links;
        let is_below = |seat: u32| self.sheets[self.seats[seat as usize].sheets[0]].level != 0;
        let mut all = vec![Pair::default(); self.squares];
        for (link, current) in links.iter().zip(currents) {
            let at = &mut all[link.square as usize];
            *(if is_below(link.seat) { &mut at.im } else { &mut at.re }) += current;
        }
        self.induction.upright(&mut all);
        let one = |link: &Link| {
            let at = all[link.square as usize];
            if is_below(link.seat) { at.im } else { at.re }
        };
        links.iter().map(one).collect()
    }

    /// The step that a flux left over asks for, with what goes in anywhere coming out again. Takes from the flux what
    /// a potential accounts for, so that rounding does not pile up.
    fn balanced(&self, left: &mut [f64], potential: &mut [f64], control: &Control) -> Result<Vec<f64>, Failure> {
        let mut missing = vec![0.0; self.network.places];
        for ((ends, own), left) in self.network.ends.iter().zip(&self.network.own).zip(&*left) {
            missing[ends[0] as usize] += left / own;
            missing[ends[1] as usize] -= left / own;
        }
        potential.fill(0.0);
        // Any looser, and current that comes from nowhere falsifies long narrow loops by some hundredths.
        solve(&self.balance, &self.multigrid, &missing, potential, 1e-5, 0.0, control)?;
        for (ends, left) in self.network.ends.iter().zip(left.iter_mut()) {
            *left -= potential[ends[0] as usize] - potential[ends[1] as usize];
        }
        Ok(left.iter().zip(&self.network.own).map(|(l, own)| l / own).collect())
    }
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}
