//! Zones and rule areas, with their settings and their copper.

use ecad_model::*;

use super::fragment::Fragment;
use super::fresh::keepout as keepout_text;
use super::points::{change_outline, pts};
use super::pour::{fill_settings, join_word};
use super::{UNSAVED, Writer};
use crate::{Error, Node, length, quote};

impl Writer<'_> {
    pub fn zone(&self, f: &mut Fragment, node: Node, old: &Zone, new: &Zone) -> Result<(), Error> {
        let rings: Vec<Node> = node.all("polygon").filter_map(|p| p.get("pts")).collect();
        let rings: Vec<Node> = rings.into_iter().filter(|r| r.arg(0).is_some()).collect();
        // A rule area may forbid other things, but stays a rule area.
        let is_known = old.keepout.is_some() == new.keepout.is_some()
            && old.teardrop == new.teardrop
            && self.has_same_offsets(old, new);
        if !is_known || rings.len() != new.outline.len() || rings.len() != old.outline.len() {
            return Err(UNSAVED);
        }
        for ((ring, old), new) in rings.into_iter().zip(&old.outline).zip(&new.outline) {
            change_outline(f, ring, old, new)?;
        }
        self.zone_layers(f, node, old.layers, new.layers)?;
        if let (true, Some(keepout)) = (old.keepout != new.keepout, new.keepout) {
            f.replace(node.get("keepout").ok_or(UNSAVED)?, keepout_text(keepout).trim_start())?;
        }
        settings(f, node, old, new)?;
        if old.fills != new.fills {
            self.fills(f, node, old, new)?;
        }
        self.net_and_lock(f, node, (old.net, old.locked), (new.net, new.locked))
    }

    /// Whether the grid of a hatch is where it was, or on the other side with the rest of the zone.
    fn has_same_offsets(&self, old: &Zone, new: &Zone) -> bool {
        let (PourStyle::Hatched(old), PourStyle::Hatched(new)) = (&old.pour.style, &new.pour.style) else {
            return true;
        };
        let over = || old.offsets.iter().map(|(&l, &at)| (self.new.opposite(l), at)).collect();
        old.offsets == new.offsets || new.offsets == over()
    }

    fn zone_layers(&self, f: &mut Fragment, node: Node, old: LayerSet, new: LayerSet) -> Result<(), Error> {
        if old == new {
            return Ok(());
        }
        let layers = node.args().find(|l| matches!(l.head(), b"layer" | b"layers"));
        let layers = layers.ok_or(UNSAVED)?;
        let over: LayerSet = old.iter().map(|l| self.new.opposite(l)).collect();
        if new == over {
            for p in node.all("property").filter_map(|p| p.get("layer")) {
                self.names.turn_over(f, p)?;
            }
            return self.names.turn_over(f, layers);
        }
        f.replace(layers, &self.names.layers(new, false))
    }

    fn fills(&self, f: &mut Fragment, node: Node, old: &Zone, new: &Zone) -> Result<(), Error> {
        // KiCad 5 also stored copper as lines, which only hold where they were.
        node.all("fill_segments").try_for_each(|n| f.remove(n))?;
        let nodes: Vec<Node> = node.all("filled_polygon").collect();
        let is_moved = nodes.len() == old.fills.len()
            && old.fills.len() == new.fills.len()
            && old
                .fills
                .iter()
                .zip(&new.fills)
                .all(|(old, new)| has_same_form(old, new));
        if is_moved {
            for ((n, old), new) in nodes.into_iter().zip(&old.fills).zip(&new.fills) {
                change_outline(f, n.get("pts").ok_or(UNSAVED)?, &old.outline, &new.outline)?;
                if n.get("layer").is_some() {
                    self.names.relayer(f, n, old.layer, new.layer)?;
                }
            }
            return Ok(());
        }
        nodes.into_iter().try_for_each(|n| f.remove(n))?;
        // Older files are taken to have a line round their copper unless they say that they do not.
        if self.names.version < 20250210 {
            match node.get("filled_areas_thickness").map(|n| (n, n.arg(0))) {
                Some((_, Some(word))) => f.replace(word, "no")?,
                Some((list, None)) => f.remove(list)?,
                None => f.insert(node, &["min_thickness"], "(filled_areas_thickness no)")?,
            }
        }
        let last = node.all("polygon").last();
        for fill in &new.fills {
            f.insert_after(node, last, &self.fill_text(fill))?;
        }
        Ok(())
    }

    pub fn fill_text(&self, fill: &ZoneFill) -> String {
        let layer = quote(self.names.layer(fill.layer));
        let island = if fill.island { " (island yes)" } else { "" };
        format!("(filled_polygon (layer {layer}){island} {})", pts(&fill.outline))
    }
}

/// Whether copper has only been moved, so that its text can keep its layout.
fn has_same_form(old: &ZoneFill, new: &ZoneFill) -> bool {
    old.island == new.island && old.outline.len() == new.outline.len()
}

/// What says how a zone is filled. Its words stand in the order that KiCad writes them in.
fn settings(f: &mut Fragment, node: Node, old: &Zone, new: &Zone) -> Result<(), Error> {
    if old.name != new.name {
        let name = new.name.as_ref().map(|name| format!("(name {})", quote(name)));
        change_list(f, node, "name", &["uuid", "tstamp", "layer", "layers"], name)?;
    }
    if old.priority != new.priority {
        let priority = (new.priority > 0).then(|| format!("(priority {})", new.priority));
        change_list(f, node, "priority", &["hatch"], priority)?;
    }
    if (old.join, old.clearance) != (new.join, new.clearance) {
        let (join, clearance) = (join_word(new.join), length(new.clearance));
        let joins = format!("(connect_pads{join} (clearance {clearance}))");
        change_list(f, node, "connect_pads", &["hatch", "priority", "attr"], Some(joins))?;
    }
    if old.min_width != new.min_width {
        f.setting(node, "min_thickness", &["connect_pads"], new.min_width)?;
    }
    let of = |z: &Zone| (z.spoke_gap, z.spoke_width, z.fills.is_empty());
    if of(old) != of(new) || old.pour != new.pour {
        let after = ["min_thickness", "filled_areas_thickness", "keepout"];
        change_list(f, node, "fill", &after, Some(fill_settings(new)))?;
    }
    Ok(())
}

/// Replaces a list, or adds it after one of `after`, or takes it out.
fn change_list(f: &mut Fragment, node: Node, name: &str, after: &[&str], new: Option<String>) -> Result<(), Error> {
    match (node.get(name), new) {
        (Some(list), Some(new)) => f.replace(list, &new),
        (Some(list), None) => f.remove(list),
        (None, Some(new)) => f.insert(node, after, &new),
        (None, None) => Ok(()),
    }
}
