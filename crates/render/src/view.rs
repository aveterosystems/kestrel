//! What is on screen: where the camera is, which layers show and how, and what is picked out.

use std::sync::Arc;

use ecad_model::*;

use crate::{light::Light, paint::Painting, scene::Item};

/// Red, green, blue and strength, from 0 to 1, as a colour picker gives them.
pub type Colour = [f32; 4];

pub const fn rgb(hex: u32) -> Colour {
    [
        (hex >> 16 & 0xff) as f32 / 255.0,
        (hex >> 8 & 0xff) as f32 / 255.0,
        (hex & 0xff) as f32 / 255.0,
        1.0,
    ]
}

const fn faded(hex: u32, alpha: f32) -> Colour {
    let [r, g, b, _] = rgb(hex);
    [r, g, b, alpha]
}

/// Looks straight at the board. Pixels are real ones, with 0, 0 at the top left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// The place on the board in the middle of the picture, in nanometres.
    pub centre: [f64; 2],
    /// Pixels for each nanometre.
    pub scale: f64,
    /// Seen from below, so left and right change places.
    pub flipped: bool,
}

/// One pixel is 4 nm at the closest and 1 mm at the furthest.
const ZOOM: (f64, f64) = (1e-6, 0.25);

impl Camera {
    /// Shows all of `area` with a margin of pixels around it.
    pub fn fit(area: Rect, size: [u32; 2], margin: f64, flipped: bool) -> Self {
        let area = if area.is_empty() {
            Rect {
                min: Point::ZERO,
                max: Point::mm(100.0, 100.0),
            }
        } else {
            area
        };
        let side = |a: Nm, b: Nm, pixels: u32| (pixels as f64 - 2.0 * margin).max(1.0) / ((b - a) as f64).max(1000.0);
        let scale = side(area.min.x, area.max.x, size[0]).min(side(area.min.y, area.max.y, size[1]));
        Self {
            centre: [
                (area.min.x as f64 + area.max.x as f64) / 2.0,
                (area.min.y as f64 + area.max.y as f64) / 2.0,
            ],
            scale: scale.clamp(ZOOM.0, ZOOM.1),
            flipped,
        }
    }

    fn mirror(&self) -> f64 {
        if self.flipped { -1.0 } else { 1.0 }
    }

    pub fn to_board(&self, pixel: [f64; 2], size: [u32; 2]) -> Point {
        let x = self.centre[0] + (pixel[0] - size[0] as f64 / 2.0) * self.mirror() / self.scale;
        let y = self.centre[1] + (pixel[1] - size[1] as f64 / 2.0) / self.scale;
        Point::new(x.round() as Nm, y.round() as Nm)
    }

    pub fn to_pixel(&self, p: Point, size: [u32; 2]) -> [f64; 2] {
        [
            (p.x as f64 - self.centre[0]) * self.scale * self.mirror() + size[0] as f64 / 2.0,
            (p.y as f64 - self.centre[1]) * self.scale + size[1] as f64 / 2.0,
        ]
    }

    /// Zooms by `factor` and keeps what is under `pixel` where it is.
    pub fn zoom(&mut self, pixel: [f64; 2], size: [u32; 2], factor: f64) {
        let off = [
            (pixel[0] - size[0] as f64 / 2.0) * self.mirror(),
            pixel[1] - size[1] as f64 / 2.0,
        ];
        let before = self.scale;
        self.scale = (self.scale * factor).clamp(ZOOM.0, ZOOM.1);
        for (c, o) in self.centre.iter_mut().zip(off) {
            *c += o / before - o / self.scale;
        }
    }

    pub fn pan(&mut self, pixels: [f64; 2]) {
        self.centre[0] -= pixels[0] * self.mirror() / self.scale;
        self.centre[1] -= pixels[1] / self.scale;
    }

    /// The part of the board that shows.
    pub fn area(&self, size: [u32; 2]) -> Rect {
        let far = [size[0] as f64, size[1] as f64];
        Rect::around([self.to_board([0.0, 0.0], size), self.to_board(far, size)])
    }
}

/// What the layers other than the active one look like.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LayerMode {
    All,
    /// Others keep only this much of their strength, and lose their filled areas.
    Dim(f32),
    /// Only the active layer and the board's edge.
    Only,
}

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
            areas: 0.24,
            outlines: 0.5,
        }
    }
}

/// Every colour in the picture. The two built-in ones come from the approved mockup.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub ground: Colour,
    pub board: Colour,
    pub grid: Colour,
    /// The board's edge, connections still to route, part names.
    pub ink: Colour,
    pub faint: Colour,
    /// Rings of pads and vias that go through the board.
    pub ring: Colour,
    /// Lit pads and whatever is selected.
    pub gold: Colour,
    pub error: Colour,
    /// The box that selects.
    pub action: Colour,
    /// Around lit tracks.
    pub glow: Colour,
    pub on_copper: Colour,
    pub on_gold: Colour,
    /// One for each of the board's layers. Missing ones take `faint`.
    pub layers: Vec<Colour>,
}

impl Theme {
    pub fn dark(board: &Board) -> Self {
        const COPPER: [u32; 8] = [
            0xe2533f, 0x5dbb63, 0xb18af0, 0x35b7cb, 0xe477b5, 0xb2bd40, 0x8a97f7, 0x3f86f2,
        ];
        const USER: [u32; 6] = [0xc9b27c, 0x7fb3a6, 0xa9a0d8, 0xd29a8a, 0x8fb0d6, 0xb4b98a];
        Self {
            ground: rgb(0x121418),
            board: rgb(0x1b1d21),
            grid: rgb(0x3a3e44),
            ink: rgb(0xedeef0),
            faint: rgb(0x90949a),
            ring: rgb(0xd9a640),
            gold: rgb(0xf0b93a),
            error: rgb(0xff7f6b),
            action: rgb(0xf0b93a),
            glow: rgb(0xfff3cf),
            on_copper: rgb(0x0d0e10),
            on_gold: rgb(0x0d0e10),
            layers: layer_colours(
                board,
                &COPPER,
                &USER,
                rgb(0xedeef0),
                faded(0xd5d9db, 0.85),
                rgb(0x90949a),
            ),
        }
    }

    pub fn light(board: &Board) -> Self {
        const COPPER: [u32; 8] = [
            0xc4472a, 0x2a8a4a, 0x7a4cc2, 0x17809a, 0xb03f7f, 0x667a16, 0x5061c8, 0x1b62c2,
        ];
        const USER: [u32; 6] = [0x8a6d24, 0x2f7a6a, 0x6a5fae, 0x9c5240, 0x3f6ca0, 0x6c7236];
        Self {
            ground: rgb(0xfbfcfe),
            board: rgb(0xffffff),
            grid: rgb(0xc4c9d0),
            ink: rgb(0x16181c),
            faint: rgb(0x6d7278),
            ring: rgb(0xb98412),
            gold: rgb(0xd99a00),
            error: rgb(0xc8321c),
            action: rgb(0xb98412),
            glow: rgb(0x13211f),
            on_copper: rgb(0xffffff),
            on_gold: rgb(0x0d0e10),
            layers: layer_colours(
                board,
                &COPPER,
                &USER,
                rgb(0x16181c),
                faded(0x5b6670, 0.9),
                rgb(0x6d7278),
            ),
        }
    }
}

fn layer_colours(
    board: &Board,
    copper: &[u32; 8],
    user: &[u32; 6],
    edge: Colour,
    silk: Colour,
    faint: Colour,
) -> Vec<Colour> {
    let last = board.copper().last();
    let (mut inner, mut users) = (0, 0);
    let next = |list: &[u32], n: &mut usize| {
        *n += 1;
        rgb(list[(*n - 1) % list.len()])
    };
    let colour = |(i, l): (usize, &Layer)| match l.kind {
        LayerKind::Copper(_) if Some(LayerId(i as u8)) == last && i > 0 => rgb(copper[7]),
        LayerKind::Copper(_) if l.side == Side::Top => rgb(copper[0]),
        LayerKind::Copper(_) => next(&copper[1..7], &mut inner),
        LayerKind::Silk => silk,
        LayerKind::Mask => faded(0xa066d3, 0.6),
        LayerKind::Paste => faded(0x9aa4ad, 0.6),
        LayerKind::Adhesive => faded(0x4f8f8b, 0.7),
        LayerKind::Edge => edge,
        LayerKind::Courtyard | LayerKind::Fab | LayerKind::Margin => faint,
        LayerKind::User => next(user, &mut users),
    };
    board.layers.iter().enumerate().map(colour).collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub step: Nm,
    /// Any place the grid goes through.
    pub origin: Point,
    pub lines: bool,
}

/// Something in progress, drawn over everything. Sizes on screen do not change with the zoom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    /// A measuring line, with a dot at each end.
    Measure(Point, Point),
    Line(Point, Point, Tone),
    Dot(Point, Tone),
    Ring(Point, Nm, Tone),
    /// The box that selects. Dashed means it takes whatever it touches.
    Box {
        area: Rect,
        touching: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Ink,
    Gold,
    Error,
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
    pub strengths: Strengths,
    pub theme: Arc<Theme>,
    pub grid: Option<Grid>,
    /// Net names on tracks and pads, and pad numbers, once there is room for them.
    pub names: bool,
    pub part_names: bool,
    /// The lit nets, from [`Scene::light`](crate::Scene::light).
    pub light: Option<Arc<Light>>,
    /// Results over the copper, from [`Scene::paint`](crate::Scene::paint). While there are any, no net is lit.
    pub painting: Option<Arc<Painting>>,
    pub selected: Arc<Vec<Item>>,
    pub hovered: Option<Item>,
    /// Pairs of places that still have to be joined.
    pub ratsnest: Arc<Vec<(Point, Point)>>,
    pub marks: Vec<Mark>,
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
            strengths: Strengths::default(),
            theme: Arc::new(Theme::dark(board)),
            grid: None,
            names: true,
            part_names: true,
            light: None,
            painting: None,
            selected: Arc::default(),
            hovered: None,
            ratsnest: Arc::default(),
            marks: vec![],
            time: None,
        }
    }

    pub fn shows(&self, board: &Board, l: LayerId) -> bool {
        self.level(board, l).0 > 0.0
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
        // Printing and mask go with the outer copper they lie on.
        let partner = !copper
            && layer(self.active).is_some_and(|a| a.side == this.side && matches!(a.kind, LayerKind::Copper(_)));
        match self.mode {
            LayerMode::Only if l == self.active => (1.0, (self.strengths.areas * 1.6).min(1.0)),
            LayerMode::Only => (0.0, 0.0),
            _ if l == self.active || partner => (1.0, self.strengths.areas),
            LayerMode::All => (0.8, self.strengths.areas * 0.3),
            LayerMode::Dim(to) => (to, 0.0),
        }
    }

    /// How strongly rings show when they are not on the active layer.
    pub(crate) fn others(&self) -> f32 {
        match self.mode {
            LayerMode::All => 0.8,
            LayerMode::Dim(to) => to,
            LayerMode::Only => 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixels_and_places_agree_both_ways() {
        let size = [3456, 2234];
        for flipped in [false, true] {
            let mut c = Camera::fit(
                Rect::around([Point::mm(100.0, 50.0), Point::mm(200.0, 90.0)]),
                size,
                20.0,
                flipped,
            );
            let p = Point::mm(123.456789, 77.0);
            let before = c.to_pixel(p, size);
            assert!(c.to_board(before, size).distance(p) < 2.0);
            c.zoom(before, size, 1000.0);
            let after = c.to_pixel(p, size);
            assert!((before[0] - after[0]).abs() < 1.0 && (before[1] - after[1]).abs() < 1.0);
            c.pan([10.0, -5.0]);
            let moved = c.to_pixel(p, size);
            assert!((moved[0] - after[0] - 10.0).abs() < 1e-3 && (moved[1] - after[1] + 5.0).abs() < 1e-3);
        }
    }
}
