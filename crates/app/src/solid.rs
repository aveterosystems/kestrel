//! The board in 3D: how it is looked at, what it shows, and the controls that float over it.

use std::{
    f64::consts::PI,
    sync::Arc,
    time::{Duration, Instant},
};

use ecad_canvas::{Canvas, Draw, FORMAT, Frame, wgpu};
use ecad_model::{LayerId, LayerKind, LayerSet, Nm, Point, Rect};
use ecad_render::{
    Camera as Flat2, Item, LayerMode, Light, Scene, Theme, rgb,
    three::{Axis, Camera, Cut, Face, GpuScene, LENS, Library, Quality, Scene as Scene3, View as View3, Volume},
};
use gpui::{
    AnyElement, App, AppContext, Bounds, Context, Div, Entity, Hsla, IntoElement, MouseButton, ParentElement, Path,
    PathBuilder, Pixels, Role, Styled, Window, canvas, div, point, prelude::*, px,
};

use crate::{
    board::{CLOSE, OnCard},
    drawing::{Card, FLY, Loaded, MARGIN, NEAR, NOTCH, On, Thing, clear},
    overlays::Pop,
    theme::Theme as Colours,
    widgets::{opens, quiet, slider, tip},
    workspace::{Others, View, Workspace},
};

/// How long it takes to tilt up from the flat drawing and to lie down again, to turn to a named side, and to show or
/// hide over the flat drawing, in seconds.
const ENTER: f64 = 0.62;
const LEAVE: f64 = 0.42;
const LOOK: f64 = 0.46;
const FADE: f64 = 0.18;
/// How far the layers go apart from top to bottom, as a share of the longer side of the board.
const APART: f64 = 0.75;
/// A picture that takes the graphics card longer than this, in milliseconds, is drawn in less detail from then on.
const SLOW: u128 = 24;

/// Everything on show that does not move by itself.
#[derive(Clone, PartialEq)]
struct Look {
    visible: LayerSet,
    active: LayerId,
    mode: LayerMode,
    theme: Arc<Theme>,
    mask: Option<ecad_render::Colour>,
    paste: bool,
    parts: bool,
    /// Without the board's material its layers show through each other.
    body: bool,
    /// How far the layers are apart, from 0 to 1.
    spread: f64,
    cut: Option<Cut>,
    selected: Arc<Vec<Item>>,
    hovered: Option<Item>,
    /// Reduced motion: everything is where it ends up at once.
    still: bool,
}

struct Flight {
    from: Camera,
    to: Camera,
    at: Instant,
    time: f64,
    /// Starts slowly as well as ending slowly.
    soft: bool,
}

/// Where the board is looked at from.
pub struct Eye {
    camera: Camera,
    flight: Option<Flight>,
    /// The board, and the heights of its two faces.
    volume: Volume,
    faces: [f64; 2],
    /// How far the board reaches up and down past that with its layers apart, in nanometres.
    reach: f64,
    /// All of it is in view, and stays so until the user moves it.
    fitted: bool,
    /// What it turns about while it is dragged.
    pivot: [f64; 3],
    size: [u32; 2],
    /// Device pixels per interface pixel.
    ratio: f64,
    still: bool,
    /// Runs only while something moves, so that a change after a quiet minute still fades in.
    clock: f64,
    drawn: Instant,
}

impl Eye {
    fn new(outline: Rect) -> Self {
        let [a, b] = [outline.min, outline.max].map(|p| [p.x as f64, p.y as f64, 0.]);
        let volume = Volume { min: a, max: b };
        Self {
            camera: Camera::fit(&volume, Face::Corner, [1000, 1000], MARGIN, LENS),
            flight: None,
            volume,
            faces: [0.; 2],
            reach: 0.,
            fitted: true,
            pivot: [0.; 3],
            size: [0; 2],
            ratio: 1.,
            still: false,
            clock: 0.,
            drawn: Instant::now(),
        }
    }

    pub fn goal(&self) -> Camera {
        self.flight.as_ref().map_or(self.camera, |f| f.to)
    }

    /// Whether it looks, or is about to look, at the bottom of the board.
    pub fn below(&self) -> bool {
        self.goal().angles()[1] > PI / 2. + 1e-6
    }

    fn face(&self) -> f64 {
        self.faces[usize::from(self.below())]
    }

    /// Takes a canvas's size and moves on to the next picture. True while the view is on its way somewhere, and once
    /// more when it is there, for what floats over the drawing.
    fn next(&mut self, size: [u32; 2], ratio: f64) -> bool {
        if self.ratio != ratio {
            let by = ratio / self.ratio;
            self.camera.scale *= by;
            if let Some(f) = &mut self.flight {
                f.from.scale *= by;
                f.to.scale *= by;
            }
            self.ratio = ratio;
        }
        if self.size != size {
            self.size = size;
            if self.fitted {
                let to = self.whole(self.goal());
                match &mut self.flight {
                    Some(f) => f.to = to,
                    None => self.camera = to,
                }
            }
        }
        self.clock += self.drawn.elapsed().as_secs_f64().min(1. / 30.);
        self.drawn = Instant::now();
        let Some(f) = &self.flight else { return false };
        let t = (f.at.elapsed().as_secs_f64() / f.time).min(1.);
        let k = match (f.soft, t < 0.5) {
            (false, _) => 1. - (1. - t).powi(3),
            (true, true) => 4. * t.powi(3),
            (true, false) => 1. - 4. * (1. - t).powi(3),
        };
        self.camera = f.from.towards(&f.to, k);
        if t >= 1. {
            self.flight = None;
        }
        true
    }

    /// All of the board, seen the same way as by `camera`.
    fn whole(&self, mut camera: Camera) -> Camera {
        let mut all = self.volume;
        all.min[2] -= self.reach;
        all.max[2] += self.reach;
        camera.show(&all, self.size, (MARGIN + 14.) * self.ratio);
        camera
    }

    fn fly(&mut self, to: Camera, time: f64, soft: bool) {
        if self.still || self.size[0] == 0 {
            (self.camera, self.flight) = (to, None);
        } else {
            self.flight = Some(Flight {
                from: self.camera,
                to,
                at: Instant::now(),
                time,
                soft,
            });
        }
    }

    pub fn fit(&mut self) {
        self.fitted = true;
        self.fly(self.whole(self.goal()), FLY, false);
    }

    /// Turns to look from a given way, with all of the board in view.
    fn look(&mut self, [azimuth, tilt]: [f64; 2], time: f64) {
        let mut to = self.goal();
        to.look(azimuth, tilt, to.centre);
        self.fitted = true;
        self.fly(self.whole(to), time, true);
    }

    pub fn face_on(&mut self, face: Face) {
        self.look(face.angles(), LOOK);
    }

    /// Looks at the other side, as if the board were rolled over sideways.
    pub fn turn_over(&mut self) {
        let mut to = self.goal();
        let [azimuth, tilt] = to.angles();
        to.look(azimuth + PI, PI - tilt, to.centre);
        self.fly(to, ENTER, true);
    }

    /// Turns perspective on or off, with the board staying the size it is.
    fn lens(&mut self, flat: bool) {
        let mut to = self.goal();
        to.lens = if flat { 0. } else { LENS };
        if to.lens != self.goal().lens {
            self.fly(to, 0.32, true);
        }
    }

    pub fn pan(&mut self, by: [f64; 2]) {
        (self.fitted, self.flight) = (false, None);
        let by = by.map(|v| v * self.ratio);
        self.camera.pan(by, self.pivot, self.size);
    }

    /// Turns the board with the pointer. Half the height of the view is half way round.
    pub fn turn(&mut self, by: [f64; 2]) {
        (self.fitted, self.flight) = (false, None);
        let [round, over] = by.map(|v| -v * self.ratio * 2. * PI / f64::from(self.size[1].max(1)));
        self.camera.orbit(round, over, self.pivot);
    }

    /// Flies to an area on the side that is seen, unless it can be seen already at a size that can be read.
    pub fn reveal(&mut self, area: Rect) {
        if area.is_empty() || self.size[0] == 0 {
            return;
        }
        let mut to = self.goal();
        let (a, b) = (area.min, area.max);
        let at = [(a.x + b.x) as f64 / 2., (a.y + b.y) as f64 / 2., self.face()];
        let least = f64::from(self.size[0].min(self.size[1]));
        let long = ((b.x - a.x).max(b.y - a.y) as f64).max(1.);
        let seen = to.to_pixel(at, self.size).is_some_and(|p| {
            let edge = least * 0.1;
            (0..2).all(|i| (edge..f64::from(self.size[i]) - edge).contains(&p[i]))
        });
        let share = long * to.scale_at(at, self.size) / f64::from(self.size[0].max(self.size[1]));
        if seen && (0.04..1.).contains(&share) {
            return;
        }
        to.centre = at;
        to.scale = (least * 0.4 / long).min(CLOSE * self.ratio / 1e6);
        self.fitted = false;
        self.fly(to, ENTER, true);
    }
}

/// From above and a little to the side, or the same from below.
fn corner(flipped: bool) -> [f64; 2] {
    let [azimuth, tilt] = Face::Corner.angles();
    if flipped {
        [azimuth + PI, PI - tilt]
    } else {
        [azimuth, tilt]
    }
}

/// Whether the board in 3D is there, over the flat one.
#[derive(Clone, Copy)]
enum Stage {
    Hidden,
    /// Asked for, and waiting for the graphics card. It starts from over the flat drawing if that is given.
    Coming(Option<Flat2>),
    Here(Instant),
    /// On its way back to the flat drawing.
    Going,
    Gone(Instant),
}

/// What is on the graphics card for a board in 3D.
struct Made {
    solid: GpuScene,
    /// All its models are there or have failed.
    whole: bool,
    /// How many models could not be shown.
    missing: usize,
}

/// Draws the board in 3D on a canvas.
pub struct SolidDraw {
    scene: Arc<Scene>,
    library: Library,
    look: Look,
    pub light: Option<Arc<Light>>,
    pub eye: Eye,
    stage: Stage,
    shared: OnCard,
    loaded: Loaded<Scene, Made>,
    /// Pictures in a row that took too long.
    slow: u32,
}

impl SolidDraw {
    pub fn new(scene: Arc<Scene>, library: Library, shared: OnCard) -> Self {
        Self {
            eye: Eye::new(scene.outline),
            look: Look {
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
    fn enter(&mut self, from: Option<Flat2>) {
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
    fn leave(&mut self, to: Option<Flat2>) {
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

    fn view(&self) -> View3 {
        let l = &self.look;
        let mut view = View3 {
            pixel_ratio: self.eye.ratio as f32,
            visible: l.visible,
            active: l.active,
            mode: l.mode,
            theme: l.theme.clone(),
            mask: l.mask,
            paste: l.paste,
            parts: f32::from(u8::from(l.parts)),
            // Until then they would only flash by.
            blocks: self.loaded.here().is_some_and(|m| m.whole),
            spread: self.spread(),
            cut: l.cut,
            light: self.light.clone(),
            painting: None,
            selected: l.selected.clone(),
            hovered: l.hovered,
            quality: if self.slow >= 10 { Quality::Low } else { Quality::High },
            time: (!l.still).then_some(self.eye.clock),
            fade: 1.,
            camera: self.eye.camera,
        };
        if !l.body {
            // Any distance at all makes the layers show through each other.
            view.spread = view.spread.max(1.);
        }
        view
    }

    /// How far each layer is from the next, in nanometres.
    fn spread(&self) -> f64 {
        let r = self.scene.outline;
        let long = (r.max.x - r.min.x).max(r.max.y - r.min.y).max(0) as f64;
        let gaps = self.scene.board.copper().count().saturating_sub(1);
        if gaps == 0 {
            0.
        } else {
            self.look.spread * APART * long / gaps as f64
        }
    }

    fn look_at(&mut self, look: Look) {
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
        let e = &self.eye;
        let at = at.map(|v| v * e.ratio);
        let made = self.loaded.here()?;
        made.solid.pick(&self.view(), at, e.size, NEAR * e.ratio)
    }

    /// The place in space to zoom about or turn round: what is under the pointer, or else the height of the board.
    fn anchor(&self, at: [f64; 2]) -> [f64; 3] {
        let e = &self.eye;
        let on = || e.camera.on(at.map(|v| v * e.ratio), e.size, e.face());
        // Near the horizon that is far away, where nobody means to go.
        let near = |p: &[f64; 3]| {
            (0..2).all(|i| {
                let room = e.volume.max[i] - e.volume.min[i];
                (e.volume.min[i] - room..e.volume.max[i] + room).contains(&p[i])
            })
        };
        self.touch(at)
            .map(|h| h.at)
            .or_else(|| on().filter(near))
            .unwrap_or(e.camera.centre)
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

    /// Draws it once more, larger, and gives what reads that picture back as a PNG. That waits for the graphics card.
    fn picture(&mut self) -> Option<impl FnOnce() -> Result<Vec<u8>, String> + Send + use<>> {
        let mut shared = self.shared.borrow_mut();
        let Some((device, Card::Here(renderer))) = &mut shared.solid else {
            return None;
        };
        let made = self.loaded.here()?;
        let by = (3840. / f64::from(self.eye.size[0].max(1))).clamp(1., 4.);
        let size = self.eye.size.map(|v| (f64::from(v) * by) as u32);
        let mut view = self.view();
        view.camera.scale *= by;
        view.pixel_ratio *= by as f32;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("picture"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let row = (size[0] * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("picture"),
            size: u64::from(row) * u64::from(size[1]),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let queue = device.queue();
        let mut encoder = device.create_command_encoder(&Default::default());
        let target = texture.create_view(&Default::default());
        renderer.draw(device, &queue, &mut encoder, &target, size, &made.solid, &view);
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            texture.size(),
        );
        let sent = queue.submit([encoder.finish()]);
        let device = device.clone();
        Some(move || {
            buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
            let wait = wgpu::PollType::Wait {
                submission_index: sent,
                timeout: Some(Duration::from_secs(20)),
            };
            device.poll(wait).map_err(|e| e.to_string())?;
            let data = buffer.slice(..).get_mapped_range().map_err(|e| e.to_string())?;
            let rows = data.chunks(row as usize).flat_map(|r| &r[..size[0] as usize * 4]);
            let rows: Vec<u8> = rows.copied().collect();
            let mut out = vec![];
            let mut png = png::Encoder::new(&mut out, size[0], size[1]);
            png.set_color(png::ColorType::Rgba);
            png.set_depth(png::BitDepth::Eight);
            let mut to = png.write_header().map_err(|e| e.to_string())?;
            to.write_image_data(&rows).map_err(|e| e.to_string())?;
            to.finish().map_err(|e| e.to_string())?;
            Ok(out)
        })
    }

    /// Begins to show it once the graphics card has it.
    fn arrive(&mut self, from: Option<Flat2>) {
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

impl Draw for SolidDraw {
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

/// What the user chose for the board in 3D.
#[derive(Clone)]
pub struct Body {
    /// How far the layers are apart and how much is cut away, from 0 to 1.
    pub spread: f32,
    pub cut: f32,
    /// The cut runs along the board and not across it.
    pub along: bool,
    /// Where the cut is, worked out when the slider moves so that turning the board leaves it there.
    at: Option<Cut>,
    pub flat: bool,
    pub parts: bool,
    pub mask: bool,
    pub board: bool,
    /// In place of the colour from the board's stack.
    pub colour: Option<usize>,
}

impl Default for Body {
    fn default() -> Self {
        Self {
            spread: 0.,
            cut: 0.,
            along: false,
            at: None,
            flat: false,
            parts: true,
            mask: true,
            board: true,
            colour: None,
        }
    }
}

/// Colours a solder mask comes in.
pub const MASKS: [(&str, u32); 6] = [
    ("Green", 0x0b5a33),
    ("Blue", 0x12386f),
    ("Black", 0x15171a),
    ("Red", 0x741a1a),
    ("Purple", 0x3b1a5e),
    ("White", 0xdfe3e2),
];

impl Workspace {
    /// Changes how the board in 3D is drawn or looked at, and draws it again.
    pub fn solid(&self, cx: &mut Context<Self>, f: impl FnOnce(&mut SolidDraw)) {
        self.solid.update(cx, |b, cx| f(b.change(cx)));
    }

    /// Goes over to the design that is open now.
    pub fn solid_opened(&mut self, cx: &mut Context<Self>) {
        let (scene, library) = (self.design.scene.clone(), self.design.library.clone());
        self.body = Body::default();
        self.solid_on = false;
        self.solid(cx, |s| {
            (s.scene, s.library, s.light, s.slow) = (scene, library, None, 0);
            s.eye = Eye::new(s.scene.outline);
            s.stage = Stage::Hidden;
        });
    }

    /// Shows or puts away the board in 3D when what the window shows has changed.
    pub fn solid_sync(&mut self, cx: &mut Context<Self>) {
        let twin = self.set.layout.twin && self.view == View::Split;
        let to = match self.design.has_board {
            true if twin => Some(0),
            true if self.three_d && !self.signals() => Some(1),
            _ => None,
        };
        let flat = self.board.read(cx).drawer().eye.goal();
        match (self.solid_on, to) {
            (false, Some(pane)) => {
                self.solid(cx, |s| s.enter((pane == 1).then_some(flat)));
                self.solid_at = pane;
            }
            (true, Some(pane)) => self.solid_at = pane,
            (true, None) => {
                let flat = (self.solid_at == 1).then_some(flat);
                self.solid(cx, |s| s.leave(flat));
            }
            (false, None) => {}
        }
        self.solid_on = to.is_some();
    }

    fn solid_look(&self, cx: &App) -> Look {
        let (s, d, b) = (&self.shows, &self.design, &self.body);
        let on = |id| s.extras.contains(id);
        let layers = d.board.layers.iter().take(128).enumerate();
        let visible = layers.filter_map(|(i, l)| {
            let id = LayerId(i as u8);
            let show = match l.kind {
                LayerKind::Copper(_) => d.copper_at(id).and_then(|k| s.seen.get(k).copied()).unwrap_or(true),
                LayerKind::Edge => true,
                LayerKind::Silk => on("silk"),
                LayerKind::Mask => b.mask,
                LayerKind::Paste => on("paste"),
                _ => false,
            };
            show.then_some(id)
        });
        Look {
            visible: visible.collect(),
            active: d.facts.copper.get(s.layer).copied().unwrap_or(LayerId(0)),
            mode: match s.others {
                Others::Hide => LayerMode::Only,
                _ => LayerMode::All,
            },
            theme: Arc::new(self.board_theme()),
            mask: b.colour.and_then(|i| MASKS.get(i)).map(|m| rgb(m.1)),
            paste: on("paste"),
            parts: b.parts,
            body: b.board,
            spread: f64::from(b.spread),
            cut: b.at,
            selected: self.picked_items(),
            hovered: match self.hovered {
                Some(Thing::Board(i)) => Some(i),
                _ => None,
            },
            still: cx.reduce_motion(),
        }
    }

    /// The board in 3D for one of the panes, if it shows there now, and whether it covers all that is under it.
    pub fn solid_view(&self, pane: usize, cx: &mut Context<Self>) -> Option<(AnyElement, bool)> {
        let part = self.solid.read(cx).drawer().opacity();
        if self.solid_at != pane || !self.solid_on && part == 0. {
            return None;
        }
        let look = self.solid_look(cx);
        let radius = px(self.radius());
        self.solid.update(cx, |b, cx| {
            b.set_radius(radius);
            if b.drawer().look != look {
                b.change(cx).look_at(look);
            }
        });
        let body = div().absolute().inset_0().opacity(part).child(self.solid.clone());
        Some((body.into_any_element(), part == 1.))
    }

    /// The board in 3D in an area of its own.
    pub fn solid_pane(&self, cx: &mut Context<Self>) -> AnyElement {
        let failed = self.solid.read(cx).drawer().failed().map(str::to_owned);
        let list = self.solid_view(0, cx).into_iter().map(|v| v.0).collect();
        self.drawing_view(On::Solid, list, failed, cx)
    }

    // ---- what the user does ----

    pub fn solid_run(&mut self, id: &str, cx: &mut Context<Self>) {
        match id {
            "see-top" => self.solid(cx, |s| s.eye.face_on(Face::Top)),
            "see-bottom" => self.solid(cx, |s| s.eye.face_on(Face::Bottom)),
            "see-iso" => self.solid(cx, |s| s.eye.face_on(Face::Corner)),
            "ortho" => {
                self.body.flat = !self.body.flat;
                let flat = self.body.flat;
                self.solid(cx, |s| s.eye.lens(flat));
            }
            "bodies" => self.body.parts = !self.body.parts,
            _ => {}
        }
        cx.notify();
    }

    pub fn save_picture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let made = self.solid.update(cx, |s, cx| s.change(cx).picture());
        match made {
            Some(make) => {
                let name = format!("{}-3d.png", self.design.name.replace([' ', '/'], "-"));
                self.save_as(name, make, window, cx);
            }
            None => self.flash("The board in 3D is not ready yet.", cx),
        }
    }

    /// Cuts more or less of the board away, from the side that is nearer to the viewer.
    fn solid_cut(&mut self, cut: f32, along: bool, cx: &mut Context<Self>) {
        (self.body.cut, self.body.along) = (cut, along);
        let axis = if along { Axis::Y } else { Axis::X };
        let eye = &self.solid.read(cx).drawer().eye;
        let i = usize::from(along);
        let (low, high) = (eye.volume.min[i], eye.volume.max[i]);
        let part = (high - low) * f64::from(cut);
        let at = if eye.goal().nearer(axis) < 0. {
            low + part
        } else {
            high - part
        };
        self.body.at = (cut > 0.).then_some(Cut { axis, at: at as Nm });
        cx.notify();
    }

    // ---- what floats over it ----

    /// The controls over the board in 3D.
    pub fn solid_tools(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let part = self.solid.read(cx).drawer().opacity();
        if part == 0. {
            return vec![];
        }
        let mut out = self.solid_tags(cx);
        out.push(self.solid_bar(cx).into_any_element());
        out.push(self.solid_cube(cx).into_any_element());
        vec![
            div()
                .absolute()
                .inset_0()
                .rounded(px(self.radius()))
                .overflow_hidden()
                .opacity(part)
                .children(out)
                .into_any_element(),
        ]
    }

    fn solid_bar(&self, cx: &mut Context<Self>) -> Div {
        let (t, b) = (&self.t, &self.body);
        let narrow = self.shown.panes[self.solid_at].w < 560.;
        let row = |name: &'static str, slider: gpui::Stateful<Div>| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.))
                .child(name)
                .child(div().flex().w(px(if narrow { 52. } else { 92. })).child(slider))
        };
        let missing = self.solid.read(cx).drawer().missing();
        let about = match missing {
            0 => "Show parts".to_owned(),
            1 => "Show parts. One 3D model could not be found, so a plain block stands for it.".to_owned(),
            n => format!("Show parts. {n} 3D models could not be found, so plain blocks stand for them."),
        };
        let button = |id: &'static str, name: &'static str, on: bool| quiet(id, name, on, t).h(px(28.)).px(px(11.));
        let along = b.along;
        let bar = div()
            .id("solidbar")
            .role(Role::Toolbar)
            .aria_label("3D view")
            .occlude()
            .flex()
            .items_center()
            .gap(px(if narrow { 8. } else { 12. }))
            .h(px(38.))
            .pl(px(13.))
            .pr(px(5.))
            .max_w_full()
            .overflow_x_scroll()
            .rounded(px(10.))
            .bg(t.float.opacity(0.92))
            .shadow(t.lift())
            .text_color(t.ink2)
            .whitespace_nowrap()
            .child(row(
                "Separate",
                slider(
                    "spread",
                    "Separate the layers",
                    b.spread,
                    true,
                    t,
                    cx,
                    |this, v, _, cx| {
                        this.body.spread = v;
                        cx.notify();
                    },
                ),
            ))
            .child(row(
                "Cut",
                slider(
                    "cut",
                    "Cut through the board",
                    b.cut,
                    true,
                    t,
                    cx,
                    move |this, v, _, cx| {
                        this.solid_cut(v, along, cx);
                    },
                ),
            ))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(2.))
                    .when(b.cut > 0., |s| {
                        s.child(
                            button("way", if along { "Along" } else { "Across" }, false)
                                .tooltip(tip(t, "Cut across the board, or along it", String::new()))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.solid_cut(this.body.cut, !along, cx);
                                })),
                        )
                    })
                    .child(
                        button("flat", "Flat", b.flat)
                            .aria_selected(b.flat)
                            .tooltip(tip(
                                t,
                                "Turn perspective off, for a true-scale view",
                                self.keys.text("ortho"),
                            ))
                            .on_click(cx.listener(|this, _, window, cx| this.run("ortho", window, cx))),
                    )
                    .child(
                        button("parts", "Parts", b.parts)
                            .aria_selected(b.parts)
                            .tooltip(tip(t, about, self.keys.text("bodies")))
                            .on_click(cx.listener(|this, _, window, cx| this.run("bodies", window, cx))),
                    )
                    .child(opens(button("view", "View", false), cx, |this, at, window, cx| {
                        this.open_pop(Pop::View, Some(at), window, cx);
                    })),
            );
        div()
            .absolute()
            .left(px(8.))
            .right(px(8.))
            .bottom(px(12.))
            .flex()
            .justify_center()
            .child(bar)
    }

    /// The name of each layer beside it, once the layers are far enough apart.
    fn solid_tags(&self, cx: &App) -> Vec<AnyElement> {
        let s = self.solid.read(cx).drawer();
        let (e, t) = (&s.eye, &self.t);
        let Some(made) = s.loaded.here().filter(|_| s.look.spread > 0.12) else {
            return vec![];
        };
        let v = &e.volume;
        let corners = [0, 1, 2, 3].map(|k| [0, 1].map(|i| if k >> i & 1 == 0 { v.min[i] } else { v.max[i] }));
        let tag = |(i, l): (usize, &LayerId)| {
            if !self.shows.seen.get(i).copied().unwrap_or(true) {
                return None;
            }
            let z = made.solid.scene.height_of(*l, s.spread())?;
            let ends = corners
                .iter()
                .filter_map(|c| e.camera.to_pixel([c[0], c[1], z], e.size));
            let [x, y] = ends.min_by(|a, b| a[0].total_cmp(&b[0]))?.map(|v| (v / e.ratio) as f32);
            let wide = e.size[0] as f32 / e.ratio as f32;
            let name = self.design.layer_name(*l).to_owned();
            // Its right end is beside the layer, wherever its left end comes to.
            let right = (wide - x + 8.).min(wide - 90.);
            Some(
                div()
                    .absolute()
                    .right(px(right))
                    .top(px(y - 11.))
                    .h(px(21.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .pl(px(7.))
                    .pr(px(9.))
                    .rounded(px(7.))
                    .bg(t.float)
                    .text_size(px(12.))
                    .whitespace_nowrap()
                    .child(crate::widgets::swatch(self.layer_colour(i)))
                    .child(name)
                    .into_any_element(),
            )
        };
        self.design.facts.copper.iter().enumerate().filter_map(tag).collect()
    }

    /// A cube that turns with the board. A click on a side turns the board to it.
    fn solid_cube(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (view, t) = (cx.entity(), self.t.clone());
        let solid = self.solid.clone();
        div()
            .id("cube")
            .role(Role::Group)
            .aria_label("Turn the board")
            .absolute()
            .top(px(26. - ROOM))
            .right(px(26. - ROOM))
            .size(px(CUBE + 2. * ROOM))
            .child(
                canvas(
                    |b, window, _| window.insert_hitbox(b, gpui::HitboxBehavior::Normal),
                    move |b, hit, window, cx| {
                        // Read here, as the drawing under it has just moved on.
                        let sides = cube(&solid.read(cx).drawer().eye.camera, b);
                        let over = |p| sides.iter().rev().find(|s| inside(&s.edge, p)).map(|s| s.face);
                        let on = over(window.mouse_position()).filter(|_| hit.is_hovered(window));
                        if on.is_some() {
                            window.set_cursor_style(gpui::CursorStyle::PointingHand, &hit);
                        }
                        for s in &sides {
                            paint_side(s, on == Some(s.face), &t, window);
                        }
                        let at = sides.into_iter().map(|s| (s.face, s.edge)).collect::<Vec<_>>();
                        window.on_mouse_event(move |e: &gpui::MouseDownEvent, phase, window, cx| {
                            if !phase.bubble() || e.button != MouseButton::Left || !hit.is_hovered(window) {
                                return;
                            }
                            if let Some((face, _)) = at.iter().rev().find(|s| inside(&s.1, e.position)) {
                                view.update(cx, |this, cx| this.solid(cx, |s| s.eye.face_on(*face)));
                                cx.stop_propagation();
                            }
                        });
                    },
                )
                .size_full(),
            )
    }
}

/// The cube's side in interface pixels, and the room round it for when it stands on a corner.
const CUBE: f32 = 58.;
const ROOM: f32 = 24.;

struct Shown {
    face: Face,
    edge: Vec<gpui::Point<Pixels>>,
    /// The outlines of its name.
    name: Vec<Path>,
}

const FACES: [(Face, &str); 6] = [
    (Face::Top, "Top"),
    (Face::Bottom, "Bottom"),
    (Face::Front, "Front"),
    (Face::Back, "Back"),
    (Face::Left, "Left"),
    (Face::Right, "Right"),
];

/// The sides of the cube that can be seen.
fn cube(camera: &Camera, area: Bounds<Pixels>) -> Vec<Shown> {
    let eye = camera.axes();
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let half = f64::from(CUBE) / 2.;
    /// How far the viewer is, in the same pixels.
    const AWAY: f64 = 420.;
    let list = FACES.iter().filter_map(|&(face, name)| {
        let mut to = *camera;
        let [azimuth, tilt] = face.angles();
        to.look(azimuth, tilt, [0.; 3]);
        let [right, up, out] = to.axes();
        // A side is seen when the viewer is in front of it.
        if dot(out, eye[2]) * AWAY <= half {
            return None;
        }
        let place = |x: f64, y: f64| {
            let p = [0, 1, 2].map(|i| right[i] * x + up[i] * y + out[i] * half);
            let k = AWAY / (AWAY - dot(p, eye[2]));
            area.center() + point(px((dot(p, eye[0]) * k) as f32), px((-dot(p, eye[1]) * k) as f32))
        };
        let (r, flat) = (9., half - 9.);
        let edge = (0..24).map(|i| {
            let (corner, step) = (i / 6, i % 6);
            let a = PI / 2. * (corner as f64 + step as f64 / 5.);
            let [cx, cy] = [[1., 1.], [-1., 1.], [-1., -1.], [1., -1.]][corner];
            place(cx * flat + r * a.cos(), cy * flat + r * a.sin())
        });
        Some(Shown {
            face,
            edge: edge.collect(),
            name: letters(name, place),
        })
    });
    list.collect()
}

fn inside(edge: &[gpui::Point<Pixels>], p: gpui::Point<Pixels>) -> bool {
    let last = edge.iter().cycle().skip(edge.len().saturating_sub(1));
    last.zip(edge)
        .filter(|(a, b)| (a.y > p.y) != (b.y > p.y) && p.x < a.x + (b.x - a.x) * ((p.y - a.y) / (b.y - a.y)))
        .count()
        % 2
        == 1
}

fn paint_side(s: &Shown, over: bool, t: &Colours, window: &mut Window) {
    let outline = |mut path: PathBuilder| {
        path.add_polygon(&s.edge, true);
        path.build().ok()
    };
    let fill: Hsla = if over { t.raised } else { t.float.opacity(0.9) };
    if let Some(p) = outline(PathBuilder::fill()) {
        window.paint_path(p, fill);
    }
    if let Some(p) = outline(PathBuilder::stroke(px(1.))) {
        window.paint_path(p, t.line);
    }
    for p in &s.name {
        window.paint_path(p.clone(), if over { t.ink } else { t.ink2 });
    }
}

/// The outlines of a word in the middle of a side, as text on screen cannot be tilted.
fn letters(word: &str, place: impl Fn(f64, f64) -> gpui::Point<Pixels>) -> Vec<Path> {
    const SIZE: f64 = 11.5;
    let Ok(font) = ttf_parser::Face::parse(crate::FONTS[1], 0) else {
        return vec![];
    };
    let scale = SIZE / f64::from(font.units_per_em());
    let ids: Vec<_> = word.chars().filter_map(|c| font.glyph_index(c)).collect();
    let wide = |g: &ttf_parser::GlyphId| f64::from(font.glyph_hor_advance(*g).unwrap_or(0)) * scale;
    let mut x = -ids.iter().map(wide).sum::<f64>() / 2.;
    // Small letters stand a little below the middle, so that the word looks centred.
    let y = -f64::from(font.capital_height().unwrap_or(0)) * scale / 2.;
    let mut out = vec![];
    for g in &ids {
        let mut pen = Pen {
            path: PathBuilder::fill(),
            place: |u: f32, v: f32| place(x + f64::from(u) * scale, y + f64::from(v) * scale),
        };
        font.outline_glyph(*g, &mut pen);
        out.extend(pen.path.build().ok());
        x += wide(g);
    }
    out
}

struct Pen<F> {
    path: PathBuilder,
    place: F,
}

impl<F: Fn(f32, f32) -> gpui::Point<Pixels>> ttf_parser::OutlineBuilder for Pen<F> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.path.move_to((self.place)(x, y));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.path.line_to((self.place)(x, y));
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        self.path.curve_to((self.place)(x, y), (self.place)(a, b));
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.path
            .cubic_bezier_to((self.place)(x, y), (self.place)(a, b), (self.place)(c, d));
    }
    fn close(&mut self) {
        self.path.close();
    }
}

pub fn canvas_of(design: &crate::design::Design, shared: OnCard, cx: &mut App) -> Entity<Canvas<SolidDraw>> {
    let draw = SolidDraw::new(design.scene.clone(), design.library.clone(), shared);
    cx.new(|_| Canvas::new(draw))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Modifiers, TestAppContext, size};

    const SIZE: [u32; 2] = [1000, 700];

    /// The drawing without a graphics card, as far as looking at it goes.
    fn drawing() -> SolidDraw {
        let scene = crate::example::design().scene;
        let mut d = SolidDraw::new(scene.clone(), Library::default(), OnCard::default());
        let solid = Scene3::build(scene);
        (d.eye.volume, d.eye.faces, d.eye.size) = (solid.volume(), solid.faces(), SIZE);
        d
    }

    fn settle(e: &mut Eye) {
        let from = Instant::now();
        while e.next(SIZE, 1.) {
            assert!(from.elapsed().as_secs() < 5);
        }
    }

    fn all_seen(e: &Eye) -> bool {
        let seen = |c| {
            let p = e.camera.to_pixel(c, SIZE);
            p.is_some_and(|p| (0..2).all(|i| (0. ..f64::from(SIZE[i])).contains(&p[i])))
        };
        e.volume.corners().into_iter().all(seen)
    }

    #[test]
    fn it_tilts_up_from_the_flat_drawing_and_lies_down_on_it_again() {
        for flipped in [false, true] {
            let mut d = drawing();
            let flat = Flat2::fit(d.scene.outline, SIZE, MARGIN, flipped);
            d.enter(Some(flat));
            assert_eq!(d.opacity(), 0.);
            d.arrive(Some(flat));
            // It begins just where the flat drawing is.
            d.eye.next(SIZE, 1.);
            for p in [d.scene.outline.min, d.scene.outline.max] {
                let z = d.eye.faces[usize::from(flipped)];
                let [a, b] = [
                    d.eye.camera.to_pixel([p.x as f64, p.y as f64, z], SIZE).unwrap(),
                    flat.to_pixel(p, SIZE),
                ];
                assert!((a[0] - b[0]).hypot(a[1] - b[1]) < 2., "{a:?} {b:?}");
            }
            settle(&mut d.eye);
            assert!(all_seen(&d.eye) && d.opacity() == 1.);
            assert_eq!(d.eye.below(), flipped);
            let tilt = d.eye.camera.angles()[1];
            assert!((0.5..PI - 0.5).contains(&tilt), "{tilt}");

            d.leave(Some(flat));
            assert!(matches!(d.stage, Stage::Going));
            settle(&mut d.eye);
            let back = d.eye.camera.flat(d.eye.faces[usize::from(flipped)]);
            assert!((back.scale / flat.scale - 1.).abs() < 1e-6 && back.flipped == flipped);
            assert!((0..2).all(|i| (back.centre[i] - flat.centre[i]).abs() < 10.));
        }
        // Reduced motion goes there and back at once.
        let mut d = drawing();
        (d.look.still, d.eye.still) = (true, true);
        d.arrive(None);
        assert!(d.opacity() == 1. && all_seen(&d.eye));
        d.leave(Some(Flat2::fit(d.scene.outline, SIZE, MARGIN, false)));
        assert_eq!(d.opacity(), 0.);
    }

    #[test]
    fn the_view_turns_over_and_brings_things_in() {
        let mut d = drawing();
        d.eye.still = true;
        d.eye.face_on(Face::Corner);
        let was = d.eye.camera.angles();
        d.eye.turn_over();
        assert!(d.eye.below());
        d.eye.turn_over();
        let now = d.eye.camera.angles();
        assert!(
            !d.eye.below() && (0..2).all(|i| (now[i] - was[i]).abs() < 1e-9),
            "{was:?} {now:?}"
        );
        // What can be seen well already stays where it is, and the rest is brought to the middle.
        let r = d.scene.outline;
        let camera = d.eye.camera;
        d.eye.reveal(r);
        assert_eq!(d.eye.camera, camera);
        d.eye.pan([4000., 0.]);
        let part = Rect::around([r.min, Point::new(r.min.x + 2_000_000, r.min.y + 1_000_000)]);
        d.eye.reveal(part);
        let p = [r.min.x as f64 + 1e6, r.min.y as f64 + 5e5, d.eye.faces[0]];
        let p = d.eye.camera.to_pixel(p, SIZE).unwrap();
        assert!((p[0] - 500.).hypot(p[1] - 350.) < 1., "{p:?}");
        // Layers pulled apart still fit, for as long as nobody has moved the view.
        d.eye.fit();
        d.look_at(Look {
            spread: 1.,
            still: true,
            ..d.look.clone()
        });
        let (low, high) = (d.eye.volume.min[2] - d.eye.reach, d.eye.volume.max[2] + d.eye.reach);
        assert!(high - low > 0.7 * (r.max.x - r.min.x) as f64);
        (d.eye.volume.min[2], d.eye.volume.max[2]) = (low, high);
        assert!(all_seen(&d.eye));
    }

    #[test]
    fn the_cube_shows_the_sides_that_face_the_viewer() {
        let area = Bounds::new(point(px(0.), px(0.)), size(px(106.), px(106.)));
        let volume = drawing().eye.volume;
        let sides = |face| -> Vec<Face> {
            let c = Camera::fit(&volume, face, SIZE, 10., LENS);
            let list = cube(&c, area);
            // The middle of the picture is on the side that was asked for.
            let over = list.iter().find(|s| inside(&s.edge, area.center())).map(|s| s.face);
            assert!(face == Face::Corner || over == Some(face), "{face:?} {over:?}");
            assert!(list.iter().all(|s| !s.name.is_empty()));
            list.iter().map(|s| s.face).collect()
        };
        for (face, _) in FACES {
            assert_eq!(sides(face), [face]);
        }
        assert_eq!(sides(Face::Corner), [Face::Top, Face::Front, Face::Left]);
    }

    #[gpui::test]
    fn the_board_goes_into_3d_and_turns_with_the_pointer(cx: &mut TestAppContext) {
        let (view, cx) = crate::workspace::open(crate::example::design(), cx);
        cx.simulate_resize(size(px(1480.), px(872.)));
        view.update_in(cx, |this, window, cx| {
            assert!(!this.applies(&crate::commands::COMMANDS[crate::commands::index("see-top").unwrap()]));
            this.run("d3", window, cx);
        });
        cx.run_until_parked();
        view.update(cx, |this, cx| {
            assert_eq!((this.solid_on, this.solid_at, this.active()), (true, 1, On::Solid));
            let r = this.frame.panes[1];
            this.shown.panes[1] = r;
            this.solid(cx, |s| {
                let made = drawing().eye;
                (s.eye.volume, s.eye.faces) = (made.volume, made.faces);
                s.eye.still = true;
                s.arrive(None);
                s.eye.next([r.w as u32, r.h as u32], 1.);
                s.eye.fit();
            });
        });
        let angles = |this: &Workspace, cx: &App| this.solid.read(cx).drawer().eye.camera.angles();
        let was = view.read_with(cx, angles);
        let r = view.read_with(cx, |this, _| this.shown.panes[1]);
        let from = point(px(r.x + r.w / 2.), px(r.y + r.h / 2.));
        let to = from + point(px(r.h / 8.), px(-r.h / 16.));
        let none = Modifiers::default();
        cx.simulate_mouse_down(from, MouseButton::Left, none);
        cx.simulate_mouse_move(to, MouseButton::Left, none);
        cx.simulate_mouse_up(to, MouseButton::Left, none);
        let now = view.read_with(cx, angles);
        // An eighth of the height is an eighth of a turn, and the board follows the pointer.
        assert!((now[0] - was[0] + PI / 4.).abs() < 0.02, "{was:?} {now:?}");
        assert!((now[1] - was[1] - PI / 8.).abs() < 0.02, "{was:?} {now:?}");

        // Turning it over does the same to the flat drawing, which it lies down on later.
        view.update_in(cx, |this, window, cx| {
            this.run("flip", window, cx);
            assert!(this.shows.flipped && this.solid.read(cx).drawer().eye.below());
            assert!(this.eye_of(On::Board, cx).unwrap().goal().flipped);
            this.run("flip", window, cx);
            assert!(!this.shows.flipped);
        });
        // The cut takes the side nearer to the viewer, which is the front here.
        view.update_in(cx, |this, window, cx| {
            this.run("see-iso", window, cx);
            this.solid_cut(0.25, true, cx);
            let o = this.design.scene.outline;
            let at = this.body.at.unwrap();
            assert_eq!(at.axis, Axis::Y);
            assert!((at.at - (o.max.y - (o.max.y - o.min.y) / 4)).abs() < 1000);
            this.solid_cut(0., true, cx);
            assert!(this.body.at.is_none());
            this.run("vtwin", window, cx);
        });
        cx.run_until_parked();
        view.update_in(cx, |this, window, cx| {
            assert_eq!((this.solid_on, this.solid_at), (true, 0));
            assert_eq!([this.on_pane(0), this.on_pane(1)], [On::Solid, On::Board]);
            this.run("d2", window, cx);
            this.run("vsplit", window, cx);
        });
        cx.run_until_parked();
        view.read_with(cx, |this, _| assert!(!this.solid_on && this.on_pane(0) == On::Sheet));
    }
}
