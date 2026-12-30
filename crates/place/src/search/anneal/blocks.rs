//! Moves of a whole block: elsewhere, turned, or to where another is. Part by part a block never gets past another one.

use ecad_model::{Nm, Point, Rect};

use super::Anneal;
use super::moves::Moves;
use crate::scene::{Spot, middle};

impl Anneal<'_> {
    pub(super) fn block_moved(&mut self) -> Option<Moves> {
        let blocks = &self.scene.blocks;
        let block = self.dice.pick(blocks)?;
        match self.dice.below(3) {
            0 => {
                let mut step = || (self.dice.between(-1.0, 1.0) * self.window) as Nm;
                let by = Point::new(step(), step());
                Some(self.carried(block, by, 0))
            }
            1 => {
                let quarter = 1 + self.dice.below(3) as u8;
                Some(self.carried(block, Point::ZERO, quarter))
            }
            _ => {
                let other = self.dice.pick(blocks)?;
                if std::ptr::eq(block, other) {
                    return None;
                }
                let by = self.middle_of_all(other) - self.middle_of_all(block);
                let mut moves = self.carried(block, by, 0);
                moves.extend(self.carried(other, -by, 0));
                Some(moves)
            }
        }
    }

    /// Every body of a block so much further on, and turned with the others about their middle. One that can't be
    /// turned keeps the way it is.
    fn carried(&self, block: &[usize], by: Point, quarter: u8) -> Moves {
        let round = self.middle_of_all(block);
        let carried = |&body: &usize| {
            let turns = self.scene.bodies[body].poses.len() as u8;
            let turn = (self.spots[body].turn + quarter) % turns;
            let from = self.middle_of(body) - round;
            (
                body,
                self.with_middle(body, turn, round + from.rotated(f64::from(quarter) * 90.0) + by),
            )
        };
        block.iter().map(carried).collect::<Vec<(usize, Spot)>>()
    }

    fn middle_of_all(&self, block: &[usize]) -> Point {
        let around = |&body: &usize| self.scene.around(body, self.spots[body]);
        middle(&block.iter().map(around).fold(Rect::EMPTY, Rect::union))
    }
}
