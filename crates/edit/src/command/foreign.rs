//! Items from one board made to fit another, which has layers and nets of its own.

use std::collections::HashMap;
use std::sync::Arc;

use ecad_model::*;

use super::draft::Draft;
use super::{Error, New};

/// The way from the layers and nets of one board to those of another, by their names.
pub(super) struct Foreign<'a> {
    from: &'a Board,
    layers: Vec<Option<LayerId>>,
    nets: HashMap<NetId, NetId>,
}

impl<'a> Foreign<'a> {
    pub fn new(from: &'a Board, to: &Board) -> Self {
        Self {
            from,
            layers: from.layers.iter().map(|l| to.layer(&l.name)).collect(),
            nets: HashMap::new(),
        }
    }

    fn layer(&self, layer: LayerId) -> Option<LayerId> {
        *self.layers.get(layer.0 as usize)?
    }

    fn needed(&self, layer: LayerId) -> Result<LayerId, Error> {
        let name = || self.from.layers.get(layer.0 as usize).map(|l| l.name.clone());
        self.layer(layer)
            .ok_or_else(|| Error::NoLayer(name().unwrap_or_default()))
    }

    fn set(&self, layers: LayerSet) -> LayerSet {
        layers.iter().filter_map(|l| self.layer(l)).collect()
    }

    /// The layers on which a pad looks different. What holds for all inner layers here does so there.
    fn look(&self, layers: LayerSet, to: &Board) -> LayerSet {
        let inner = |board: &Board| {
            let sides = board.copper().zip(board.layers.iter());
            let inner = sides.filter(|(_, layer)| layer.side == Side::Inner);
            inner.map(|(id, _)| id).collect::<LayerSet>()
        };
        let own = inner(self.from);
        let all = own.0 != 0 && layers.0 & own.0 == own.0;
        LayerSet(self.set(layers).0 | if all { inner(to).0 } else { 0 })
    }

    /// Back-drills through layers that the other board lacks are not taken along.
    fn machining(&self, machining: &mut Option<Box<Machining>>) {
        for drill in machining.iter_mut().flat_map(|m| &mut m.back_drills) {
            *drill = drill.and_then(|d| {
                let span = (self.layer(d.span.0)?, self.layer(d.span.1)?);
                Some(BackDrill { span, ..d })
            });
        }
    }

    /// The net of the same name, which the other board gets if it has none.
    fn net(&mut self, net: NetId, draft: &mut Draft) -> NetId {
        if net == NetId::NONE {
            return net;
        }
        *self.nets.entry(net).or_insert_with(|| {
            let name = &self.from.nets[net.0 as usize].name;
            draft.board.net(name).unwrap_or_else(|| {
                let nets = Arc::make_mut(&mut draft.board.nets);
                nets.push(Net {
                    name: name.clone(),
                    class: 0,
                });
                NetId(nets.len() as u32 - 1)
            })
        })
    }

    /// Fails when the other board lacks the layer of an item. Of a part, only what is on that layer is left out.
    pub fn settle(&mut self, new: &mut New, draft: &mut Draft) -> Result<(), Error> {
        match new {
            New::Track(t) => {
                t.layer = self.needed(t.layer)?;
                t.net = self.net(t.net, draft);
            }
            New::Via(v) => {
                if v.kind != ViaKind::Through {
                    v.span = (self.needed(v.span.0)?, self.needed(v.span.1)?);
                }
                super::add::settle_span(&draft.board, v)?;
                for (layers, _) in &mut v.others {
                    *layers = self.look(*layers, &draft.board);
                }
                self.machining(&mut v.machining);
                v.net = self.net(v.net, draft);
            }
            New::Zone(z) => {
                let z = Arc::make_mut(z);
                if let Some(first) = z
                    .layers
                    .iter()
                    .next()
                    .filter(|_| self.set(z.layers) == LayerSet::default())
                {
                    self.needed(first)?;
                }
                self.zone(z, draft);
            }
            New::Shape(s) => {
                s.layer = self.needed(s.layer)?;
                s.net = self.net(s.net, draft);
            }
            New::Text(t) => t.layer = self.needed(t.layer)?,
            New::Footprint(f) => self.part(Arc::make_mut(f), draft),
        }
        Ok(())
    }

    fn zone(&mut self, z: &mut Zone, draft: &mut Draft) {
        z.src = None;
        z.layers = self.set(z.layers);
        z.net = self.net(z.net, draft);
        z.fills
            .retain_mut(|f| self.layer(f.layer).map(|l| f.layer = l).is_some());
    }

    fn part(&mut self, f: &mut Footprint, draft: &mut Draft) {
        // What is left out here would still be in there.
        f.template = None;
        for pad in &mut f.pads {
            pad.src = None;
            pad.layers = self.set(pad.layers);
            pad.net = self.net(pad.net, draft);
            self.machining(&mut pad.machining);
            for look in &mut pad.others {
                look.layers = self.look(look.layers, &draft.board);
            }
            pad.others.retain(|look| look.layers != LayerSet::default());
        }
        for shapes in [&mut f.shapes, &mut f.private.shapes] {
            shapes.retain_mut(|s| {
                s.src = None;
                self.layer(s.layer).map(|l| s.layer = l).is_some()
            });
            shapes.iter_mut().for_each(|s| s.net = self.net(s.net, draft));
        }
        for texts in [&mut f.texts, &mut f.private.texts] {
            texts.retain_mut(|t| self.text(t, draft));
        }
        f.private.layers = self.set(f.private.layers);
        for p in &mut f.properties {
            if p.text.as_mut().is_some_and(|t| !self.text(t, draft)) {
                p.text = None;
            }
        }
        f.zones.iter_mut().for_each(|z| self.zone(Arc::make_mut(z), draft));
    }

    /// Whether a text of a part has a layer on the other board.
    fn text(&self, t: &mut Text, draft: &mut Draft) -> bool {
        let free = t.src.is_some_and(|n| self.from.free_texts.contains(&n));
        // Only the number of a text says that it is free.
        t.src = free.then(|| draft.number(None));
        if let Some(n) = t.src {
            Arc::make_mut(&mut draft.board.free_texts).insert(n);
        }
        self.layer(t.layer).map(|l| t.layer = l).is_some()
    }
}
