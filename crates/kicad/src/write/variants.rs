//! Design variants on a board: the list in its header, and how each footprint differs in them.

use ecad_model::{Footprint, PartVariant};

use super::Writer;
use super::fragment::Fragment;
use crate::variants::{In, board_variants_text, part_variant_text};
use crate::{Error, Node, Tree};

impl Writer<'_> {
    /// Writes the board's list of variants after its setup, where KiCad has it, if the list changed.
    pub fn variant_list(&self, tree: &mut Tree) -> Result<(), Error> {
        let (old, new) = (&self.old.variants.list, &self.new.variants.list);
        if old == new {
            return Ok(());
        }
        let root = self.tree.root();
        match root.get("variants") {
            Some(node) if new.is_empty() => tree.remove(node.id()),
            Some(node) => tree.replace(node.id(), &board_variants_text(new)),
            None if new.is_empty() => Ok(()),
            None => {
                let after = ["setup", "layers", "title_block", "paper", "page", "general"];
                let place = after.iter().find_map(|word| root.get(word));
                tree.insert(root.id(), place.map(Node::id), &board_variants_text(new))
            }
        }
    }

    /// Whether how a part differs in the variants changed, which the part itself does not show.
    pub fn has_new_variants(&self, old: &Footprint, new: &Footprint) -> bool {
        self.old.variants.parts.get(&old.uuid) != self.new.variants.parts.get(&new.uuid)
    }

    /// Writes how a part differs in each variant, after its drawings and before its 3D models, as KiCad does.
    pub fn part_variants(&self, f: &mut Fragment, node: Node, old: &Footprint, new: &Footprint) -> Result<(), Error> {
        if !self.has_new_variants(old, new) {
            return Ok(());
        }
        let settings = self.new.variants.parts.get(&new.uuid).map_or(&[][..], Vec::as_slice);
        rewrite(
            f,
            node,
            settings,
            In::Board,
            &["model", "embedded_fonts", "embedded_files"],
        )
    }
}

/// Puts `settings` in the place of the `variant` lists of `node`, before the first list that starts with one of the
/// words `before`.
pub(super) fn rewrite(
    f: &mut Fragment,
    node: Node,
    settings: &[PartVariant],
    file: In,
    before: &[&str],
) -> Result<(), Error> {
    for old in node.all("variant") {
        f.remove(old)?;
    }
    let is_before = |n: &Node| before.iter().any(|word| n.head() == word.as_bytes());
    let kept = |n: &Node| n.head() != b"variant";
    let place = node.children().filter(kept).take_while(|n| !is_before(n)).last();
    // Each goes in after the same place, so the last is put in first.
    for one in settings.iter().filter(|v| !v.is_empty()).rev() {
        f.insert_after(node, place, &part_variant_text(one, file))?;
    }
    Ok(())
}
