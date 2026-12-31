//! The board as a flat drawing.
//!
//! - `look`: what is drawn, and what is lit; `colours`: in which colours
//! - `shown`: what of the board is on the graphics card, and what has changed since
//! - `showing`: opening a board, bringing things into view and turning it over
//! - `gap_note`: the words beside a gap that is wrong, or that holds a track
//! - `filming`: the board being made, drawn in place of the board
//! - `pointer`: what a click, a box or the pointer means here
//! - `alone`: a part by itself, for the part browser
//! - `edited`: a footprint in the footprint editor

mod alone;
mod colours;
mod edited;
mod filming;
mod gap_note;
mod look;
pub(crate) mod pointer;
mod showing;
pub(crate) mod shown;
#[cfg(test)]
mod tests;

use std::{cell::RefCell, collections::BTreeSet, rc::Rc, sync::Arc};

use ecad_canvas::{Canvas, Draw, FORMAT, Fade, Frame, wgpu};
use ecad_edit::Change;
use ecad_model::{LayerId, LayerSet, NetId, Point, Rect};
use ecad_render::{
    Camera, Fault, Flags, GpuScene, Grid, Item, LayerMode, Laying, Light, Mark, NetColours, Painting, Ratsnest,
    Renderer, Rest, Scene, Shade, Strengths, Theme, View, three,
};
use gpui::{App, AppContext, Entity};

pub(crate) use edited::EditedLook;

use crate::drawings::{
    board::shown::{Moment, Shown},
    card::{Card, Loaded, clear},
    eye::Eye,
    film::{BoardReel, Film},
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
    pub exact: bool,
    pub front: f32,
    pub rest: Rest,
    pub theme: Arc<Theme>,
    pub net_colours: Option<NetColours>,
    pub grid: Option<Grid>,
    pub names: bool,
    pub part_names: bool,
    pub unnamed: Arc<BTreeSet<Arc<str>>>,
    pub flipped: bool,
    pub selected: Arc<Vec<Item>>,
    pub hovered: Option<Item>,
    pub traced: Vec<NetId>,
    /// The version of the board whose numbers those two are.
    pub version: u64,
    pub ratsnest: Arc<Ratsnest>,
    /// The user wants to see what is still to route.
    pub shows_ratsnest: bool,
    pub flags: Arc<Flags>,
    /// With the numbers of that version too.
    pub faults: Arc<Vec<Fault>>,
    /// How far the ends of connections on what is carried are from where they were worked out.
    pub pulled: Point,
    pub marks: Vec<Mark>,
    /// Copper that is not on the board yet.
    pub laying: Option<Arc<Laying>>,
    /// What was laid last, and the version of the board that has it. It is drawn until that is on show.
    pub landed: Option<(u64, Arc<Laying>)>,
    /// The room that things ask the tracks on their way to leave.
    pub shading: Option<Shade>,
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
    pub(crate) fn prepare(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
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

/// Something worked out for a scene. It means nothing on another one.
pub(crate) struct Of<T> {
    pub scene: Arc<Scene>,
    pub what: Arc<T>,
}

impl<T> Of<T> {
    fn on(&self, shown: &Shown) -> Option<Arc<T>> {
        shown.is_of(&self.scene).then(|| self.what.clone())
    }
}

impl<T> Clone for Of<T> {
    fn clone(&self) -> Self {
        Self {
            scene: self.scene.clone(),
            what: self.what.clone(),
        }
    }
}

/// Draws the board on a canvas.
pub(crate) struct BoardDraw {
    shown: Shown,
    look: BoardLook,
    /// What it changes to once the board has turned half way over.
    coming: Option<BoardLook>,
    light: Option<Of<Light>>,
    /// Results over the copper, while they are looked at.
    pub painting: Option<Of<Painting>>,
    pub eye: Eye,
    /// The board being made, while that is shown in place of the board.
    pub film: Film<BoardReel>,
    /// Where the last picture was drawn from.
    seen_from: Option<Camera>,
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
            exact: false,
            front: 1.0,
            rest: Rest::default(),
            theme: Arc::new(Theme::dark(&scene.board)),
            net_colours: None,
            grid: None,
            names: true,
            part_names: true,
            unnamed: Arc::default(),
            flipped: false,
            selected: Arc::default(),
            hovered: None,
            traced: vec![],
            version: 0,
            ratsnest: Arc::default(),
            shows_ratsnest: false,
            flags: Arc::default(),
            faults: Arc::default(),
            pulled: Point::ZERO,
            marks: vec![],
            laying: None,
            landed: None,
            shading: None,
            still: false,
        };
        Self {
            shown: Shown::new(scene, 0),
            look,
            coming: None,
            light: None,
            painting: None,
            eye,
            film: Film::default(),
            seen_from: None,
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

    /// Goes over to another state of the board, with what is carried so far from its place.
    pub(crate) fn go_to(&mut self, moment: Moment, moved: Point) {
        self.shown.go_to(moment, moved);
    }

    /// Notes a change that is not on show yet.
    pub(crate) fn changed(&mut self, change: Change) {
        self.shown.changed(change);
    }

    /// Moves what is carried.
    pub(crate) fn carry(&mut self, by: Point) {
        self.shown.carry(by);
    }

    fn view(&self) -> View {
        let look = &self.look;
        let (patch, moved) = self.shown.patch();
        View {
            camera: self.eye.camera(),
            width: self.eye.width(),
            pixel_ratio: self.eye.ratio() as f32,
            visible: look.visible,
            active: look.active,
            mode: look.mode,
            strengths: look.strengths,
            exact: look.exact,
            front: look.front,
            rest: look.rest,
            theme: look.theme.clone(),
            net_colours: look.net_colours.clone(),
            grid: look.grid,
            names: look.names,
            part_names: look.part_names,
            unnamed: look.unnamed.clone(),
            light: self.light.as_ref().and_then(|l| l.on(&self.shown)),
            painting: self.painting.as_ref().and_then(|p| p.on(&self.shown)),
            patch,
            moved,
            selected: look.selected.clone(),
            hovered: look.hovered,
            traced: look.traced.clone(),
            ratsnest: look.ratsnest.clone(),
            flags: look.flags.clone(),
            faults: match self.shown.version() == Some(look.version) {
                true => look.faults.clone(),
                false => Arc::default(),
            },
            pulled: look.pulled,
            marks: look.marks.clone(),
            laying: self.laying(),
            shading: self.shading(),
            time: self.eye.time(),
        }
    }

    /// Copper that is being laid or has just been. Things in its way have the numbers of one version of the board.
    fn laying(&self) -> Option<Arc<Laying>> {
        let look = &self.look;
        let drawn = self.shown.version();
        let Some(laying) = &look.laying else {
            let is_missing = |version: u64| drawn.is_some_and(|drawn| drawn < version);
            return look.landed.as_ref().filter(|l| is_missing(l.0)).map(|l| l.1.clone());
        };
        if drawn == Some(look.version) || (laying.in_the_way.is_empty() && laying.held_by.is_none()) {
            return Some(laying.clone());
        }
        Some(Arc::new(Laying {
            in_the_way: vec![],
            held_by: None,
            ..(**laying).clone()
        }))
    }

    /// How far it shows is in interface pixels until here.
    fn shading(&self) -> Option<Shade> {
        let mut shading = self.look.shading.clone()?;
        if let Some((_, reach)) = &mut shading.near {
            *reach *= self.eye.ratio() as f32;
        }
        Some(shading)
    }

    /// The copper at a place, the likeliest first.
    pub(crate) fn copper_at(&self, at: Point) -> Vec<Item> {
        let is_copper = |item: &Item| {
            matches!(
                item,
                Item::Pad(..) | Item::Track(_) | Item::Via(_) | Item::Zone(_) | Item::PartZone(..)
            )
        };
        self.pick(at).into_iter().filter(is_copper).collect()
    }

    /// How far from something a click may be, on the board.
    pub(crate) fn near(&self) -> f64 {
        self.eye.near() / self.eye.camera().scale
    }

    fn pick(&self, at: Point) -> Vec<Item> {
        if !self.film.is_empty() {
            return vec![];
        }
        let (view, near) = (self.view(), self.eye.near());
        self.shown.find(
            |scene| scene.pick(&view, at, near),
            |scene, patch, now| patch.pick(scene, now, &view, at, near),
        )
    }

    fn pick_box(&self, area: Rect, touching: bool) -> Vec<Item> {
        if !self.film.is_empty() {
            return vec![];
        }
        let view = self.view();
        self.shown.find(
            |scene| scene.pick_box(&view, area, touching),
            |scene, patch, now| patch.pick_box(scene, now, &view, area, touching),
        )
    }
}

impl Draw for BoardDraw {
    fn prepare(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        self.renderer = Some(Renderer::new(device, queue, FORMAT));
        self.loaded.borrow_mut().prepare(device, queue);
        self.shown.forget_card();
    }

    fn draw(&mut self, frame: &mut Frame) -> bool {
        let size = [frame.width, frame.height];
        let flying = self.next(size, frame.scale.into());
        let filming = self.film_goes_on(frame);
        let waiting = filming || self.shown.settle(frame, &self.loaded);
        // Copper areas flood in softly.
        if self.film.hand_over(!waiting && self.shown.is_whole()) || self.film.has_arrived() {
            frame.fade = Fade::Begin;
        }
        let from = Some(self.eye.camera());
        if self.look.still || std::mem::replace(&mut self.seen_from, from) != from {
            frame.fade = Fade::End;
        }
        let mut view = self.view();
        (view.selected, view.hovered) = self.shown.mark(self.look.version, (view.selected, view.hovered));
        let mut scene = self.shown.scene();
        if let Some(reel) = self.film.reel() {
            (view, scene) = (self.view_of(reel), Some(reel.scene()));
        }
        let (Some(renderer), Some(scene)) = (&mut self.renderer, scene) else {
            clear(frame, view.theme.ground);
            return waiting;
        };
        let busy = renderer.draw(
            frame.device,
            frame.queue,
            frame.encoder,
            frame.target,
            size,
            &scene,
            &view,
        );
        busy || flying || waiting
    }
}

pub(crate) fn canvas(scene: Arc<Scene>, loaded: SharedBoardOnCard, cx: &mut App) -> Entity<Canvas<BoardDraw>> {
    cx.new(|_| Canvas::new(BoardDraw::new(scene, loaded)))
}
