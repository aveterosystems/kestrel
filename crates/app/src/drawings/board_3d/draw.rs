//! Drawing the board and its parts on the graphics card.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use ecad_canvas::{Canvas, Draw, Fade, Frame, wgpu};
use ecad_edit::Change;
use ecad_model::{LayerId, LayerSet};
use ecad_render::{
    Camera as Flat2, Item, LayerMode, Light, Painting, Scene, Theme,
    three::{Camera, Cut, Failed, Generic, GpuScene, Library, Quality, Veils, View as View3},
};
use gpui::{App, AppContext, Entity};

use crate::drawings::{
    board::{Of, SharedBoardOnCard},
    board_3d::{
        eye::{Eye3d, corner, straight},
        follow::{Next, on_card},
        names::{Named, names_of},
    },
    card::{Card, Loaded, clear},
    eye::Held,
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
pub(crate) struct Board3dDraw {
    pub(super) scene: Arc<Scene>,
    pub(super) library: Library,
    pub(super) look: Look3d,
    pub light: Option<Of<Light>>,
    /// Results over the copper or the board.
    pub painting: Option<Of<Painting>>,
    /// A field over the board, and which way something radiates.
    pub veils: Option<Of<Veils>>,
    pub eye: Eye3d,
    /// Where the last picture was drawn from.
    seen_from: Option<Camera>,
    pub(super) stage: Stage,
    pub(super) shared: SharedBoardOnCard,
    pub(super) loaded: Loaded<Scene, Made>,
    /// What has changed since its scene was made.
    pub(super) since: Vec<Change>,
    /// The board as it is now, once that differs from what is on show.
    pub(super) next: Option<Next>,
    /// What is selected and under the pointer, by the numbers of the board on show.
    pub(super) marked: (Arc<Vec<Item>>, Option<Item>),
    /// Pictures in a row that took too long.
    pub(super) slow: u32,
    /// It shows one part by itself.
    pub(super) is_alone: bool,
}

/// Everything on show that does not move by itself.
#[derive(Clone, PartialEq)]
pub(crate) struct Look3d {
    pub(super) visible: LayerSet,
    pub(super) active: LayerId,
    pub(super) mode: LayerMode,
    pub(super) theme: Arc<Theme>,
    pub(super) mask: Option<ecad_render::Colour>,
    pub(super) paste: bool,
    pub(super) parts: bool,
    pub(super) not_placed: bool,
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

/// What stands for a part in 3D.
pub(crate) enum ModelShown {
    /// Its own model.
    Own,
    /// Kestrel's own, because its own could not be shown for these reasons.
    Generic(Box<Generic>, Vec<Failed>),
    /// A plain block, as no family fits.
    Block(Vec<Failed>),
}

/// What is on the graphics card for a board in 3D.
pub(crate) struct Made {
    pub(super) solid: GpuScene,
    /// All its models are there or have failed.
    whole: bool,
    /// How many models could not be shown.
    missing: usize,
    /// The parts that have a name, once all models are there.
    pub(super) names: Vec<Named>,
}

impl Made {
    pub(super) fn new(solid: GpuScene) -> Self {
        Self {
            solid,
            whole: false,
            missing: 0,
            names: vec![],
        }
    }

    /// Looks how far its models are. True once all are there or have failed.
    pub(super) fn poll(&mut self) -> bool {
        if !self.whole {
            let progress = self.solid.progress();
            (self.whole, self.missing) = (progress.waiting == 0, progress.failed.len());
            if self.whole {
                self.names = names_of(&self.solid);
            }
        }
        self.whole
    }

    pub(super) fn is_whole(&self) -> bool {
        self.whole
    }

    /// The board it is of.
    pub(crate) fn scene(&self) -> &Arc<Scene> {
        &self.solid.scene.flat
    }
}

impl Board3dDraw {
    pub(crate) fn new(scene: Arc<Scene>, library: Library, shared: SharedBoardOnCard) -> Self {
        Self {
            eye: Eye3d::new(scene.outline),
            seen_from: None,
            look: Look3d {
                visible: LayerSet::default(),
                active: LayerId(0),
                mode: LayerMode::All,
                theme: Arc::new(Theme::dark(&scene.board)),
                mask: None,
                paste: false,
                parts: true,
                not_placed: false,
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
            painting: None,
            veils: None,
            stage: Stage::Hidden,
            shared,
            loaded: Loaded::default(),
            since: vec![],
            next: None,
            marked: (Arc::default(), None),
            slow: 0,
            is_alone: false,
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
            self.eye.look(self.first_way(flat.flipped), ENTER);
        } else {
            self.stage = Stage::Coming(from);
        }
    }

    /// Which way it looks at first. A board is seen as in 2D, and a picture of something by itself from a corner.
    fn first_way(&self, flipped: bool) -> [f64; 2] {
        if self.is_alone {
            corner(flipped)
        } else {
            straight(flipped)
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
                self.eye.held = Held::Nothing;
                self.eye.fly(Camera::over(&flat, z, self.eye.goal().lens), LEAVE, true);
                Stage::Going
            }
        };
    }

    /// How much of it shows over what is under it, from 0 to 1.
    pub(crate) fn opacity(&self) -> f32 {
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

    pub(crate) fn failed(&self) -> Option<&str> {
        self.loaded.failed()
    }

    /// How many parts' models could not be shown.
    pub(crate) fn missing(&self) -> usize {
        self.loaded.here().map_or(0, |m| m.missing)
    }

    /// What the view shows for a part's 3D model, once all models are there or have failed. `None` for a part that
    /// names no model.
    pub(crate) fn model_shown(&self, part: usize) -> Option<ModelShown> {
        let made = self.loaded.here().filter(|m| m.whole)?;
        let then = self.part_then(part)?;
        let footprint = made.solid.scene.flat.board.footprints.get(then as usize)?;
        if footprint.models.is_empty() {
            return None;
        }
        let failed = made.solid.progress().failed.into_iter();
        let failed = failed
            .filter(|f| footprint.models.iter().any(|m| m.path == f.path))
            .collect();
        Some(match made.solid.generic(then) {
            Some(generic) => ModelShown::Generic(Box::new(generic.clone()), failed),
            None if made.solid.blocks().contains(&then) => ModelShown::Block(failed),
            None => ModelShown::Own,
        })
    }

    /// The references of the parts that plain blocks stand for, once all models are there or have failed.
    pub(crate) fn blocks(&self) -> Vec<String> {
        let Some(made) = self.loaded.here().filter(|m| m.whole) else {
            return vec![];
        };
        let parts = &made.solid.scene.flat.board.footprints;
        let named = made.solid.blocks().into_iter().filter_map(|i| parts.get(i as usize));
        named.map(|f| f.reference().to_owned()).collect()
    }

    /// How high a part stands above the board, in nanometres, once its model is there.
    pub(crate) fn height(&self, part: usize) -> Option<f64> {
        self.loaded.here()?.solid.height(self.part_then(part)?)
    }

    pub(crate) fn view(&self) -> View3 {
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
            not_placed: look.not_placed,
            // Until then they would only flash by.
            blocks: self.loaded.here().is_some_and(|m| m.whole),
            spread: self.spread(),
            cut: look.cut,
            light: self.fitting(&self.light),
            painting: self.fitting(&self.painting),
            veils: self.fitting(&self.veils),
            selected: self.marked.0.clone(),
            hovered: self.marked.1,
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

    /// What was worked out for the board on show. Nothing else fits it.
    pub(super) fn fitting<T>(&self, over: &Option<Of<T>>) -> Option<Arc<T>> {
        let over = over.as_ref().filter(|o| Arc::ptr_eq(&o.scene, &self.scene))?;
        Some(over.what.clone())
    }

    /// How far each layer is from the next, in nanometres.
    pub(crate) fn spread(&self) -> f64 {
        let r = self.scene.outline;
        let long = (r.max.x - r.min.x).max(r.max.y - r.min.y).max(0) as f64;
        let gaps = self.scene.board.copper().count().saturating_sub(1);
        if gaps == 0 {
            0.
        } else {
            self.look.spread * APART * long / gaps as f64
        }
    }

    pub(crate) fn look_at(&mut self, look: Look3d) {
        self.eye.still = look.still;
        let apart = look.spread != self.look.spread;
        self.look = look;
        self.mark();
        if apart {
            let gaps = self.scene.board.copper().count().saturating_sub(1) as f64;
            self.eye.reach = self.spread() * gaps / 2.;
            if self.eye.held == Held::All && self.eye.size[0] > 0 {
                (self.eye.camera, self.eye.flight) = (self.eye.whole(self.eye.goal()), None);
            }
        }
    }

    /// Begins to show it once the graphics card has it.
    pub(crate) fn arrive(&mut self, from: Option<Flat2>) {
        self.stage = Stage::Here(Instant::now());
        let lens = self.eye.goal().lens;
        // Without a flat drawing it shows the side that was asked for while it was out of sight.
        let flipped = from.map_or(self.eye.below(), |f| f.flipped);
        let to = self.first_way(flipped);
        self.eye.flight = None;
        match from {
            Some(flat) => {
                self.eye.camera = Camera::over(&flat, self.eye.faces[usize::from(flipped)], lens);
                self.eye.look(to, ENTER);
            }
            None => {
                self.eye.camera.look(to[0], to[1], self.eye.camera.centre);
                self.eye.held = Held::All;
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
        let waiting = self.settle(frame);
        let shared = self.shared.clone();
        let made = match on_card(&mut self.loaded, &self.scene, &self.library, &shared, frame) {
            Ok(made) => made,
            Err(waiting) => return waiting,
        };
        let mut shared = shared.borrow_mut();
        let Some((_, renderer)) = &mut shared.solid else {
            return false;
        };
        renderer.poll();
        let Card::Here(renderer) = renderer else {
            return matches!(renderer, Card::Waiting(_));
        };
        let whole = made.poll();
        (self.eye.volume, self.eye.faces) = (made.solid.scene.volume(), made.solid.scene.faces());
        if let Stage::Coming(from) = self.stage {
            (self.eye.size, self.eye.ratio) = (size, frame.scale.into());
            self.arrive(from);
        }
        if whole && self.is_alone {
            self.make_room();
        }
        let flying = self.eye.next(size, frame.scale.into());
        let from = Some(self.eye.camera);
        if std::mem::replace(&mut self.seen_from, from) != from {
            frame.fade = Fade::End;
        }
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
        busy || flying || fading || waiting || !whole
    }
}

pub(crate) fn canvas_of(
    design: &crate::design::Design,
    shared: SharedBoardOnCard,
    cx: &mut App,
) -> Entity<Canvas<Board3dDraw>> {
    let draw = Board3dDraw::new(design.scene.clone(), design.library.clone(), shared);
    cx.new(|_| Canvas::new(draw))
}
