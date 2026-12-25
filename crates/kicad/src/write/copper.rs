//! Tracks and vias.

use ecad_model::*;

use super::fragment::Fragment;
use super::motion::Motion;
use super::names::alike;
use super::pad::swap_sides;
use super::{UNSAVED, Writer};
use crate::values::point;
use crate::{Error, Node};

impl Writer<'_> {
    pub fn track(&self, f: &mut Fragment, node: Node, old: &Track, new: &Track) -> Result<(), Error> {
        let ends = |t: &Track| match t.shape {
            TrackShape::Line { start, end } => (start, None, end),
            TrackShape::Arc(arc) => (arc.start, Some(arc.mid), arc.end),
        };
        let ((from, _, to), (start, mid, end)) = (ends(old), ends(new));
        let (first, last) = (node.get("start").ok_or(UNSAVED)?, node.get("end").ok_or(UNSAVED)?);
        f.point(first, start)?;
        f.point(last, end)?;
        match (node.get("mid"), mid) {
            (Some(n), Some(mid)) => f.point(n, mid)?,
            // An arc too flat to be one is a line on the board, but still has a middle.
            (Some(n), None) => {
                let motion = Motion::between(&[from, to], &[start, end]).ok_or(UNSAVED)?;
                f.point(n, motion.point(point(n).ok_or(UNSAVED)?))?;
            }
            (None, None) => {}
            (None, Some(_)) => return Err(UNSAVED),
        }
        if old.width != new.width {
            f.setting(node, "width", &["end"], new.width)?;
        }
        self.names.relayer(f, node, old.layer, new.layer)?;
        self.net_and_lock(f, node, (old.net, old.locked), (new.net, new.locked))
    }

    pub fn via(&self, f: &mut Fragment, node: Node, old: &Via, new: &Via) -> Result<(), Error> {
        if new.kind != old.kind {
            return Err(UNSAVED);
        }
        f.point(node.get("at").ok_or(UNSAVED)?, new.at)?;
        if old.size != new.size {
            f.setting(node, "size", &["at"], new.size)?;
        }
        if old.drill != new.drill {
            f.setting(node, "drill", &["size"], new.drill)?;
        }
        if old.span != new.span {
            let layers = node.get("layers").ok_or(UNSAVED)?;
            for (word, layer) in layers.args().zip([new.span.0, new.span.1]) {
                f.replace(word, &alike(word, self.names.layer(layer)))?;
            }
        }
        if old.free != new.free {
            node.all("free").try_for_each(|word| f.remove(word))?;
            if new.free {
                let before = [
                    "layers",
                    "remove_unused_layers",
                    "keep_end_layers",
                    "start_end_only",
                    "locked",
                ];
                f.insert(node, &before, self.names.free())?;
            }
        }
        if old.cover != new.cover {
            // Nothing but turning a via over changes it so far.
            if old.cover.turned_over() != new.cover {
                return Err(UNSAVED);
            }
            for word in ["tenting", "covering", "plugging"]
                .into_iter()
                .filter_map(|word| node.get(word))
            {
                swap_sides(f, word)?;
            }
        }
        if old.machining != new.machining {
            let turned = |m: &Machining| m.turned_over(|l| self.new.opposite(l));
            if old.machining.as_deref().map(turned).as_ref() != new.machining.as_deref() {
                return Err(UNSAVED);
            }
            self.turn_machining_over(f, node)?;
        }
        self.via_sizes(f, node, old, new)?;
        self.net_and_lock(f, node, (old.net, old.locked), (new.net, new.locked))
    }

    /// What tracks, vias and zones all have.
    pub fn net_and_lock(
        &self,
        f: &mut Fragment,
        node: Node,
        old: (NetId, bool),
        new: (NetId, bool),
    ) -> Result<(), Error> {
        if old.0 != new.0 {
            self.names.set_net(f, node, new.0)?;
        }
        if old.1 != new.1 {
            self.names.flag(f, node, "locked", new.1)?;
        }
        Ok(())
    }
}
