//! The board drawing: where it is looked at from, what it shows, and what the pointer does on it.

use std::{
    sync::{
        Arc,
        mpsc::{Receiver, TryRecvError, channel},
    },
    time::Instant,
};

use ecad_canvas::{Canvas, Draw, FORMAT, Frame, wgpu};
use ecad_model::{LayerId, LayerKind, LayerSet, NetId, Nm, Point, Rect, Side, mm};
use ecad_render::{
    Camera, Colour, GpuScene, Grid, Item, LayerMode, Light, Mark, Renderer, Scene, Strengths, Theme, TooLarge, View,
};
use gpui::{
    AnyElement, App, Context, CursorStyle, Div, Entity, FontWeight, Hsla, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, ParentElement, PinchEvent, Pixels, Rgba, ScrollDelta, ScrollEvent, Stateful,
    Styled, Window, anchored, div, point, prelude::*, px,
};

use crate::workspace::{Drag, Others, Pick, Workspace};

/// Room left round a board that is fitted to its view, in interface pixels.
const MARGIN: f64 = 26.;
/// How close to something a click has to be, in interface pixels.
const NEAR: f64 = 4.;
/// Interface pixels in a millimetre at 100 %, as on paper at 96 to the inch.
const LIFE_SIZE: f64 = 96. / 25.4;
/// How long the view takes to fly somewhere, and to follow one notch of a wheel, in seconds.
const FLY: f64 = 0.42;
const NOTCH: f64 = 0.14;

/// Everything on show that does not move by itself.
#[derive(Clone, PartialEq)]
pub struct Look {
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
    pub marks: Vec<Mark>,
    /// Reduced motion: everything is where it ends up at once.
    pub still: bool,
}

struct Flight {
    from: Camera,
    to: Camera,
    at: Instant,
    time: f64,
}

/// A scene on its way to the graphics card.
type Loading = Receiver<Result<GpuScene, TooLarge>>;

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Renderer,
    loaded: Option<GpuScene>,
    loading: Option<(Arc<Scene>, Loading)>,
}

/// Draws the board on a canvas.
pub struct BoardDraw {
    scene: Arc<Scene>,
    look: Look,
    light: Option<Arc<Light>>,
    camera: Camera,
    /// The whole board is in view, and stays so when the canvas changes size, until the user moves it.
    fitted: bool,
    flight: Option<Flight>,
    size: [u32; 2],
    /// Device pixels per interface pixel.
    ratio: f64,
    /// Runs only while something moves, so that a change after a quiet minute still fades in.
    clock: f64,
    drawn: Instant,
    gpu: Option<Gpu>,
    failed: Option<String>,
}

impl BoardDraw {
    pub fn new(scene: Arc<Scene>) -> Self {
        let camera = Camera::fit(scene.outline, [1000, 1000], MARGIN, false);
        let look = Look {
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
            marks: vec![],
            still: false,
        };
        Self {
            scene,
            look,
            light: None,
            camera,
            fitted: true,
            flight: None,
            size: [0; 2],
            ratio: 1.,
            clock: 0.,
            drawn: Instant::now(),
            gpu: None,
            failed: None,
        }
    }

    /// Why the board cannot be drawn, if it cannot.
    pub fn failed(&self) -> Option<&str> {
        self.failed.as_deref()
    }

    /// Size on screen compared with real life, or `None` before the canvas has a size.
    pub fn zoom(&self) -> Option<f64> {
        (self.size[0] > 0).then(|| self.camera.scale * 1e6 / self.ratio / LIFE_SIZE)
    }

    fn look_at(&mut self, look: Look) {
        self.camera.flipped = look.flipped;
        if let Some(f) = &mut self.flight {
            (f.from.flipped, f.to.flipped) = (look.flipped, look.flipped);
        }
        self.look = look;
    }

    fn view(&self) -> View {
        let l = &self.look;
        View {
            camera: self.camera,
            pixel_ratio: self.ratio as f32,
            visible: l.visible,
            active: l.active,
            mode: l.mode,
            strengths: l.strengths,
            theme: l.theme.clone(),
            grid: l.grid,
            names: l.names,
            part_names: l.part_names,
            light: self.light.clone(),
            selected: l.selected.clone(),
            hovered: l.hovered,
            ratsnest: Arc::default(),
            marks: l.marks.clone(),
            time: (!l.still).then_some(self.clock),
        }
    }

    fn pixel(&self, at: [f64; 2]) -> [f64; 2] {
        at.map(|v| v * self.ratio)
    }

    /// The place on the board under a pointer, counted in interface pixels from the canvas's corner.
    pub fn place(&self, at: [f64; 2]) -> Point {
        self.camera.to_board(self.pixel(at), self.size)
    }

    fn pick(&self, at: Point) -> Vec<Item> {
        self.scene.pick(&self.view(), at, NEAR * self.ratio)
    }

    fn whole(&self) -> Camera {
        Camera::fit(self.scene.outline, self.size, MARGIN * self.ratio, self.look.flipped)
    }

    fn fly(&mut self, to: Camera, time: f64) {
        if self.look.still || self.size[0] == 0 {
            (self.camera, self.flight) = (to, None);
        } else {
            self.flight = Some(Flight {
                from: self.camera,
                to,
                at: Instant::now(),
                time,
            });
        }
    }

    pub fn fit(&mut self) {
        self.fitted = true;
        self.fly(self.whole(), FLY);
    }

    /// Stops any flight where it is and hands the view to the user.
    fn take(&mut self) {
        (self.fitted, self.flight) = (false, None);
    }

    pub fn pan(&mut self, by: [f64; 2]) {
        self.take();
        self.camera.pan(self.pixel(by));
    }

    pub fn zoom_at(&mut self, at: [f64; 2], factor: f64) {
        self.take();
        self.camera.zoom(self.pixel(at), self.size, factor);
    }

    /// Glides to a zoom in steps. More steps before it gets there add up.
    pub fn notch(&mut self, at: [f64; 2], factor: f64) {
        let mut to = self.flight.as_ref().map_or(self.camera, |f| f.to);
        to.zoom(self.pixel(at), self.size, factor);
        self.fitted = false;
        self.fly(to, NOTCH);
    }

    fn middle(&self) -> [f64; 2] {
        self.size.map(|v| f64::from(v) / self.ratio / 2.)
    }

    /// Flies to an area unless all of it can be seen already at a size that can be read.
    fn reveal(&mut self, area: Rect) {
        if area.is_empty() || self.size[0] == 0 {
            return;
        }
        let seen = self.camera.area(self.size);
        let share = |a: Nm, b: Nm| a as f64 / (b as f64).max(1.);
        let (is, all) = (area.max - area.min, seen.max - seen.min);
        let small = share(is.x, all.x).max(share(is.y, all.y)) < 0.04;
        if seen.contains(area.min) && seen.contains(area.max) && !small {
            return;
        }
        let least = f64::from(self.size[0].min(self.size[1]));
        let mut to = Camera::fit(area, self.size, least * 0.3, self.look.flipped);
        // A tiny part is not blown up to fill the view.
        to.scale = to.scale.min(60. * self.ratio / 1e6);
        self.fitted = false;
        self.fly(to, FLY);
    }

    /// Moves the camera on. True while it is still on its way.
    fn move_on(&mut self) -> bool {
        let Some(f) = &self.flight else { return false };
        let t = (f.at.elapsed().as_secs_f64() / f.time).min(1.);
        self.camera = between(&f.from, &f.to, 1. - (1. - t).powi(3));
        if t >= 1. {
            self.flight = None;
        }
        t < 1.
    }
}

/// Part of the way from one camera to another. Whatever both show in one place stays in that place on the way.
fn between(a: &Camera, b: &Camera, k: f64) -> Camera {
    if k >= 1. {
        return *b;
    }
    let scale = a.scale * (b.scale / a.scale).powf(k);
    let (near, far) = (1. / b.scale, 1. / a.scale);
    let along = if (b.scale / a.scale).ln().abs() < 1e-3 {
        k
    } else {
        (far - 1. / scale) / (far - near)
    };
    Camera {
        centre: [0, 1].map(|i| a.centre[i] + (b.centre[i] - a.centre[i]) * along),
        scale,
        flipped: b.flipped,
    }
}

impl Draw for BoardDraw {
    fn prepare(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        self.gpu = Some(Gpu {
            device: device.clone(),
            queue: queue.clone(),
            renderer: Renderer::new(device, queue, FORMAT),
            loaded: None,
            loading: None,
        });
    }

    fn draw(&mut self, frame: &mut Frame) -> bool {
        let ratio = f64::from(frame.scale);
        if self.ratio != ratio {
            let by = ratio / self.ratio;
            self.camera.scale *= by;
            if let Some(f) = &mut self.flight {
                f.from.scale *= by;
                f.to.scale *= by;
            }
            self.ratio = ratio;
        }
        let size = [frame.width, frame.height];
        if self.size != size {
            self.size = size;
            if self.fitted {
                (self.camera, self.flight) = (self.whole(), None);
            }
        }
        let flying = self.move_on();
        self.clock += self.drawn.elapsed().as_secs_f64().min(1. / 30.);
        self.drawn = Instant::now();

        let view = self.view();
        let Some(gpu) = &mut self.gpu else { return false };
        let waiting = gpu.load(&self.scene, &mut self.failed);
        let ready = gpu.loaded.as_ref().filter(|g| Arc::ptr_eq(&g.scene, &self.scene));
        let Some(scene) = ready else {
            clear(frame, view.theme.ground);
            return waiting;
        };
        let busy = gpu.renderer.draw(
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

impl Gpu {
    /// Copies a new scene to the graphics card on another thread, as a large one takes a while. True while it does.
    fn load(&mut self, scene: &Arc<Scene>, failed: &mut Option<String>) -> bool {
        if self.loaded.as_ref().is_some_and(|g| Arc::ptr_eq(&g.scene, scene)) || failed.is_some() {
            return false;
        }
        if self.loading.as_ref().is_none_or(|(s, _)| !Arc::ptr_eq(s, scene)) {
            let (send, receive) = channel();
            let (device, queue, copy) = (self.device.clone(), self.queue.clone(), scene.clone());
            std::thread::spawn(move || {
                // Nobody is waiting any more if another design was opened meanwhile.
                let _ = send.send(GpuScene::new(&device, &queue, copy));
            });
            self.loaded = None;
            self.loading = Some((scene.clone(), receive));
        }
        match self.loading.as_ref().map(|(_, r)| r.try_recv()) {
            Some(Ok(Ok(g))) => self.loaded = Some(g),
            Some(Ok(Err(e))) => *failed = Some(e.to_string()),
            Some(Err(TryRecvError::Disconnected)) => *failed = Some("The board could not be drawn.".into()),
            Some(Err(TryRecvError::Empty)) => return true,
            None => {}
        }
        self.loading = None;
        false
    }
}

fn clear(frame: &mut Frame, [r, g, b, a]: Colour) {
    let [r, g, b, a] = [r, g, b, a].map(f64::from);
    frame.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: frame.target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a }),
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    });
}

fn colour(c: Hsla) -> Colour {
    let c = Rgba::from(c);
    [c.r, c.g, c.b, c.a]
}

/// What the pointer is over, for the note beside it.
struct Under {
    name: String,
    about: String,
}

impl Workspace {
    fn board_theme(&self) -> Theme {
        let (t, b) = (&self.t, &self.design.board);
        let mut to = if t.dark { Theme::dark(b) } else { Theme::light(b) };
        to.ground = colour(t.ground);
        to.board = colour(if t.dark { t.field } else { t.float });
        to.grid = colour(t.frame);
        to.ink = colour(t.ink);
        to.faint = colour(t.ink3);
        to.gold = colour(t.gold);
        to.error = colour(t.err);
        to.action = colour(t.act);
        for (i, l) in self.design.facts.copper.iter().enumerate() {
            if let Some(c) = to.layers.get_mut(l.0 as usize) {
                *c = colour(self.layer_colour(i));
            }
        }
        to
    }

    fn board_look(&self, cx: &App) -> Look {
        let (s, d) = (&self.shows, &self.design);
        let near = if s.flipped { Side::Bottom } else { Side::Top };
        let on = |id| s.extras.contains(id);
        let layers = d.board.layers.iter().take(128).enumerate();
        let visible = layers.filter_map(|(i, l)| {
            let id = LayerId(i as u8);
            let show = match l.kind {
                LayerKind::Copper(_) => d.copper_at(id).and_then(|k| s.seen.get(k).copied()).unwrap_or(true),
                LayerKind::Edge => true,
                LayerKind::Silk => l.side == near && on("silk"),
                LayerKind::Courtyard => l.side == near && on("courtyard"),
                LayerKind::Fab => l.side == near && on("fab"),
                LayerKind::Mask => l.side == near && on("mask"),
                LayerKind::Paste => l.side == near && on("paste"),
                LayerKind::Adhesive | LayerKind::Margin | LayerKind::User => false,
            };
            show.then_some(id)
        });
        let selected = match &self.pick {
            Pick::Nothing | Pick::Net(_) => vec![],
            Pick::Tracks(l) => l.iter().map(|&i| Item::Track(i as u32)).collect(),
            Pick::Vias(l) => l.iter().map(|&i| Item::Via(i as u32)).collect(),
            Pick::Parts(l) => l.iter().map(|&i| Item::Footprint(i as u32)).collect(),
        };
        let [tracks, pads, vias, areas, dim] = s.strength;
        let usual = Strengths::default();
        let mut marks = vec![];
        if let Some((a, b, _)) = self.span().filter(|_| self.tool == "measure") {
            marks.push(Mark::Measure(a, b));
        }
        if let Some(Drag::Board {
            from,
            last,
            moved: true,
            button: MouseButton::Left,
            ..
        }) = &self.drag
        {
            marks.push(Mark::Box {
                area: Rect::around([self.on_board(*from, cx), self.on_board(*last, cx)]),
                touching: last.x < from.x,
            });
        }
        Look {
            visible: visible.collect(),
            active: d.facts.copper.get(s.layer).copied().unwrap_or(LayerId(0)),
            mode: match s.others {
                Others::Show => LayerMode::All,
                Others::Dim => LayerMode::Dim(dim),
                Others::Hide => LayerMode::Only,
            },
            strengths: Strengths {
                tracks,
                pads,
                vias,
                areas: areas * usual.areas,
                outlines: usual.outlines,
            },
            theme: Arc::new(self.board_theme()),
            grid: Some(Grid {
                step: mm(f64::from(s.grid)),
                origin: Point::ZERO,
                lines: false,
            }),
            names: on("names"),
            part_names: on("refs"),
            flipped: s.flipped,
            selected: Arc::new(selected),
            hovered: self.hovered,
            marks,
            still: cx.reduce_motion(),
        }
    }

    /// Changes how the board is drawn or looked at, and draws it again.
    pub fn board(&self, cx: &mut Context<Self>, f: impl FnOnce(&mut BoardDraw)) {
        self.board.update(cx, |b, cx| f(b.change(cx)));
    }

    /// Goes over to the design that is open now.
    pub fn board_opened(&mut self, cx: &mut Context<Self>) {
        (self.hovered, self.pointer, self.clicked, self.measure) = (None, None, None, None);
        self.lighting = None;
        let scene = self.design.scene.clone();
        self.board(cx, |b| {
            (b.scene, b.light, b.fitted, b.failed) = (scene, None, true, None);
            if b.size[0] > 0 {
                (b.camera, b.flight) = (b.whole(), None);
            }
        });
    }

    /// Lights the net that is selected, from the place that was clicked if there was one, and otherwise brings what
    /// is selected into view.
    pub fn show_pick(&mut self, from: Option<Point>, cx: &mut Context<Self>) {
        let scene = self.design.scene.clone();
        self.lighting = None;
        match self.picked_net().filter(|n| *n != NetId::NONE) {
            None => self.board(cx, |b| b.light = None),
            Some(n) => {
                let made = cx.background_spawn({
                    let scene = scene.clone();
                    async move { Arc::new(scene.light(&[n], from)) }
                });
                self.lighting = Some(cx.spawn(async move |this, cx| {
                    let light = made.await;
                    // The window may be gone by now.
                    let _ = this.update(cx, |this, cx| this.board(cx, |b| b.light = Some(light)));
                }));
            }
        }
        if from.is_some() {
            return;
        }
        let d = self.design.clone();
        if let [p, ..] = *self.picked_parts()
            && let Some(f) = d.board.footprints.get(p)
            && !f.pads.is_empty()
            && (f.side == Side::Bottom) != self.shows.flipped
        {
            self.turn_over(cx);
        }
        let mut area = Rect::EMPTY;
        let mut add = |i: Item| area = area.union(scene.item_bounds(i));
        match &self.pick {
            Pick::Nothing => {}
            Pick::Tracks(l) => l.iter().for_each(|&i| add(Item::Track(i as u32))),
            Pick::Vias(l) => l.iter().for_each(|&i| add(Item::Via(i as u32))),
            Pick::Parts(l) => l.iter().for_each(|&i| add(Item::Footprint(i as u32))),
            Pick::Net(n) => {
                let b = &d.board;
                (0..)
                    .zip(b.tracks.iter())
                    .filter(|t| t.1.net == *n)
                    .for_each(|t| add(Item::Track(t.0)));
                (0..)
                    .zip(b.vias.iter())
                    .filter(|v| v.1.net == *n)
                    .for_each(|v| add(Item::Via(v.0)));
                d.net(*n)
                    .pins
                    .iter()
                    .for_each(|&(p, k)| add(Item::Pad(p as u32, k as u32)));
            }
        }
        self.board(cx, |b| b.reveal(area));
    }

    pub fn turn_over(&mut self, cx: &mut Context<Self>) {
        self.shows.flipped = !self.shows.flipped;
        let last = self.shows.seen.len().saturating_sub(1);
        self.set_layer(if self.shows.flipped { last } else { 0 }, cx);
    }

    /// Where a place in the window is on the board's canvas.
    fn on_canvas(&self, at: gpui::Point<Pixels>) -> [f64; 2] {
        let r = self.shown.panes[1];
        [f64::from(f32::from(at.x) - r.x), f64::from(f32::from(at.y) - r.y)]
    }

    fn on_board(&self, at: gpui::Point<Pixels>, cx: &App) -> Point {
        self.board.read(cx).drawer().place(self.on_canvas(at))
    }

    /// The two ends being measured, and whether the second is placed. Until then it follows the pointer.
    fn span(&self) -> Option<(Point, Point, bool)> {
        let (a, b) = self.measure?;
        Some((a, b.or(self.pointer)?, b.is_some()))
    }

    /// The likeliest thing at a place that the filter lets through.
    fn thing_at(&self, at: Point, cx: &App) -> Option<Item> {
        let list = self.board.read(cx).drawer().pick(at);
        list.into_iter().map(owner).find(|i| self.lets(*i))
    }

    fn lets(&self, item: Item) -> bool {
        let [parts, pads, tracks, vias, areas] = self.shows.filter;
        match item {
            Item::Footprint(_) => parts,
            Item::Pad(..) => pads,
            Item::Track(_) => tracks,
            Item::Via(_) => vias,
            Item::Zone(_) | Item::PartZone(..) => areas && self.design.scene.net(item) != NetId::NONE,
            _ => false,
        }
    }

    /// What a click on something selects. A pad stands for its part first, and for its net once the part is selected.
    fn meant(&self, item: Item, net: bool) -> Pick {
        let on = self.design.scene.net(item);
        match item {
            Item::Track(i) => Pick::Tracks(vec![i as usize]),
            Item::Via(i) => Pick::Vias(vec![i as usize]),
            Item::Footprint(i) => Pick::Parts(vec![i as usize]),
            Item::Pad(i, _) => {
                let net = net || !self.shows.filter[0] || self.picked_parts().contains(&(i as usize));
                if net && on != NetId::NONE {
                    Pick::Net(on)
                } else {
                    Pick::Parts(vec![i as usize])
                }
            }
            _ if on != NetId::NONE => Pick::Net(on),
            _ => Pick::Nothing,
        }
    }

    fn board_click(&mut self, at: Point, add: bool, net: bool, cx: &mut Context<Self>) {
        if self.tool == "measure" {
            self.measure = match self.measure {
                Some((a, None)) => Some((a, Some(at))),
                _ => Some((at, None)),
            };
            cx.notify();
            return;
        }
        let pick = match self.thing_at(at, cx) {
            // Adding is always about parts and copper, never a whole net.
            Some(Item::Pad(i, _)) if add => Pick::Parts(vec![i as usize]),
            Some(i) => self.meant(i, net),
            None => Pick::Nothing,
        };
        if add && matches!(pick, Pick::Nothing | Pick::Net(_)) {
            return;
        }
        let pick = if add { joined(&self.pick, pick) } else { pick };
        self.clicked = Some(at);
        self.select(pick, false, cx);
        cx.notify();
    }

    /// Takes what is in a box: whole things when it was drawn to the right, and all it touches when to the left.
    fn board_box(&mut self, area: Rect, touching: bool, add: bool, cx: &mut Context<Self>) {
        let list = {
            let b = self.board.read(cx).drawer();
            b.scene.pick_box(&b.view(), area, touching)
        };
        // shortcut: a selection holds one kind of thing, so parts win over tracks and tracks over vias. Mixed ones
        // are needed once copper can be edited.
        let kind = |f: fn(Item) -> Option<u32>| -> Vec<usize> {
            let mut l: Vec<_> = list.iter().filter(|i| self.lets(**i)).filter_map(|i| f(*i)).collect();
            l.dedup();
            l.into_iter().map(|i| i as usize).collect()
        };
        let parts = kind(|i| if let Item::Footprint(i) = i { Some(i) } else { None });
        let tracks = kind(|i| if let Item::Track(i) = i { Some(i) } else { None });
        let vias = kind(|i| if let Item::Via(i) = i { Some(i) } else { None });
        let pick = match (parts.is_empty(), tracks.is_empty(), vias.is_empty()) {
            (false, ..) => Pick::Parts(parts),
            (_, false, _) => Pick::Tracks(tracks),
            (.., false) => Pick::Vias(vias),
            _ if add => return,
            _ => Pick::Nothing,
        };
        let pick = if add && self.pick != Pick::Nothing {
            merged(&self.pick, pick)
        } else {
            pick
        };
        self.clicked = Some(area.min);
        self.select(pick, false, cx);
    }

    /// The end of a press on the board: a click, a menu, a box, or nothing after the view was dragged.
    pub fn board_up(&mut self, drag: Drag, window: &mut Window, cx: &mut Context<Self>) {
        let Drag::Board {
            button,
            from,
            last,
            moved,
            add,
            net,
        } = drag
        else {
            return;
        };
        let at = self.on_board(from, cx);
        match (button, moved) {
            (MouseButton::Left, false) => self.board_click(at, add, net, cx),
            (MouseButton::Left, true) if self.tool == "select" => {
                let area = Rect::around([at, self.on_board(last, cx)]);
                self.board_box(area, last.x < from.x, add, cx);
            }
            (MouseButton::Right, false) => {
                if self.tool != "select" {
                    self.set_select(cx);
                    return;
                }
                let pick = self.thing_at(at, cx).map(|i| self.meant(i, net));
                if let Some(p) = pick.filter(|p| !holds(&self.pick, p)) {
                    self.clicked = Some(at);
                    self.select(p, false, cx);
                }
                self.canvas_menu(from.x.into(), from.y.into(), window, cx);
            }
            _ => {}
        }
    }

    /// Follows a press on the board. The left button draws a box and the others drag the view.
    pub fn board_drag(&mut self, at: gpui::Point<Pixels>, cx: &mut Context<Self>) {
        let place = self.on_board(at, cx);
        let Some(Drag::Board {
            button,
            from,
            last,
            moved,
            ..
        }) = &mut self.drag
        else {
            return;
        };
        let way = at - *from;
        *moved |= f32::from(way.x).hypot(f32::from(way.y)) > 4.;
        if !*moved {
            return;
        }
        let by = at - *last;
        *last = at;
        self.hovered = None;
        self.pointer = Some(place);
        if *button != MouseButton::Left {
            self.board(cx, |b| b.pan([f64::from(f32::from(by.x)), f64::from(f32::from(by.y))]));
        }
        cx.notify();
    }

    fn board_hover(&mut self, at: gpui::Point<Pixels>, cx: &mut Context<Self>) {
        if self.drag.is_some() {
            return;
        }
        let place = self.on_board(at, cx);
        self.pointer = Some(place);
        self.pointer_at = at;
        self.hovered = self.thing_at(place, cx).filter(|_| self.tool == "select");
        cx.notify();
    }

    fn under(&self) -> Option<Under> {
        let (d, u) = (&self.design, self.unit());
        if let Some((a, b, _)) = self.span().filter(|_| self.tool == "measure") {
            let by = b - a;
            return Some(Under {
                name: u.full(a.distance(b), 3),
                about: format!("{} across, {} down", u.show(by.x as f64, 3), u.show(by.y as f64, 3)),
            });
        }
        let item = self.hovered?;
        let net = d.net_name(d.scene.net(item));
        let (name, about) = match item {
            Item::Track(i) => {
                let t = d.board.tracks.get(i as usize)?;
                let about = format!("{}, {} wide", d.layer_name(t.layer), u.full(t.width as f64, 3));
                (net, about)
            }
            Item::Via(i) => {
                let v = d.board.vias.get(i as usize)?;
                (net, format!("Via, {}", u.full(v.size as f64, 2)))
            }
            Item::Pad(i, k) => {
                let f = d.board.footprints.get(i as usize)?;
                let number = &f.pads.get(k as usize)?.number;
                (format!("{} pin {number}", f.reference()), net)
            }
            Item::Footprint(i) => {
                let f = d.board.footprints.get(i as usize)?;
                (f.reference().to_owned(), f.value().to_owned())
            }
            _ => (net, "Copper area".to_owned()),
        };
        Some(Under { name, about })
    }

    /// The board, filling its pane, with everything the pointer does on it.
    pub fn board_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let look = self.board_look(cx);
        let radius = px(self.radius());
        self.board.update(cx, |b, cx| {
            b.set_radius(radius);
            if b.drawer().look != look {
                b.change(cx).look_at(look);
            }
        });
        let t = &self.t;
        let failed = self.board.read(cx).drawer().failed().map(str::to_owned);
        let note = self.under().filter(|_| self.pointer.is_some() && self.drag.is_none());
        let body = div()
            .id("board")
            .absolute()
            // Over the pane's own border, which is only seen when it has the focus.
            .inset(px(-2.))
            .cursor(if self.tool == "select" {
                CursorStyle::Arrow
            } else {
                CursorStyle::Crosshair
            })
            .child(self.board.clone())
            .children(failed.map(|why| {
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(t.ink2)
                    .child(why)
            }))
            .children(note.map(|n| self.pointer_note(n)));
        self.board_events(body, cx).into_any_element()
    }

    fn pointer_note(&self, n: Under) -> impl IntoElement + use<> {
        let t = &self.t;
        let body: Div = div()
            .px(px(9.))
            .py(px(5.))
            .rounded(px(8.))
            .bg(t.float)
            .shadow(t.lift())
            .whitespace_nowrap()
            .child(div().font_weight(FontWeight::SEMIBOLD).child(n.name))
            .when(!n.about.is_empty(), |s| {
                s.child(div().text_color(t.ink2).child(n.about))
            });
        gpui::deferred(
            anchored()
                .position(self.pointer_at)
                .offset(point(px(16.), px(18.)))
                .snap_to_window_with_margin(px(6.))
                .child(body),
        )
    }

    fn board_events(&self, body: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        let mut body = body;
        for button in [MouseButton::Left, MouseButton::Middle, MouseButton::Right] {
            body = body.on_mouse_down(
                button,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    this.hovered = None;
                    this.board(cx, |b| b.flight = None);
                    this.drag = Some(Drag::Board {
                        button,
                        from: e.position,
                        last: e.position,
                        moved: false,
                        add: e.modifiers.shift,
                        net: e.modifiers.secondary(cx),
                    });
                    cx.notify();
                }),
            );
        }
        body.on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| this.board_hover(e.position, cx)))
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                if !over && this.drag.is_none() {
                    (this.hovered, this.pointer) = (None, None);
                    cx.notify();
                }
            }))
            .on_scroll(cx.listener(|this, e: &ScrollEvent, _, cx| {
                let at = this.on_canvas(e.position);
                let zoom = e.modifiers.control || e.modifiers.platform;
                match e.delta {
                    // A trackpad moves the board and a wheel zooms it, unless a key says otherwise.
                    ScrollDelta::Pixels(d) if !zoom => {
                        this.board(cx, |b| b.pan([f64::from(f32::from(d.x)), f64::from(f32::from(d.y))]));
                    }
                    ScrollDelta::Pixels(d) => {
                        let by = f64::from(f32::from(d.y)).clamp(-120., 120.);
                        this.board(cx, |b| b.zoom_at(at, (by * 0.006).exp()));
                    }
                    ScrollDelta::Lines(d) => {
                        let by = f64::from(d.y).clamp(-4., 4.);
                        this.board(cx, |b| b.notch(at, (by * 0.3).exp()));
                    }
                }
                this.board_hover(e.position, cx);
            }))
            .on_pinch(cx.listener(|this, e: &PinchEvent, _, cx| {
                let at = this.on_canvas(e.position);
                this.board(cx, |b| b.zoom_at(at, f64::from(1. + e.delta).max(0.1)));
            }))
    }

    /// Moves the view by the keyboard. True when the key was one of those that do.
    pub fn board_key(&mut self, chord: &str, cx: &mut Context<Self>) -> bool {
        let step = match chord {
            "Left" => [40., 0.],
            "Right" => [-40., 0.],
            "Up" => [0., 40.],
            "Down" => [0., -40.],
            "PageUp" | "PageDown" => {
                let by = if chord == "PageUp" { 1.25 } else { 0.8 };
                self.board(cx, |b| b.notch(b.middle(), by));
                return true;
            }
            _ => return false,
        };
        self.board(cx, |b| b.pan(step));
        true
    }
}

/// A part's own texts stand for the part.
fn owner(i: Item) -> Item {
    match i {
        Item::Property(f, _) | Item::PartText(f, _) => Item::Footprint(f),
        i => i,
    }
}

/// What two selections hold, and how to make another of their kind.
type Lists<'a> = (&'a [usize], &'a [usize], fn(Vec<usize>) -> Pick);

/// `None` when they are of different kinds or hold no list.
fn lists<'a>(a: &'a Pick, b: &'a Pick) -> Option<Lists<'a>> {
    match (a, b) {
        (Pick::Parts(a), Pick::Parts(b)) => Some((a, b, Pick::Parts)),
        (Pick::Tracks(a), Pick::Tracks(b)) => Some((a, b, Pick::Tracks)),
        (Pick::Vias(a), Pick::Vias(b)) => Some((a, b, Pick::Vias)),
        _ => None,
    }
}

/// Everything in both, or only the second when they are different kinds of thing.
fn merged(old: &Pick, new: Pick) -> Pick {
    match lists(old, &new) {
        Some((a, b, make)) => {
            let have: std::collections::HashSet<_> = a.iter().collect();
            make(
                a.iter()
                    .chain(b.iter().filter(|i| !have.contains(i)))
                    .copied()
                    .collect(),
            )
        }
        None => new,
    }
}

/// The first without the second if it was in there, and with it if not.
fn joined(old: &Pick, new: Pick) -> Pick {
    if !holds(old, &new) {
        return merged(old, new);
    }
    match lists(old, &new) {
        Some((a, b, make)) => {
            let left: Vec<_> = a.iter().copied().filter(|i| !b.contains(i)).collect();
            if left.is_empty() { Pick::Nothing } else { make(left) }
        }
        None => Pick::Nothing,
    }
}

fn holds(all: &Pick, some: &Pick) -> bool {
    match lists(all, some) {
        Some((a, b, _)) => b.iter().all(|i| a.contains(i)),
        None => all == some,
    }
}

pub fn canvas(scene: Arc<Scene>, cx: &mut App) -> Entity<Canvas<BoardDraw>> {
    cx.new(|_| Canvas::new(BoardDraw::new(scene)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Modifiers, TestAppContext, VisualTestContext, size};

    #[test]
    fn a_flight_keeps_what_both_ends_show_in_place() {
        let size = [1600, 900];
        let a = Camera {
            centre: [5e6, 7e6],
            scale: 2e-5,
            flipped: false,
        };
        let pixel = [300., 640.];
        let mut b = a;
        b.zoom(pixel, size, 12.);
        let there = a.to_board(pixel, size);
        for k in [0., 0.2, 0.5, 0.9, 1.] {
            let c = between(&a, &b, k);
            let now = c.to_pixel(there, size);
            assert!((now[0] - pixel[0]).hypot(now[1] - pixel[1]) < 0.1, "{k}: {now:?}");
            assert!((c.scale - 2e-5 * 12f64.powf(k)).abs() < 1e-9);
        }
        // With the same zoom at both ends it slides.
        let c = between(
            &a,
            &Camera {
                centre: [9e6, 7e6],
                ..a
            },
            0.25,
        );
        assert_eq!(c.centre, [6e6, 7e6]);
    }

    #[test]
    fn a_shift_click_adds_and_takes_away() {
        let parts = |l: &[usize]| Pick::Parts(l.to_vec());
        assert_eq!(joined(&parts(&[1, 2]), parts(&[3])), parts(&[1, 2, 3]));
        assert_eq!(joined(&parts(&[1, 2]), parts(&[1])), parts(&[2]));
        assert_eq!(joined(&parts(&[1]), parts(&[1])), Pick::Nothing);
        assert_eq!(joined(&parts(&[1]), Pick::Vias(vec![1])), Pick::Vias(vec![1]));
        assert_eq!(merged(&parts(&[4, 1]), parts(&[1, 2])), parts(&[4, 1, 2]));
        assert!(holds(&parts(&[1, 2]), &parts(&[2])) && !holds(&Pick::Nothing, &parts(&[2])));
    }

    #[gpui::test]
    fn the_pointer_selects_moves_and_measures(cx: &mut TestAppContext) {
        let (view, cx) = crate::workspace::open(crate::example::design(), cx);
        cx.simulate_resize(size(px(1480.), px(872.)));
        view.update(cx, |this, cx| {
            this.shows.filter = [true; 5];
            // Not by its command, as the drawings would still be sliding when they are clicked.
            this.view = crate::workspace::View::Board;
            cx.notify();
        });
        cx.run_until_parked();
        // There is no graphics card in a test, so the canvas is told its size.
        let to = |this: &mut Workspace, cx: &mut Context<Workspace>| {
            let r = this.frame.panes[1];
            this.shown.panes[1] = r;
            this.board(cx, |b| {
                (b.size, b.ratio) = ([r.w as u32, r.h as u32], 1.);
                b.camera = b.whole();
            });
        };
        view.update(cx, to);
        let at = |view: &Entity<Workspace>, cx: &mut VisualTestContext, p: Point| {
            view.read_with(cx, |this, cx| {
                let b = this.board.read(cx).drawer();
                let [x, y] = b.camera.to_pixel(p, b.size);
                let r = this.shown.panes[1];
                point(px(r.x + x as f32), px(r.y + y as f32))
            })
        };
        let click = |cx: &mut VisualTestContext, p, held| {
            cx.simulate_mouse_move(p, None, held);
            cx.simulate_mouse_down(p, MouseButton::Left, held);
            cx.simulate_mouse_up(p, MouseButton::Left, held);
            cx.run_until_parked();
        };
        let none = Modifiers::default();

        // A pad gives its part, then its net, which lights up.
        let d = view.read_with(cx, |this, _| this.design.clone());
        let (part, pad) = d
            .facts
            .net_list
            .iter()
            .find_map(|n| d.net(*n).pins.first().copied())
            .unwrap();
        let f = &d.board.footprints[part];
        let place = f.place.apply(f.pads[pad].at);
        let p = at(&view, cx, place);
        click(cx, p, none);
        view.read_with(cx, |this, cx| {
            assert_eq!(this.pick, Pick::Parts(vec![part]));
            assert!(this.board.read(cx).drawer().light.is_none());
        });
        click(cx, p, none);
        view.read_with(cx, |this, cx| {
            assert_eq!(this.pick, Pick::Net(f.pads[pad].net));
            let light = this.board.read(cx).drawer().light.clone().unwrap();
            assert_eq!(light.nets, [f.pads[pad].net]);
        });

        // Nothing is outside the board. The view does not move by any of this.
        let still = view.read_with(cx, |this, cx| this.board.read(cx).drawer().camera);
        let edge = view.read_with(cx, |this, _| this.shown.panes[1]);
        click(cx, point(px(edge.x + 6.), px(edge.y + 60.)), none);
        view.read_with(cx, |this, cx| {
            assert_eq!(this.pick, Pick::Nothing);
            assert!(this.board.read(cx).drawer().light.is_none());
            assert_eq!(this.board.read(cx).drawer().camera, still);
        });

        // A box over everything, and with Shift a part taken out again.
        let (a, b) = (
            point(px(edge.x + 6.), px(edge.y + 6.)),
            point(px(edge.x + edge.w - 6.), px(edge.y + edge.h - 6.)),
        );
        let left = MouseButton::Left;
        cx.simulate_mouse_down(a, left, none);
        cx.simulate_mouse_move(p, left, none);
        cx.simulate_mouse_move(b, left, none);
        cx.simulate_mouse_up(b, left, none);
        cx.run_until_parked();
        let all = view.read_with(cx, |this, _| this.picked_parts().len());
        assert_eq!(all, d.board.footprints.len());
        let shift = Modifiers { shift: true, ..none };
        click(cx, p, shift);
        view.read_with(cx, |this, _| assert_eq!(this.picked_parts().len(), all - 1));

        // The right button drags the board along with the pointer, and opens no menu.
        let right = MouseButton::Right;
        cx.simulate_mouse_down(p, right, none);
        cx.simulate_mouse_move(p + point(px(20.), px(0.)), right, none);
        cx.simulate_mouse_move(p + point(px(50.), px(30.)), right, none);
        cx.simulate_mouse_up(p + point(px(50.), px(30.)), right, none);
        let now = at(&view, cx, place) - p;
        assert!(
            (f32::from(now.x) - 50.).abs() < 0.1 && (f32::from(now.y) - 30.).abs() < 0.1,
            "{now:?}"
        );
        view.read_with(cx, |this, _| assert!(this.over.is_none() && this.drag.is_none()));
        // Without a drag it opens one.
        cx.simulate_mouse_down(p, right, none);
        cx.simulate_mouse_up(p, right, none);
        view.read_with(cx, |this, _| assert!(this.over.is_some()));
        cx.simulate_keystrokes("escape");

        // Measuring takes two clicks, and Escape puts it away.
        view.update_in(cx, |this, window, cx| this.run("measure", window, cx));
        cx.run_until_parked();
        view.update(cx, to);
        for x in [10., 40.] {
            let p = at(&view, cx, Point::mm(x, 10.));
            click(cx, p, none);
        }
        view.read_with(cx, |this, _| {
            let (a, b) = this.measure.unwrap();
            assert!((a.distance(b.unwrap()) - 30e6).abs() < 1e5);
        });
    }

    /// Opens KiCad's own demos the way the app does. They come from `scripts/corpus.sh`.
    #[test]
    #[ignore]
    fn kicads_demos_open_from_any_of_their_files() {
        let home = std::env::var("HOME").unwrap();
        let root = std::env::var("ECAD_CORPUS").unwrap_or(format!("{home}/.cache/ecad-corpus"));
        let demos = std::path::Path::new(&root).join("kicad/demos");
        let feather = demos.join("royalblue54L_feather/RoyalBlue54L-Feather.kicad_sch");
        for kind in ["kicad_pro", "kicad_pcb", "kicad_sch"] {
            let start = Instant::now();
            let d = crate::design::open_design(&feather.with_extension(kind)).unwrap();
            println!("{kind} in {:.0} ms", start.elapsed().as_secs_f64() * 1000.);
            assert_eq!(d.name, "RoyalBlue54L-Feather");
            assert!(!d.facts.part_list.is_empty() && !d.schematic.instances.is_empty());
            assert_eq!(d.note, None);
        }
        // One with its end cut off still opens, and says so.
        let cut = std::env::temp_dir().join(format!("ecad-cut-{}.kicad_pcb", std::process::id()));
        let text = std::fs::read(feather.with_extension("kicad_pcb")).unwrap();
        std::fs::write(&cut, &text[..text.len() / 2]).unwrap();
        let d = crate::design::open_design(&cut);
        std::fs::remove_file(&cut).unwrap();
        let note = d.unwrap().note.unwrap();
        assert!(note.starts_with("Damaged in "), "{note}");
        for big in ["jetson-agx-thor-baseboard", "vme-wren"] {
            let folder = std::fs::read_dir(demos.join(big)).unwrap();
            let board = folder
                .filter_map(|f| Some(f.ok()?.path()))
                .find(|p| p.extension().is_some_and(|e| e == "kicad_pcb"))
                .unwrap();
            let start = Instant::now();
            let d = crate::design::open_design(&board).unwrap();
            println!(
                "{big} in {:.0} ms, {} tracks",
                start.elapsed().as_secs_f64() * 1000.,
                d.board.tracks.len()
            );
        }
        let missing = demos.join("royalblue54L_feather/nothing.kicad_pcb");
        assert!(crate::design::open_design(&missing).is_err());
        assert!(crate::design::open_design(&demos.join("CMakeLists.txt")).is_err());
    }
}
