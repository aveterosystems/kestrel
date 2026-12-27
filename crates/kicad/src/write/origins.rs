//! Where the grid and the files for making the board start.

use ecad_model::Point;

use super::Writer;
use crate::{Error, Node, Tree, length};

/// The words KiCad has for the drill origin and the grid origin, in its order.
const WORDS: [&str; 2] = ["aux_axis_origin", "grid_origin"];

impl Writer<'_> {
    /// Writes the origins that changed into the board's setup, before what KiCad has after them.
    pub fn origins(&self, tree: &mut Tree) -> Result<(), Error> {
        let of = |board: &ecad_model::Board| [board.drill_origin, board.grid_origin];
        let (old, new) = (of(self.old), of(self.new));
        if old == new {
            return Ok(());
        }
        let root = self.tree.root();
        let Some(setup) = root.get("setup") else {
            // shortcut: a new layer stack in the same save makes a setup of its own, which KiCad reads as well, and
            // KiCad writes no board without one; join them if a file is found that needs it
            let all: String = (0..2).filter_map(|n| Some(text(WORDS[n], new[n]?))).collect();
            let after = ["layers", "title_block", "paper", "page", "general"];
            let place = after.iter().find_map(|word| root.get(word));
            return tree.insert(root.id(), place.map(Node::id), &format!("(setup {all})"));
        };
        for n in (0..2).filter(|&n| old[n] != new[n]) {
            match (setup.get(WORDS[n]), new[n]) {
                (Some(node), None) => tree.remove(node.id())?,
                (Some(node), Some(at)) => tree.replace(node.id(), &text(WORDS[n], at))?,
                (None, None) => {}
                (None, Some(at)) => tree.insert(setup.id(), Some(place(setup, n)), &text(WORDS[n], at))?,
            }
        }
        Ok(())
    }
}

/// What an origin goes in after: the last before the settings for plots, or before the grid's for the drill origin.
fn place(setup: Node, n: usize) -> u32 {
    let is_after = |node: &Node| node.head() == b"pcbplotparams" || n == 0 && node.head() == WORDS[1].as_bytes();
    let before = setup.children().take_while(|node| !is_after(node));
    before.last().map_or(setup.id(), |node| node.id())
}

fn text(word: &str, at: Point) -> String {
    format!("({word} {} {})", length(at.x), length(at.y))
}
