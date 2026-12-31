//! What a 3D picture shows. Changing any of it is cheap.

use std::sync::Arc;

use ecad_model::*;

use crate::{
    board::{Item, LayerMode, Light, Painting, Theme},
    colour::Colour,
    three::{camera::Camera, scene::Scene, veil::Veils},
};

/// Which way the board is cut through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// From the front to the back, at one x.
    X,
    /// From left to right, at one y.
    Y,
}

/// The half nearer to the viewer is taken away, so that the cut always faces them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cut {
    pub axis: Axis,
    /// Where on the board.
    pub at: Nm,
}

/// How finely everything is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Quality {
    #[default]
    High,
    /// A quarter of the pixels and coarser parts, for graphics built into a processor.
    Low,
}

/// What to show, and how.
#[derive(Clone, Debug)]
pub struct View {
    pub camera: Camera,
    /// Real pixels for each one the user counts in, for outlines and the smallest text.
    pub pixel_ratio: f32,
    /// Without its mask layer the board is bare, and without its copper only laminate.
    pub visible: LayerSet,
    pub active: LayerId,
    /// `Only` shows the active layer alone. The others show the board as it is made.
    pub mode: LayerMode,
    pub theme: Arc<Theme>,
    /// In place of the mask's colour from the stack.
    pub mask: Option<Colour>,
    /// Solder paste on the pads.
    pub paste: bool,
    /// How solid parts are: 0 hides them, and anything below 1 lets the board show through.
    pub parts: f32,
    /// Parts that are marked not to be placed, see-through. Otherwise their pads are bare, as on the finished board.
    pub not_placed: bool,
    /// Plain blocks for parts whose model is not there.
    pub blocks: bool,
    /// How far each copper layer is pulled from the next, in nanometres.
    pub spread: f64,
    pub cut: Option<Cut>,
    /// The lit nets, from [`Scene::light`](crate::Scene::light) of the 2D scene.
    pub light: Option<Arc<Light>>,
    /// Results over the copper or the board, from [`Scene::paint`](crate::Scene::paint) of the 2D scene. While there
    /// are any, no net is lit.
    pub painting: Option<Arc<Painting>>,
    /// A field over the board, and which way something radiates.
    pub veils: Option<Arc<Veils>>,
    pub selected: Arc<Vec<Item>>,
    pub hovered: Option<Item>,
    pub quality: Quality,
    /// How much the picture covers what is in the target already, so that it can take over from the 2D one softly.
    pub fade: f32,
    /// Seconds on any clock, for movement. `None` shows how everything ends up, as reduced motion wants.
    pub time: Option<f64>,
}

impl View {
    /// The board as it is made, with its parts, in the dark theme.
    pub fn new(scene: &Scene, camera: Camera) -> Self {
        let board = &scene.flat.board;
        let made = |l: &Layer| {
            matches!(
                l.kind,
                LayerKind::Copper(_) | LayerKind::Silk | LayerKind::Mask | LayerKind::Paste | LayerKind::Edge
            )
        };
        let layers = board.layers.iter().take(128).enumerate();
        Self {
            camera,
            pixel_ratio: 1.0,
            visible: layers.filter(|(_, l)| made(l)).map(|(i, _)| LayerId(i as u8)).collect(),
            active: board.copper().next().unwrap_or(LayerId(0)),
            mode: LayerMode::All,
            theme: Arc::new(Theme::dark(board)),
            mask: None,
            paste: false,
            parts: 1.0,
            not_placed: false,
            blocks: false,
            spread: 0.0,
            cut: None,
            light: None,
            painting: None,
            veils: None,
            selected: Arc::default(),
            hovered: None,
            quality: Quality::High,
            fade: 1.0,
            time: None,
        }
    }

    /// Which way of the cut is taken away: the way along its axis, as a sign.
    pub(super) fn cut_side(&self) -> Option<(Axis, f64)> {
        self.cut.map(|c| (c.axis, self.camera.nearer(c.axis)))
    }
}
