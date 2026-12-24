//! Zones and rule areas, with their copper.

use ecad_model::*;

use super::fragment::Fragment;
use super::points::{change_outline, pts};
use super::{UNSAVED, Writer};
use crate::{Error, Node, quote};

impl Writer<'_> {
    pub fn zone(&self, f: &mut Fragment, node: Node, old: &Zone, new: &Zone) -> Result<(), Error> {
        let known = Zone {
            net: new.net,
            layers: new.layers,
            locked: new.locked,
            outline: new.outline.clone(),
            fills: new.fills.clone(),
            src: new.src,
            ..old.clone()
        };
        let rings: Vec<Node> = node.all("polygon").filter_map(|p| p.get("pts")).collect();
        let rings: Vec<Node> = rings.into_iter().filter(|r| r.arg(0).is_some()).collect();
        if known != *new || rings.len() != new.outline.len() || rings.len() != old.outline.len() {
            return Err(UNSAVED);
        }
        for ((ring, old), new) in rings.into_iter().zip(&old.outline).zip(&new.outline) {
            change_outline(f, ring, old, new)?;
        }
        self.zone_layers(f, node, old.layers, new.layers)?;
        if old.fills != new.fills {
            self.fills(f, node, old, new)?;
        }
        self.net_and_lock(f, node, (old.net, old.locked), (new.net, new.locked))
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
        if nodes.len() == old.fills.len() && nodes.len() == new.fills.len() {
            for ((n, old), new) in nodes.into_iter().zip(&old.fills).zip(&new.fills) {
                if old.island != new.island {
                    return Err(UNSAVED);
                }
                change_outline(f, n.get("pts").ok_or(UNSAVED)?, &old.outline, &new.outline)?;
                if n.get("layer").is_some() {
                    self.names.relayer(f, n, old.layer, new.layer)?;
                }
            }
            return Ok(());
        }
        nodes.into_iter().try_for_each(|n| f.remove(n))?;
        let last = node.all("polygon").last();
        for fill in new.fills.iter().rev() {
            f.insert_after(node, last, &self.fill_text(fill))?;
        }
        let word = node.get("fill").and_then(|n| n.args().find(|w| w.raw() == b"yes"));
        match (node.get("fill"), word) {
            (_, Some(word)) if new.fills.is_empty() => f.remove(word),
            (Some(fill), None) if !new.fills.is_empty() => f.insert(fill, &[], "yes"),
            _ => Ok(()),
        }
    }

    pub fn fill_text(&self, fill: &ZoneFill) -> String {
        let layer = quote(self.names.layer(fill.layer));
        let island = if fill.island { " (island yes)" } else { "" };
        format!("(filled_polygon (layer {layer}){island} {})", pts(&fill.outline))
    }
}
