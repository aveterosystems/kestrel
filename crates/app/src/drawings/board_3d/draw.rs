//! Drawing the board and its parts on the graphics card.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use ecad_canvas::{Canvas, Draw, Frame, wgpu};
use ecad_model::{LayerId, LayerSet, Nm, Point};
use ecad_render::{
    Camera as Flat2, Item, LayerMode, Light, Scene, Theme,
    three::{Camera, Cut, GpuScene, Library, Quality, Scene as Scene3, View as View3},
};
use gpui::{App, AppContext, Entity};

use crate::drawings::{
    board::SharedBoardOnCard,
    board_3d::eye::{Eye3d, corner},
    card::{Card, Loaded, clear},
    eye::{NEAR, NOTCH},
};

/// How long it takes to tilt up from the flat drawing and to lie down again, to turn to a named side, and to show or
/// hide over the flat drawing, in seconds.
pub(super) const ENTER: f64 = 0.62;
const LEAVE: f64 = 0.42;
pub(super) const LOOK: f64 = 0.46;
const FADE: f64 = 0.18;

/// How far the layers go apart from top to bottom, as a share of the longer side of the board.
const APART: f64 = 0.75;

/// A picture that takes the graphics card longer than this, in milliseconds, is drawn in less detail from then on.
const SLOW: u128 = 24;

/// Draws the board in 3D on a canvas.
pub struct Board3dDraw {
    pub(super) scene: Arc<Scene>,
    pub(super) library: Library,
    pub(super) look: Look3d,
    pub light: Option<Arc<Light>>,
    pub eye: Eye3d,
    pub(super) stage: Stage,
    pub(super) shared: SharedBoardOnCard,
    pub(super) loaded: Loaded<Scene, Made>,
    /// Pictures in a row that took too long.
    pub(super) slow: u32,
}

/// Everything on show that does not move by itself.
#[derive(Clone, PartialEq)]
pub(super) struct Look3d {
    pub(super) visible: LayerSet,
    pub(super) active: LayerId,
    pub(super) mode: LayerMode,
    pub(super) theme: Arc<Theme>,
    pub(super) mask: Option<ecad_render::Colour>,
    pub(super) paste: bool,
    pub(super) parts: bool,
    /// Without the board's material its layers show through each other.
    pub(super) body: bool,
    /// How far the layers are apart, from 0 to 1.
    pub(super) spread: f64,
    pub(super) cut: Option<Cut>,
    pub(super) selected: Arc<Vec<Item>>,
    pub(super) hovered: Option<Item>,
    /// Reduced motion: everything is where it ends up at once.
    pub(super) still: bool,
}

/// Whether the board in 3D is there, over the flat one.
#[derive(Clone, Copy)]
pub(super) enum Stage {
    Hidden,
    /// Asked for, and waiting for the graphics card. It starts from over the flat drawing if that is given.
    Coming(Option<Flat2>),
    Here(Instant),
    /// On its way back to the flat drawing.
    Going,
    Gone(Instant),
}

/// What is on the graphics card for a board in 3D.
pub(crate) struct Made {
    pub(super) solid: GpuScene,
    /// All its models are there or have failed.
    whole: bool,
    /// How many models could not be shown.
    missing: usize,
}

impl Board3dDraw {
    pub fn new(scene: Arc<Scene>, library: Library, shared: SharedBoardOnCard) -> Self {
        Self {
            eye: Eye3d::new(scene.outline),
            look: Look3d {
                visible: LayerSet::default(),
                active: LayerId(0),
                mode: LayerMode::All,
                theme: Arc::new(Theme::dark(&scene.board)),
                mask: None,
                paste: false,
                parts: true,
                body: true,
                spread: 0.,
                cut: None,
                selected: Arc::default(),
                hovered: None,
                still: false,
            },
            scene,
            library,
            light: None,
            stage: Stage::Hidden,
            shared,
            loaded: Loaded::default(),
            slow: 0,
        }
    }

    /// Comes in, tilting up from the flat drawing if there is one.
    pub(super) fn enter(&mut self, from: Option<Flat2>) {
        if let (Stage::Going, Some(flat)) = (self.stage, from) {
            self.stage = Stage::Here(
                Instant::now()
                    .checked_sub(Duration::from_secs(1))
                    .unwrap_or(self.eye.drawn),
            );
            self.eye.look(corner(flat.flipped), ENTER);
        } else {
            self.stage = Stage::Coming(from);
        }
    }

    /// Lies down over the flat drawing, or only fades away without one.
    pub(super) fn leave(&mut self, to: Option<Flat2>) {
        self.stage = match (self.stage, to) {
            (Stage::Hidden | Stage::Coming(_), _) => Stage::Hidden,
            _ if self.look.still => Stage::Hidden,
            (_, None) => Stage::Gone(Instant::now()),
            (_, Some(flat)) => {
                let z = self.eye.faces[usize::from(flat.flipped)];
                self.eye.fitted = false;
                self.eye.fly(Camera::over(&flat, z, self.eye.goal().lens), LEAVE, true);
                Stage::Going
            }
        };
    }

    /// How much of it shows over what is under it, from 0 to 1.
    pub fn opacity(&self) -> f32 {
        let part = |t: &Instant| match self.look.still {
            true => 1.,
            false => (t.elapsed().as_secs_f64() / FADE).min(1.) as f32,
        };
        match &self.stage {
            Stage::Hidden | Stage::Coming(_) => 0.,
            Stage::Here(t) => part(t),
            Stage::Going => 1.,
            Stage::Gone(t) => 1. - part(t),
        }
    }

    pub fn failed(&self) -> Option<&str> {
        self.loaded.failed()
    }

    /// How many parts' models could not be shown.
    pub fn missing(&self) -> usize {
        self.loaded.here().map_or(0, |m| m.missing)
    }

    pub(super) fn view(&self) -> View3 {
        let look = &self.look;
        let mut view = View3 {
            pixel_ratio: self.eye.ratio as f32,
            visible: look.visible,
            active: look.active,
            mode: look.mode,
            theme: look.theme.clone(),
            mask: look.mask,
            paste: look.paste,
            parts: f32::from(u8::from(look.parts)),
            // Until then they would only flash by.
            blocks: self.loaded.here().is_some_and(|m| m.whole),
            spread: self.spread(),
            cut: look.cut,
            light: self.light.clone(),
            selected: look.selected.clone(),
            hovered: look.hovered,
            quality: if self.slow >= 10 { Quality::Low } else { Quality::High },
            time: (!look.still).then_some(self.eye.clock),
            fade: 1.,
            camera: self.eye.camera,
        };
        if !look.body {
            // Any distance at all makes the layers show through each other.
            view.spread = view.spread.max(1.);
        }
        view
    }

    /// How far each layer is from the next, in nanometres.
    pub(super) fn spread(&self) -> f64 {
        let r = self.scene.outline;
        let long = (r.max.x - r.min.x).max(r.max.y - r.min.y).max(0) as f64;
        let gaps = self.scene.board.copper().count().saturating_sub(1);
        if gaps == 0 {
            0.
        } else {
            self.look.spread * APART * long / gaps as f64
        }
    }

    pub(super) fn look_at(&mut self, look: Look3d) {
        self.eye.still = look.still;
        let apart = look.spread != self.look.spread;
        self.look = look;
        if apart {
            let gaps = self.scene.board.copper().count().saturating_sub(1) as f64;
            self.eye.reach = self.spread() * gaps / 2.;
            if self.eye.fitted && self.eye.size[0] > 0 {
                (self.eye.camera, self.eye.flight) = (self.eye.whole(self.eye.goal()), None);
            }
        }
    }

    /// What is under a pointer, counted in interface pixels from the canvas's corner, and where on the board that is.
    pub fn hit(&self, at: [f64; 2]) -> Option<(Option<Item>, Point)> {
        let hit = self.touch(at)?;
        Some((hit.item, Point::new(hit.at[0] as Nm, hit.at[1] as Nm)))
    }

    fn touch(&self, at: [f64; 2]) -> Option<ecad_render::three::Hit> {
        let eye = &self.eye;
        let at = at.map(|v| v * eye.ratio);
        let made = self.loaded.here()?;
        made.solid.pick(&self.view(), at, eye.size, NEAR * eye.ratio)
    }

    /// The place in space to zoom about or turn round: what is under the pointer, or else the height of the board.
    fn anchor(&self, at: [f64; 2]) -> [f64; 3] {
        let eye = &self.eye;
        let on = || eye.camera.on(at.map(|v| v * eye.ratio), eye.size, eye.face());
        // Near the horizon that is far away, where nobody means to go.
        let near = |p: &[f64; 3]| {
            (0..2).all(|i| {
                let room = eye.volume.max[i] - eye.volume.min[i];
                (eye.volume.min[i] - room..eye.volume.max[i] + room).contains(&p[i])
            })
        };
        self.touch(at)
            .map(|h| h.at)
            .or_else(|| on().filter(near))
            .unwrap_or(eye.camera.centre)
    }

    /// Takes hold of the board where the pointer is.
    pub fn grab(&mut self, at: [f64; 2]) {
        self.eye.flight = None;
        self.eye.pivot = self.anchor(at);
    }

    pub fn zoom_at(&mut self, at: [f64; 2], factor: f64, step: bool) {
        let anchor = self.anchor(at);
        self.eye.fitted = false;
        if step {
            let mut to = self.eye.goal();
            to.zoom(anchor, factor);
            self.eye.fly(to, NOTCH, false);
        } else {
            self.eye.flight = None;
            self.eye.camera.zoom(anchor, factor);
        }
    }

    /// Begins to show it once the graphics card has it.
    pub(super) fn arrive(&mut self, from: Option<Flat2>) {
        self.stage = Stage::Here(Instant::now());
        let lens = self.eye.goal().lens;
        let flipped = from.is_some_and(|f| f.flipped);
        let to = corner(flipped);
        self.eye.flight = None;
        match from {
            Some(flat) => {
                self.eye.camera = Camera::over(&flat, self.eye.faces[usize::from(flipped)], lens);
                self.eye.look(to, ENTER);
            }
            None => {
                self.eye.camera.look(to[0], to[1], self.eye.camera.centre);
                self.eye.fitted = true;
                self.eye.camera = self.eye.whole(self.eye.camera);
            }
        }
    }
}

impl Draw for Board3dDraw {
    fn prepare(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        self.shared.borrow_mut().prepare(device, queue);
    }

    fn draw(&mut self, frame: &mut Frame) -> bool {
        let size = [frame.width, frame.height];
        clear(frame, [0.; 4]);
        if frame.took.as_millis() > SLOW {
            self.slow += 1;
        } else if self.slow < 10 {
            self.slow = 0;
        }
        let shared = self.shared.clone();
        let mut shared = shared.borrow_mut();
        let flat = match shared.scene(frame, &self.scene) {
            Card::Here(flat) => flat.clone(),
            other => return matches!(other, Card::Waiting(_)),
        };
        let library = self.library.clone();
        let card = self.loaded.get(frame.device, &self.scene, move |device, scene| {
            let mut solid = GpuScene::new(device, Arc::new(Scene3::build(scene)), flat);
            solid.load(device, library, || {});
            Ok(Made {
                solid,
                whole: false,
                missing: 0,
            })
        });
        let made = match card {
            Card::Here(made) => made,
            other => return matches!(other, Card::Waiting(_)),
        };
        let Some((_, renderer)) = &mut shared.solid else {
            return false;
        };
        renderer.poll();
        let Card::Here(renderer) = renderer else {
            return matches!(renderer, Card::Waiting(_));
        };
        if !made.whole {
            let progress = made.solid.progress();
            (made.whole, made.missing) = (progress.waiting == 0, progress.failed.len());
        }
        let whole = made.whole;
        (self.eye.volume, self.eye.faces) = (made.solid.scene.volume(), made.solid.scene.faces());
        if let Stage::Coming(from) = self.stage {
            (self.eye.size, self.eye.ratio) = (size, frame.scale.into());
            self.arrive(from);
        }
        let flying = self.eye.next(size, frame.scale.into());
        if !flying && matches!(self.stage, Stage::Going) {
            self.stage = Stage::Gone(Instant::now());
        }
        if matches!(self.stage, Stage::Gone(_)) && self.opacity() == 0. {
            self.stage = Stage::Hidden;
        }
        let fading = matches!(self.stage, Stage::Gone(_)) || self.opacity() < 1.;

        let view = self.view();
        let Some(made) = self.loaded.here() else {
            return false;
        };
        let busy = renderer.draw(
            frame.device,
            frame.queue,
            frame.encoder,
            frame.target,
            size,
            &made.solid,
            &view,
        );
        busy || flying || fading || !whole
    }
}

pub fn canvas_of(
    design: &crate::design::Design,
    shared: SharedBoardOnCard,
    cx: &mut App,
) -> Entity<Canvas<Board3dDraw>> {
    let draw = Board3dDraw::new(design.scene.clone(), design.library.clone(), shared);
    cx.new(|_| Canvas::new(draw))
}
