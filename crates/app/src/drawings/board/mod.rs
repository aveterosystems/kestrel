//! The board as a flat drawing.
//!
//! - `look`: what is drawn, in which colours, and what is lit
//! - `showing`: opening a board, bringing things into view and turning it over
//! - `pointer`: what a click, a box or the pointer means here

mod look;
pub(crate) mod pointer;
mod showing;
#[cfg(test)]
mod tests;

use std::{cell::RefCell, rc::Rc, sync::Arc};

use ecad_canvas::{Canvas, Draw, FORMAT, Frame, wgpu};
use ecad_model::{LayerId, LayerSet, Point};
use ecad_render::{
    Flags, GpuScene, Grid, Item, LayerMode, Light, Mark, Painting, Ratsnest, Renderer, Scene, Strengths, Theme, View,
    three,
};
use gpui::{App, AppContext, Entity};

use crate::drawings::{
    card::{Card, Loaded, clear},
    eye::Eye,
};

/// The most interface pixels a millimetre takes when something is brought into view.
pub(crate) const CLOSE: f64 = 60.;

/// Everything on show that does not move by itself.
#[derive(Clone, PartialEq)]
struct BoardLook {
    pub visible: LayerSet,
    pub active: LayerId,
    pub mode: LayerMode,
    pub strengths: Strengths,
    pub theme: Arc<Theme>,
    pub grid: Option<Grid>,
    pub names: bool,
    pub part_names: bool,
    pub flipped: bool,
    pub selected: Arc<Vec<Item>>,
    pub hovered: Option<Item>,
    pub ratsnest: Arc<Ratsnest>,
    pub flags: Arc<Flags>,
    pub marks: Vec<Mark>,
    /// Reduced motion: everything is where it ends up at once.
    pub still: bool,
}

/// What the 2D and 3D drawings of the board share on the graphics card.
#[derive(Default)]
pub(crate) struct BoardOnCard {
    scene: Loaded<Scene, Arc<GpuScene>>,
    /// Draws in 3D. The system can take seconds over it the first time ever, so it is begun before anyone asks.
    pub solid: Option<(wgpu::Device, Card<three::Renderer>)>,
}

impl BoardOnCard {
    pub(super) fn prepare(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        if self.solid.as_ref().is_none_or(|s| s.0 != *device) {
            let (d, q) = (device.clone(), queue.clone());
            let made = Card::make(move || Ok(three::Renderer::new(&d, &q, FORMAT)));
            self.solid = Some((device.clone(), made));
        }
    }

    /// The board's scene on the graphics card, or on its way there.
    pub(crate) fn scene(&mut self, frame: &Frame, scene: &Arc<Scene>) -> &mut Card<Arc<GpuScene>> {
        let queue = frame.queue.clone();
        self.scene.get(frame.device, scene, move |device, scene| {
            let made = GpuScene::new(device, &queue, scene);
            made.map(Arc::new).map_err(|e| e.to_string())
        })
    }

    /// Why the board cannot be drawn, if it cannot.
    pub(crate) fn failed(&self) -> Option<&str> {
        self.scene.failed()
    }
}

pub(crate) type SharedBoardOnCard = Rc<RefCell<BoardOnCard>>;

/// Draws the board on a canvas.
pub(crate) struct BoardDraw {
    scene: Arc<Scene>,
    look: BoardLook,
    /// What it changes to once the board has turned half way over.
    coming: Option<BoardLook>,
    light: Option<Arc<Light>>,
    /// Results over the copper, while they are looked at.
    pub painting: Option<Arc<Painting>>,
    pub eye: Eye,
    renderer: Option<Renderer>,
    loaded: SharedBoardOnCard,
}

impl BoardDraw {
    pub(crate) fn new(scene: Arc<Scene>, loaded: SharedBoardOnCard) -> Self {
        let eye = Eye::new(scene.outline);
        let look = BoardLook {
            visible: LayerSet::default(),
            active: LayerId(0),
            mode: LayerMode::All,
            strengths: Strengths::default(),
            theme: Arc::new(Theme::dark(&scene.board)),
            grid: None,
            names: true,
            part_names: true,
            flipped: false,
            selected: Arc::default(),
            hovered: None,
            ratsnest: Arc::default(),
            flags: Arc::default(),
            marks: vec![],
            still: false,
        };
        Self {
            scene,
            look,
            coming: None,
            light: None,
            painting: None,
            eye,
            renderer: None,
            loaded,
        }
    }

    fn look_at(&mut self, look: BoardLook) {
        self.eye.still = look.still;
        let turns = look.flipped != self.eye.camera().flipped;
        if turns && (self.coming.is_some() || self.eye.turn_over()) {
            self.coming = Some(look);
        } else {
            self.eye.flip(look.flipped);
            (self.look, self.coming) = (look, None);
        }
    }

    /// Moves on to the next picture. True while anything is still on its way.
    fn next(&mut self, size: [u32; 2], ratio: f64) -> bool {
        let moving = self.eye.next(size, ratio);
        if self.eye.turned().is_none_or(|k| k >= 0.5)
            && let Some(look) = self.coming.take()
        {
            self.eye.flip(look.flipped);
            self.look = look;
        }
        moving
    }

    fn view(&self) -> View {
        let look = &self.look;
        View {
            camera: self.eye.camera(),
            width: self.eye.width(),
            pixel_ratio: self.eye.ratio() as f32,
            visible: look.visible,
            active: look.active,
            mode: look.mode,
            strengths: look.strengths,
            theme: look.theme.clone(),
            grid: look.grid,
            names: look.names,
            part_names: look.part_names,
            light: self.light.clone(),
            painting: self.painting.clone(),
            selected: look.selected.clone(),
            hovered: look.hovered,
            ratsnest: look.ratsnest.clone(),
            flags: look.flags.clone(),
            marks: look.marks.clone(),
            time: self.eye.time(),
        }
    }

    fn pick(&self, at: Point) -> Vec<Item> {
        self.scene.pick(&self.view(), at, self.eye.near())
    }
}

impl Draw for BoardDraw {
    fn prepare(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        self.renderer = Some(Renderer::new(device, queue, FORMAT));
        self.loaded.borrow_mut().prepare(device, queue);
    }

    fn draw(&mut self, frame: &mut Frame) -> bool {
        let size = [frame.width, frame.height];
        let flying = self.next(size, frame.scale.into());
        let view = self.view();
        let Some(renderer) = &mut self.renderer else {
            return false;
        };
        let mut loaded = self.loaded.borrow_mut();
        let scene = match loaded.scene(frame, &self.scene) {
            Card::Here(scene) => scene,
            other => {
                clear(frame, view.theme.ground);
                return matches!(other, Card::Waiting(_));
            }
        };
        let busy = renderer.draw(
            frame.device,
            frame.queue,
            frame.encoder,
            frame.target,
            size,
            scene,
            &view,
        );
        busy || flying
    }
}

pub(crate) fn canvas(scene: Arc<Scene>, loaded: SharedBoardOnCard, cx: &mut App) -> Entity<Canvas<BoardDraw>> {
    cx.new(|_| Canvas::new(BoardDraw::new(scene, loaded)))
}
