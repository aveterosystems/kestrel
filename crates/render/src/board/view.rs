//! What is on screen: which layers show and how, and what is picked out.

use std::{collections::BTreeSet, sync::Arc};

use ecad_model::*;

use super::{Fault, GpuPatch, Item, Laying, Light, Painting, Ratsnest, Shade, Theme};
use crate::{
    camera::{Camera, Grid},
    colour::Colour,
    flat::{
        flags::Flags,
        marks::Mark,
        net_colours::{NetColours, NetStyle},
        palette::Palette,
    },
};

/// What the layers other than the active one look like.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LayerMode {
    All,
    /// Others keep only this much of their strength, and lose their filled areas but for the layer next to the active
    /// one, whose areas show faintly in the gaps.
    Dim(f32),
    /// The same in shades of grey, or all in one tone. Their filled areas show faintly.
    Grey(f32),
    Mono(f32),
    /// Only the active layer and the board's edge.
    Only,
}

/// How much is left of areas while a track is laid, as it goes through them and what it has to leave shows there.
pub const UNDER_WAY: f32 = 0.28;

/// What becomes of everything else while a net or a part is lit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rest {
    /// It loses its colours.
    pub grey: bool,
    /// How far it steps back towards the bare board: at 1 it is gone.
    pub by: f32,
}

impl Default for Rest {
    fn default() -> Self {
        Self { grey: false, by: 0.8 }
    }
}

/// How strong grey layers and those in one tone are for each part of what dimmed ones are, as they have no colour to
/// be seen by, and how strong their areas are.
const GREY: f32 = 1.6;
const MONO: f32 = 1.4;
const FLAT_AREAS: f32 = 0.08;
/// How strong the layer next to the active one is for each part of what the other dimmed ones are.
const NEXT_AREAS: f32 = 1.5;

/// How strongly each kind of copper shows on the active layer, from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strengths {
    pub tracks: f32,
    pub pads: f32,
    pub vias: f32,
    pub areas: f32,
    /// The borders of zones and rule areas.
    pub outlines: f32,
}

impl Default for Strengths {
    fn default() -> Self {
        Self {
            tracks: 1.0,
            pads: 1.0,
            vias: 1.0,
            areas: 0.86,
            outlines: 0.5,
        }
    }
}

/// Everything about a picture but the board itself. Changing any of it is cheap.
#[derive(Clone, Debug)]
pub struct View {
    pub camera: Camera,
    /// How wide the board looks as it turns over like a card: 1 when it lies flat, and never 0.
    pub width: f32,
    /// Real pixels for each one the user counts in, for line widths and letters.
    pub pixel_ratio: f32,
    pub visible: LayerSet,
    pub active: LayerId,
    pub mode: LayerMode,
    /// How solid the active layer is, from 0 to 1. Below 1 the layers under it show through it, in more of their colour.
    pub front: f32,
    pub strengths: Strengths,
    /// Everything has the shape it is made in. Without it pads have square corners and printed lines are thin from
    /// afar, which is easier to read.
    pub exact: bool,
    pub theme: Arc<Theme>,
    /// The colours of nets, in place of those of the layers and of the connections still to route.
    pub net_colours: Option<NetColours>,
    pub grid: Option<Grid>,
    /// Net names on tracks and pads, and pad numbers, once there is room for them.
    pub names: bool,
    pub part_names: bool,
    /// The uuids of parts that show no name.
    pub unnamed: Arc<BTreeSet<Arc<str>>>,
    /// The lit nets, from [`Scene::light`](crate::Scene::light).
    pub light: Option<Arc<Light>>,
    pub rest: Rest,
    /// Results over the copper, from [`Scene::paint`](crate::Scene::paint). While there are any, no net is lit.
    pub painting: Option<Arc<Painting>>,
    /// What has changed since the scene was made.
    pub patch: Option<Arc<GpuPatch>>,
    /// How far the patch's moving things and all outlines are from their places.
    pub moved: Point,
    pub selected: Arc<Vec<Item>>,
    pub hovered: Option<Item>,
    /// Nets with a line round all of their tracks, pads and vias. A lit one gets it once the light is all the way through.
    pub traced: Vec<NetId>,
    /// Those of lit nets stand out from the rest.
    pub ratsnest: Arc<Ratsnest>,
    /// Where something is wrong.
    pub flags: Arc<Flags>,
    /// What is wrong there, each thing once.
    pub faults: Arc<Vec<Fault>>,
    /// How far the moving ends of the connections still to route are from their places.
    pub pulled: Point,
    pub marks: Vec<Mark>,
    /// Copper that is being laid.
    pub laying: Option<Arc<Laying>>,
    /// The room that things on the active layer ask it to leave.
    pub shading: Option<Shade>,
    /// Seconds on any clock, for movement. `None` shows how everything ends up, as reduced motion wants.
    pub time: Option<f64>,
}

impl View {
    /// The whole board from above in the dark theme, with copper, the top printing and the edge.
    pub fn new(board: &Board, camera: Camera) -> Self {
        let show = |(i, l): (usize, &Layer)| {
            let near = if camera.flipped { Side::Bottom } else { Side::Top };
            let on =
                matches!(l.kind, LayerKind::Copper(_) | LayerKind::Edge) || l.kind == LayerKind::Silk && l.side == near;
            on.then_some(LayerId(i as u8))
        };
        let copper = if camera.flipped {
            board.copper().last()
        } else {
            board.copper().next()
        };
        Self {
            camera,
            width: 1.0,
            pixel_ratio: 1.0,
            visible: board.layers.iter().take(128).enumerate().filter_map(show).collect(),
            active: copper.unwrap_or(LayerId(0)),
            mode: LayerMode::Dim(0.26),
            front: 1.0,
            strengths: Strengths::default(),
            exact: false,
            theme: Arc::new(Theme::dark(board)),
            net_colours: None,
            grid: None,
            names: true,
            part_names: true,
            unnamed: Arc::default(),
            light: None,
            rest: Rest::default(),
            painting: None,
            patch: None,
            moved: Point::ZERO,
            selected: Arc::default(),
            hovered: None,
            traced: vec![],
            ratsnest: Arc::default(),
            flags: Arc::default(),
            faults: Arc::default(),
            pulled: Point::ZERO,
            marks: vec![],
            laying: None,
            shading: None,
            time: None,
        }
    }

    /// Whether anything of a layer is seen.
    pub fn shows(&self, board: &Board, l: LayerId) -> bool {
        self.level(board, l).0 > 0.0
    }

    /// The colours of nets where copper takes them. Under a result it keeps those of its layers.
    pub(crate) fn on_copper(&self) -> Option<&NetColours> {
        let colours = self.net_colours.as_ref().filter(|colours| colours.on_copper);
        colours.filter(|_| self.painting.is_none())
    }

    /// The colour of a net's copper, unless it is that of its layer.
    pub(crate) fn copper_of(&self, net: u32) -> Option<Colour> {
        self.on_copper()?.get(net)
    }

    /// The colour of letters on a net's copper, on which they would otherwise have `usual`, and whether they need a halo,
    /// as more than one colour lies under them.
    pub(crate) fn letters_on_net(&self, net: u32, usual: Palette) -> (Palette, bool) {
        let Some((colours, own)) = self.on_copper().zip(self.copper_of(net)) else {
            return (usual, false);
        };
        match colours.style_at(self.camera.scale * 1e6 / f64::from(self.pixel_ratio)) {
            NetStyle::Solid => (self.theme.letters_on(own), false),
            NetStyle::Outline => (usual, false),
            NetStyle::Checks | NetStyle::Stripes | NetStyle::Centre => (Palette::Ink, true),
        }
    }

    /// How strongly a layer's items and its filled areas show.
    pub(crate) fn level(&self, board: &Board, l: LayerId) -> (f32, f32) {
        let layer = |l: LayerId| board.layers.get(l.0 as usize);
        let Some(this) = layer(l).filter(|_| l == self.active || self.visible.contains(l)) else {
            return (0.0, 0.0);
        };
        if this.kind == LayerKind::Edge {
            return (1.0, 1.0);
        }
        let copper = matches!(this.kind, LayerKind::Copper(_));
        // Printing and mask go with the outer copper they lie on, and notes are about the whole board.
        let partner = this.kind == LayerKind::User
            || !copper
                && layer(self.active).is_some_and(|a| a.side == this.side && matches!(a.kind, LayerKind::Copper(_)));
        match self.mode {
            LayerMode::Only if l == self.active => (1.0, (self.strengths.areas * 1.6).min(1.0)),
            LayerMode::Only => (0.0, 0.0),
            _ if l == self.active && self.shading.is_some() => (1.0, self.strengths.areas * UNDER_WAY),
            _ if l == self.active || partner => (1.0, self.strengths.areas),
            LayerMode::All => (0.8, self.strengths.areas * 0.3),
            LayerMode::Dim(to) => {
                let by = to + (1.0 - to) * self.nearer();
                if self.is_next(board, l) {
                    let areas = (by * NEXT_AREAS).min(1.0);
                    (areas, areas * self.strengths.areas)
                } else {
                    (by, 0.0)
                }
            }
            LayerMode::Grey(_) | LayerMode::Mono(_) => (self.others(), FLAT_AREAS),
        }
    }

    /// Whether this is the copper layer next to the active one, on the way into the board.
    pub(crate) fn is_next(&self, board: &Board, l: LayerId) -> bool {
        let copper: Vec<LayerId> = board.copper().collect();
        let Some(at) = copper.iter().position(|&c| c == self.active) else {
            return false;
        };
        let next = if at + 1 == copper.len() {
            at.checked_sub(1)
        } else {
            Some(at + 1)
        };
        next.is_some_and(|next| copper[next] == l)
    }

    /// How strongly rings show when they are not on the active layer.
    pub(crate) fn others(&self) -> f32 {
        match self.mode {
            LayerMode::All => 0.8,
            LayerMode::Dim(to) => to,
            LayerMode::Grey(to) => (to * GREY).min(1.0),
            LayerMode::Mono(to) => (to * MONO).min(1.0),
            LayerMode::Only => 0.0,
        }
    }

    /// How much nearer dimmed layers come to their full colour, as they are seen through the one in front.
    pub(crate) fn nearer(&self) -> f32 {
        ((1.0 - self.front) * 1.6).clamp(0.0, 0.9)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_next_dimmed_layer_shows_its_areas() {
        let layer = |name: &str, side| Layer {
            name: name.into(),
            title: None,
            kind: LayerKind::Copper(CopperUse::Signal),
            side,
        };
        let board = Board {
            layers: vec![
                layer("F.Cu", Side::Top),
                layer("In1.Cu", Side::Inner),
                layer("In2.Cu", Side::Inner),
                layer("B.Cu", Side::Bottom),
            ]
            .into(),
            ..Board::default()
        };
        let mut view = View::new(
            &board,
            Camera::fit(Rect::around([Point::ZERO, Point::mm(1.0, 1.0)]), [100, 100], 0.0, false),
        );
        for (active, next) in [(0, 1), (1, 2), (3, 2)] {
            view.active = LayerId(active);
            for l in (0..4).filter(|&l| l != active) {
                let (items, areas) = view.level(&board, LayerId(l));
                assert_eq!(areas > 0.0, l == next, "{l} below {active}");
                assert!(items >= areas && items < 1.0);
            }
        }
    }
}
