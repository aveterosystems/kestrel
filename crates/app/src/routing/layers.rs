//! Changing layer while a track, a pair or several nets are on their way. Every way of asking for another layer comes here through
//! `take_track_to`: a via, or one for each net, goes in at the head and the route goes on from it. Stepping passes
//! over layers that no via may reach, a list at the pointer offers those it may, and a via that is refused says why
//! and leaves the route as it was.

use ecad_model::LayerId;
use gpui::{Context, Window};

use crate::{overlays::MenuLine, workspace::Workspace};

/// The most layers in the list that a number key picks.
const NUMBERED: usize = 9;
/// How far a trackpad has to turn the wheel, in pixels, for one layer.
pub(crate) const PIXELS_FOR_A_LAYER: f32 = 40.;

impl Workspace {
    /// The layer the route is on, the one it goes on to with the next click, and those a via may reach from the
    /// head. `None` when no track, pair or bus is on its way.
    fn routing_layers(&self) -> Option<(LayerId, LayerId, Vec<LayerId>)> {
        let through = self.settings.routing.through;
        if let Some(track) = self.routing.track() {
            let route = &track.route;
            return Some((route.layer(), track.layer_to_come(), route.reachable_layers(through)));
        }
        if let Some(bus) = self.routing.bus() {
            let route = &bus.route;
            return Some((route.layer(), bus.layer_to_come(), route.reachable_layers(through)));
        }
        let pair = self.routing.pair()?;
        Some((
            pair.route.layer(),
            pair.layer_to_come(),
            pair.route.reachable_layers(through),
        ))
    }

    /// Steps the route `by` layers through those a via may reach, and the one it is on, which takes the via
    /// away again. False when nothing is on its way, so the layer being worked on steps instead.
    pub(crate) fn step_routing_layer(&mut self, by: isize, cx: &mut Context<Self>) -> bool {
        let Some((on, to_come, reachable)) = self.routing_layers() else {
            return false;
        };
        if reachable.is_empty() {
            self.flash(self.why_no_via(on), cx);
            return true;
        }
        let copper = &self.design.facts.copper;
        let mut layers: Vec<LayerId> = reachable.into_iter().chain([on]).collect();
        layers.sort_by_key(|layer| copper.iter().position(|l| l == layer));
        let at = layers.iter().position(|&l| l == to_come).unwrap_or(0) as isize;
        let next = layers[(at + by).rem_euclid(layers.len() as isize) as usize];
        self.go_to_layer(next, cx);
        true
    }

    /// Ctrl+Shift and the wheel step through the layers a via may reach, as in Altium. `lines` is how far it
    /// turned, with a trackpad's pixels made into lines. False when nothing is on its way, so the wheel zooms.
    pub(crate) fn wheel_layer(&mut self, lines: f32, cx: &mut Context<Self>) -> bool {
        if self.routing_layers().is_none() {
            return false;
        }
        self.routing.wheel += lines;
        while self.routing.wheel.abs() >= 1. {
            let by = self.routing.wheel.signum();
            self.routing.wheel -= by;
            self.step_routing_layer(by as isize, cx);
        }
        true
    }

    /// The top copper with `top`, or the bottom copper.
    pub(crate) fn go_to_outer_layer(&mut self, top: bool, cx: &mut Context<Self>) {
        let copper = &self.design.facts.copper;
        let l = if top { 0 } else { copper.len().saturating_sub(1) };
        if let Some(&layer) = copper.get(l) {
            self.go_to_layer(layer, cx);
        }
    }

    /// Takes the route to a layer, or works on that layer when nothing is on its way, and says which it is.
    pub(super) fn go_to_layer(&mut self, layer: LayerId, cx: &mut Context<Self>) {
        let Some(l) = self.design.copper_at(layer) else { return };
        self.set_layer(l, cx);
        let shown = self.routing_layers().map_or(layer, |(_, to_come, _)| to_come);
        if shown == layer {
            let design = &self.design;
            let role = design.facts.role.get(l).map_or("", |r| r).to_lowercase();
            self.flash(format!("{}, {role}.", design.layer_name(layer)), cx);
        }
    }

    /// Says why the route could not be taken to a layer, if it was not. The route goes on as it was.
    pub(super) fn tell_if_refused(&mut self, layer: LayerId, cx: &mut Context<Self>) {
        let Some((on, to_come, _)) = self.routing_layers() else {
            return;
        };
        if to_come != layer && on != layer {
            let design = &self.design;
            let (from, to) = (design.layer_name(on), design.layer_name(layer));
            let words = match self.is_kept_off(layer) {
                true => format!("The rules keep this net off {to}."),
                false => format!("A via from {from} to {to} won't fit here."),
            };
            self.flash(words, cx);
        }
    }

    /// Whether the rules keep a net on its way off a layer.
    fn is_kept_off(&self, layer: LayerId) -> bool {
        let Some((_, world)) = &self.routing.world else {
            return false;
        };
        let pair = self.routing.pair().map(|pair| pair.route.nets().to_vec());
        let track = self.routing.track().map(|track| vec![track.route.net()]);
        let nets = pair.or(track).unwrap_or(self.nets_together());
        nets.iter().any(|&net| !world.rules().layers_for(net).contains(layer))
    }

    /// Why no via leads anywhere from the layer the route is on.
    fn why_no_via(&self, on: LayerId) -> String {
        let name = self.design.layer_name(on);
        let mut others = self.design.facts.copper.iter().filter(|&&layer| layer != on);
        match others.all(|&layer| self.is_kept_off(layer)) {
            true => format!("The rules keep this net on {name}."),
            false => format!("No via from {name} fits here."),
        }
    }

    /// The list at the pointer of the layers a via may take the route to. A number key or Enter picks one.
    pub(crate) fn open_layer_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((on, to_come, reachable)) = self.routing_layers() else {
            return self.flash("Start a track first.", cx);
        };
        if reachable.is_empty() {
            return self.flash(self.why_no_via(on), cx);
        }
        let mut list = vec![Some(MenuLine::head("Go on to"))];
        for (n, layer) in reachable.into_iter().enumerate() {
            let name = self.design.layer_name(layer).to_owned();
            let line = MenuLine::new(name, move |this: &mut Workspace, _, cx| this.go_to_layer(layer, cx));
            let keys = if n < NUMBERED {
                (n + 1).to_string()
            } else {
                String::new()
            };
            list.push(Some(line.keys(keys).on(layer == to_come)));
        }
        let at = self.pointer.position;
        self.open_menu_at(list, f32::from(at.x) + 14., f32::from(at.y) + 18., window, cx);
    }
}
