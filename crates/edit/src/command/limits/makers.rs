//! Which published limits suit a board, and whose it has.

use std::ops::RangeInclusive;

use ecad_model::{Board, Limit, Limits, Nm, StackKind};
use ecad_rules::limits_in_force;

use super::published::MAKER_LIMITS;

/// What a maker builds as its usual service, without anything that costs more.
#[derive(Debug, PartialEq)]
pub struct MakerLimits {
    pub maker: &'static str,
    /// The maker, with the finish where the figures depend on it.
    pub name: &'static str,
    /// The pages the figures are from.
    pub pages: &'static [&'static str],
    pub copper_layers: RangeInclusive<usize>,
    /// The thickest copper they are for, as it is ordered.
    pub copper: Nm,
    /// In the order of [`Limit::ALL`]. `None` is what the pages don't give.
    pub(super) figures: [Option<Nm>; 8],
    /// Between pads of different nets, where it needs more than between tracks.
    pub pad_gap: Option<Nm>,
    /// What the maker asks for that a board has no limit for.
    pub note: &'static str,
}

/// How much thicker finished copper may be than it is called: OSH Park has 43 µm for an ounce.
const PLATED: Nm = 10_000;

/// KiCad's layer stack begins with this.
const USUAL_COPPER: Nm = 35_000;

/// With more limits than this that differ, a board isn't said to have those of a maker.
const MOST_OTHERS: usize = 3;

impl MakerLimits {
    /// Those for a board with its copper layers and its thickest copper. The first of a maker is its simplest board.
    pub fn for_board(board: &Board) -> Vec<&'static Self> {
        Self::for_copper(board.copper().count(), thickest_copper(board))
    }

    /// The same for so many copper layers, of which the thickest is as thick as given.
    pub fn for_copper(count: usize, thickest: Nm) -> Vec<&'static Self> {
        let fitting = MAKER_LIMITS.iter().filter(|one| one.takes(count, thickest));
        let fitting: Vec<&Self> = fitting.collect();
        let is_closest = |one: &&Self| {
            let others = fitting.iter().filter(|other| other.maker == one.maker);
            others.map(|other| other.copper).min() == Some(one.copper)
        };
        fitting.iter().copied().filter(is_closest).collect()
    }

    /// Whose limits a board has, with those that are other than published. `None` when they are like nobody's.
    pub fn on(board: &Board) -> Option<(&'static Self, Vec<Limit>)> {
        let own = limits_in_force(&board.limits);
        let suited = Self::for_board(board);
        let others = |one: &Self| -> Vec<Limit> {
            let published = limits_in_force(&one.limits());
            let differs = |limit: &Limit| limit.of(&own) != limit.of(&published);
            Limit::ALL.into_iter().filter(differs).collect()
        };
        let all = suited.iter().copied().chain(&MAKER_LIMITS);
        let closest = all.map(|one| (one, others(one))).min_by_key(|(_, others)| others.len());
        closest.filter(|(_, others)| others.len() <= MOST_OTHERS)
    }

    /// Whether they are for as many copper layers as a board has, and for copper as thick.
    pub fn is_for(&self, board: &Board) -> bool {
        self.takes(board.copper().count(), thickest_copper(board))
    }

    fn takes(&self, count: usize, thickest: Nm) -> bool {
        self.copper_layers.contains(&count) && thickest <= self.copper + PLATED
    }

    pub fn limits(&self) -> Limits {
        let mut limits = Limits::default();
        for (limit, figure) in Limit::ALL.into_iter().zip(self.figures) {
            limit.set(&mut limits, figure);
        }
        limits
    }

    /// What they are for, such as "4 layers or more, copper up to 35 µm".
    pub fn about(&self) -> String {
        let (from, to) = (self.copper_layers.start(), self.copper_layers.end());
        let more = if from == to { "" } else { " or more" };
        format!("{from} layers{more}, copper up to {} µm", self.copper as f64 / 1000.0)
    }
}

fn thickest_copper(board: &Board) -> Nm {
    let copper = board
        .stackup
        .iter()
        .filter(|sheet| matches!(sheet.kind, StackKind::Copper(_)));
    copper.map(|sheet| sheet.thickness).max().unwrap_or(USUAL_COPPER)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ecad_model::{CopperUse, Layer, LayerId, LayerKind, Side, StackLayer};

    use super::*;

    fn board(count: usize, copper: Nm) -> Board {
        let layer = |n: usize| Layer {
            name: format!("L{n}").into(),
            title: None,
            kind: LayerKind::Copper(CopperUse::Signal),
            side: Side::Inner,
        };
        let sheet = StackLayer {
            name: "".into(),
            kind: StackKind::Copper(LayerId(0)),
            thickness: copper,
            material: None,
            colour: None,
            permittivity: None,
            loss_tangent: None,
            roughness: Default::default(),
            spec_frequency: None,
            dielectric_model: Default::default(),
        };
        Board {
            layers: Arc::new((0..count).map(layer).collect()),
            stackup: Arc::new(vec![sheet]),
            ..Board::default()
        }
    }

    fn names(board: &Board) -> Vec<(&str, Nm)> {
        let all = MakerLimits::for_board(board).into_iter();
        all.map(|one| (one.name, one.limits().clearance.unwrap() / 1000))
            .collect()
    }

    #[test]
    fn a_board_gets_the_figures_for_its_layers_and_copper() {
        let two = [
            ("JLCPCB", 100),
            ("OSH Park", 152),
            ("Multi-CB", 100),
            ("AISLER HASL", 150),
            ("AISLER ENIG", 125),
        ];
        assert_eq!(names(&board(2, 35_000)), two);
        // OSH Park's outer copper is 43 µm for an ounce.
        let four = [
            ("JLCPCB", 90),
            ("OSH Park", 127),
            ("Multi-CB", 100),
            ("AISLER ENIG", 125),
        ];
        assert_eq!(names(&board(4, 43_200)), four);
        let heavy = [
            ("JLCPCB", 150),
            ("Multi-CB", 150),
            ("AISLER HASL", 175),
            ("AISLER ENIG", 175),
        ];
        assert_eq!(names(&board(4, 70_000)), heavy);
        assert_eq!(names(&board(8, 210_000)), [("Multi-CB", 450)]);
        assert_eq!(names(&board(2, 400_000)), []);
    }

    #[test]
    fn every_figure_is_of_a_size_that_can_be() {
        for one in &MAKER_LIMITS {
            let limits = one.limits();
            for limit in Limit::ALL {
                let is_usual = |length: Nm| (50_000..=800_000).contains(&length);
                assert!(limit.of(&limits).is_none_or(is_usual), "{one:?} {limit:?}");
            }
            // What a via needs for its hole and its ring can't be more than the least via, if that is given.
            assert!(
                limits
                    .via_size
                    .is_none_or(|size| size >= limits.hole.unwrap() + 2 * limits.annular_ring.unwrap())
            );
            assert!(one.pages.iter().all(|page| page.starts_with("https://")));
        }
    }

    #[test]
    fn whose_limits_a_board_has_is_seen_from_them_alone() {
        let mut board = board(4, 35_000);
        assert!(MakerLimits::on(&board).is_none(), "KiCad's own are nobody's");
        for one in MakerLimits::for_board(&board.clone()) {
            board.limits = Arc::new(one.limits());
            assert_eq!(MakerLimits::on(&board), Some((one, vec![])));
            // KiCad writes its own where the maker gives none.
            board.limits = Arc::new(limits_in_force(&one.limits()));
            assert_eq!(MakerLimits::on(&board), Some((one, vec![])));
        }
        let limits = Arc::make_mut(&mut board.limits);
        (limits.hole, limits.via_size) = (Some(400_000), Some(800_000));
        let (maker, others) = MakerLimits::on(&board).unwrap();
        assert_eq!((maker.name, others), ("AISLER ENIG", vec![Limit::ViaSize, Limit::Hole]));
    }
}
