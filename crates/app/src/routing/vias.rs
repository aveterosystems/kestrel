//! Placing a via alone.

use std::sync::Arc;

use ecad_model::{Point, ViaKind};
use ecad_route::{Laid, NoVia, PlacedVia, ViaOptions, World, place_via};
use ecad_rules::ItemId;
use gpui::{App, Context};

use super::{picture::picture, ready::Wish};
use crate::{editing::places::snapped, workspace::Workspace};

impl Workspace {
    /// Shows where the next click would put a via.
    pub(super) fn aim_via(&mut self, at: Point, cx: &App) {
        let now = self.editing.revision;
        // After an edit it follows as soon as the board is ready again.
        if self.tool == "via"
            && let Some((_, world)) = self.routing.world.as_ref().filter(|ready| ready.0 == now)
        {
            self.routing.via = Some(self.via_at(at, world, cx));
        }
    }

    pub(super) fn place_via(&mut self, at: Point, cx: &mut Context<Self>) {
        let Some(world) = self.ready_world(cx) else {
            self.routing.wish = Some(Wish::Via(at));
            return;
        };
        match self.via_at(at, &world, cx) {
            Ok(placed) => {
                let laid = Laid {
                    vias: vec![placed.via.clone()],
                    ..Laid::default()
                };
                // It is selected then, so the next one takes its net where there is none.
                self.lay(&placed.command(), picture(&[&laid], 0, &[]), cx);
            }
            Err(why) => self.flash(why.to_string(), cx),
        }
    }

    /// On what is under the pointer, or else on the grid, with the net that is selected if there is none.
    fn via_at(&self, at: Point, world: &Arc<World>, cx: &App) -> Result<PlacedVia, NoVia> {
        let (reach, grid) = self.aim(cx);
        let copper = &self.design.facts.copper;
        let layer = self.active_layer();
        let ends = (copper.first().copied(), copper.last().copied());
        let mut options = ViaOptions {
            net: None,
            kind: ViaKind::Through,
            span: (ends.0.unwrap_or(layer), ends.1.unwrap_or(layer)),
            size: None,
            mode: self.settings.routing.mode,
            reach,
        };
        let found = place_via(world, at, &options);
        match &found {
            Ok(placed) if !matches!(placed.on, None | Some(ItemId::Zone(_))) => return found,
            Err(NoVia::NoNet) => options.net = self.selected_net(),
            _ => {}
        }
        place_via(world, snapped(at, grid), &options).or(found)
    }
}
