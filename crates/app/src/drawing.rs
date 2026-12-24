//! What the board and the schematic share as drawings: the camera and how it moves, getting a scene onto the graphics
//! card, and following the pointer.

use std::{
    sync::{
        Arc,
        mpsc::{Receiver, TryRecvError, channel},
    },
    time::{Duration, Instant},
};

use ecad_canvas::{Frame, wgpu};
use ecad_model::{Nm, Point, Rect};
use ecad_render::{Camera, Colour};
use gpui::{
    AnyElement, App, Context, CursorStyle, Div, FontWeight, Hsla, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, ParentElement, PinchEvent, Pixels, Rgba, ScrollDelta, ScrollEvent, Styled, Window,
    anchored, div, point, prelude::*, px,
};

use crate::{
    board::owner,
    workspace::{Drag, Pick, View, Workspace},
};

/// Room left round a drawing that is fitted to its view, in interface pixels.
pub const MARGIN: f64 = 26.;
/// How close to something a click has to be, in interface pixels.
pub const NEAR: f64 = 4.;
/// Interface pixels in a millimetre at 100 %, as on paper at 96 to the inch.
const LIFE_SIZE: f64 = 96. / 25.4;
/// How long the view takes to fly somewhere, and to follow one notch of a wheel, in seconds.
pub const FLY: f64 = 0.42;
pub const NOTCH: f64 = 0.14;
/// And how long the board takes to turn over.
const TURN: f64 = 0.34;

/// Which of the drawings something is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum On {
    Sheet,
    Board,
    /// The board in 3D.
    Solid,
}

/// Something the pointer can be over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Thing {
    Board(ecad_render::Item),
    Sheet(ecad_nets::Item),
}

struct Flight {
    from: Camera,
    to: Camera,
    at: Instant,
    time: f64,
}

/// Where a drawing is looked at from.
pub struct Eye {
    camera: Camera,
    /// All there is to see, which fitting shows.
    all: Rect,
    /// All of it is in view, and stays so when the canvas changes size, until the user moves it.
    fitted: bool,
    flight: Option<Flight>,
    /// When it began to turn over, if it is doing so.
    turning: Option<Instant>,
    size: [u32; 2],
    /// Device pixels per interface pixel.
    ratio: f64,
    /// Reduced motion: the view is where it ends up at once.
    pub still: bool,
    /// Runs only while something moves, so that a change after a quiet minute still fades in.
    clock: f64,
    drawn: Instant,
}

impl Eye {
    pub fn new(all: Rect) -> Self {
        Self {
            camera: Camera::fit(all, [1000, 1000], MARGIN, false),
            all,
            fitted: true,
            flight: None,
            turning: None,
            size: [0; 2],
            ratio: 1.,
            still: false,
            clock: 0.,
            drawn: Instant::now(),
        }
    }

    pub fn camera(&self) -> Camera {
        self.camera
    }

    pub fn ratio(&self) -> f64 {
        self.ratio
    }

    /// The clock for whatever moves in the drawing itself. `None` for reduced motion.
    pub fn time(&self) -> Option<f64> {
        (!self.still).then_some(self.clock)
    }

    /// Size on screen compared with real life, or `None` before the canvas has a size.
    pub fn zoom(&self) -> Option<f64> {
        (self.size[0] > 0).then(|| self.camera.scale * 1e6 / self.ratio / LIFE_SIZE)
    }

    /// How far it has turned over, from 0 to 1.
    pub fn turned(&self) -> Option<f64> {
        self.turning.map(|t| (t.elapsed().as_secs_f64() / TURN).min(1.))
    }

    /// How wide the drawing looks as it turns over like a card. It is thinnest half way, when the sides change places.
    pub fn width(&self) -> f32 {
        let k = self.turned().unwrap_or(1.);
        let eased = if k < 0.5 {
            2. * k * k
        } else {
            1. - 2. * (1. - k).powi(2)
        };
        (std::f64::consts::PI * eased).cos().abs().max(0.03) as f32
    }

    /// Starts to turn over, or goes back if it is past half way. False if it should happen at once.
    pub fn turn_over(&mut self) -> bool {
        if self.still || self.size[0] == 0 {
            self.turning = None;
            return false;
        }
        let done = match self.turned() {
            Some(k) if k < 0.5 => k,
            Some(k) => 1. - k,
            None => 0.,
        };
        self.turning = Instant::now().checked_sub(Duration::from_secs_f64(done * TURN));
        self.turning.is_some()
    }

    /// Takes a canvas's size and moves on to the next picture. True while the view is on its way somewhere.
    pub fn next(&mut self, size: [u32; 2], ratio: f64) -> bool {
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
                (self.camera, self.flight) = (self.whole(), None);
            }
        }
        self.clock += self.drawn.elapsed().as_secs_f64().min(1. / 30.);
        self.drawn = Instant::now();

        if self.turned() == Some(1.) {
            self.turning = None;
        }
        let turning = self.turning.is_some();
        let Some(f) = &self.flight else { return turning };
        let t = (f.at.elapsed().as_secs_f64() / f.time).min(1.);
        self.camera = between(&f.from, &f.to, 1. - (1. - t).powi(3));
        if t >= 1. {
            self.flight = None;
        }
        t < 1. || turning
    }

    /// Looks at the other side, or back.
    pub fn flip(&mut self, flipped: bool) {
        self.camera.flipped = flipped;
        if let Some(f) = &mut self.flight {
            (f.from.flipped, f.to.flipped) = (flipped, flipped);
        }
    }

    /// Where it looks from once it has arrived.
    pub fn goal(&self) -> Camera {
        self.flight.as_ref().map_or(self.camera, |f| f.to)
    }

    /// Goes over to another drawing at once, with all of it in view.
    pub fn show(&mut self, all: Rect) {
        (self.all, self.fitted, self.flight) = (all, true, None);
        if self.size[0] > 0 {
            self.camera = self.whole();
        }
    }

    /// The same, but arriving from a little further away.
    pub fn arrive(&mut self, all: Rect) {
        self.show(all);
        if self.size[0] > 0 && !self.still {
            let to = self.camera;
            self.camera.scale *= 0.94;
            self.fly(to, FLY);
        }
    }

    fn pixel(&self, at: [f64; 2]) -> [f64; 2] {
        at.map(|v| v * self.ratio)
    }

    /// The place in the drawing under a pointer, counted in interface pixels from the canvas's corner.
    pub fn place(&self, at: [f64; 2]) -> Point {
        self.camera.to_board(self.pixel(at), self.size)
    }

    /// The other way round.
    #[cfg(test)]
    pub fn on_canvas(&self, p: Point) -> [f64; 2] {
        self.camera.to_pixel(p, self.size).map(|v| v / self.ratio)
    }

    /// How far from something a click may be, in device pixels.
    pub fn near(&self) -> f64 {
        NEAR * self.ratio
    }

    fn whole(&self) -> Camera {
        Camera::fit(self.all, self.size, MARGIN * self.ratio, self.camera.flipped)
    }

    fn fly(&mut self, to: Camera, time: f64) {
        if self.still || self.size[0] == 0 {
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

    /// Stops any flight where it is.
    fn halt(&mut self) {
        self.flight = None;
    }

    pub fn pan(&mut self, by: [f64; 2]) {
        (self.fitted, self.flight) = (false, None);
        self.camera.pan(self.pixel(by));
    }

    pub fn zoom_at(&mut self, at: [f64; 2], factor: f64) {
        (self.fitted, self.flight) = (false, None);
        self.camera.zoom(self.pixel(at), self.size, factor);
    }

    /// Glides to a zoom in steps. More steps before it gets there add up.
    fn notch(&mut self, at: [f64; 2], factor: f64) {
        let mut to = self.goal();
        to.zoom(self.pixel(at), self.size, factor);
        self.fitted = false;
        self.fly(to, NOTCH);
    }

    /// Flies to an area unless all of it can be seen already at a size that can be read. `most` is how many
    /// interface pixels a millimetre may take, so that a tiny part is not blown up to fill the view.
    pub fn reveal(&mut self, area: Rect, most: f64) {
        if area.is_empty() || self.size[0] == 0 {
            return;
        }
        let now = self.goal();
        let seen = now.area(self.size);
        let share = |a: Nm, b: Nm| a as f64 / (b as f64).max(1.);
        let (is, all) = (area.max - area.min, seen.max - seen.min);
        let small = share(is.x, all.x).max(share(is.y, all.y)) < 0.04;
        if seen.contains(area.min) && seen.contains(area.max) && !small {
            return;
        }
        let least = f64::from(self.size[0].min(self.size[1]));
        let mut to = Camera::fit(area, self.size, least * 0.3, self.camera.flipped);
        to.scale = to.scale.min(most * self.ratio / 1e6);
        self.fitted = false;
        self.fly(to, FLY);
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

/// Something made for the graphics card on another thread, as a large one takes a while.
pub enum Card<G> {
    Waiting(Receiver<Result<G, String>>),
    Here(G),
    Failed(String),
}

impl<G: Send + 'static> Card<G> {
    pub fn make(how: impl FnOnce() -> Result<G, String> + Send + 'static) -> Self {
        let (send, receive) = channel();
        std::thread::spawn(move || {
            // Nobody is waiting any more if something else was opened meanwhile.
            let _ = send.send(how());
        });
        Self::Waiting(receive)
    }

    /// Takes it over once it is made.
    pub fn poll(&mut self) {
        let Self::Waiting(r) = self else { return };
        *self = match r.try_recv() {
            Ok(Ok(g)) => Self::Here(g),
            Ok(Err(e)) => Self::Failed(e),
            Err(TryRecvError::Disconnected) => Self::Failed("This could not be drawn.".into()),
            Err(TryRecvError::Empty) => return,
        };
    }
}

/// The scene that is drawn, and what is on the graphics card for it.
pub struct Loaded<S, G>(Option<(wgpu::Device, Arc<S>, Card<G>)>);

impl<S, G> Default for Loaded<S, G> {
    fn default() -> Self {
        Self(None)
    }
}

impl<S: Send + Sync + 'static, G: Send + 'static> Loaded<S, G> {
    /// What there is for a scene. It is made when the scene is another one, or the graphics card.
    pub fn get(
        &mut self,
        device: &wgpu::Device,
        scene: &Arc<S>,
        make: impl FnOnce(&wgpu::Device, Arc<S>) -> Result<G, String> + Send + 'static,
    ) -> &mut Card<G> {
        let old = self.0.take().filter(|(d, s, _)| d == device && Arc::ptr_eq(s, scene));
        let (_, _, card) = self.0.insert(old.unwrap_or_else(|| {
            let (d, s) = (device.clone(), scene.clone());
            (device.clone(), scene.clone(), Card::make(move || make(&d, s)))
        }));
        card.poll();
        card
    }

    pub fn here(&self) -> Option<&G> {
        match &self.0 {
            Some((_, _, Card::Here(g))) => Some(g),
            _ => None,
        }
    }

    /// Why it cannot be drawn, if it cannot.
    pub fn failed(&self) -> Option<&str> {
        match &self.0 {
            Some((_, _, Card::Failed(why))) => Some(why),
            _ => None,
        }
    }
}

pub fn clear(frame: &mut Frame, [r, g, b, a]: Colour) {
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

pub fn colour(c: Hsla) -> Colour {
    let c = Rgba::from(c);
    [c.r, c.g, c.b, c.a]
}

/// What the pointer is over, for the note beside it.
pub struct Under {
    pub name: String,
    pub about: String,
}

fn pixels(p: gpui::Point<Pixels>) -> [f64; 2] {
    [p.x, p.y].map(|v| f64::from(f32::from(v)))
}

impl Workspace {
    /// Moves one of the flat drawings.
    pub fn move_view(&self, on: On, cx: &mut Context<Self>, f: impl FnOnce(&mut Eye)) {
        match on {
            On::Sheet => self.paper(cx, |b| f(&mut b.eye)),
            On::Board => self.board(cx, |b| f(&mut b.eye)),
            On::Solid => {}
        }
    }

    /// `None` for the board in 3D, which is looked at in another way.
    pub fn eye_of<'a>(&self, on: On, cx: &'a App) -> Option<&'a Eye> {
        match on {
            On::Sheet => Some(&self.paper.read(cx).drawer().eye),
            On::Board => Some(&self.board.read(cx).drawer().eye),
            On::Solid => None,
        }
    }

    pub fn pan_view(&self, on: On, by: [f64; 2], cx: &mut Context<Self>) {
        match on {
            On::Solid => self.solid(cx, |s| s.eye.pan(by)),
            _ => self.move_view(on, cx, |e| e.pan(by)),
        }
    }

    /// Zooms about a place on the canvas, in a step that glides or at once.
    fn zoom_view(&self, on: On, at: [f64; 2], factor: f64, step: bool, cx: &mut Context<Self>) {
        match on {
            On::Solid => self.solid(cx, |s| s.zoom_at(at, factor, step)),
            _ if step => self.move_view(on, cx, |e| e.notch(at, factor)),
            _ => self.move_view(on, cx, |e| e.zoom_at(at, factor)),
        }
    }

    /// The area of the window a drawing is in.
    fn pane_of(&self, on: On) -> usize {
        match on {
            On::Sheet => 0,
            On::Board => 1,
            On::Solid => self.solid_at,
        }
    }

    /// Which drawing an area of the window shows.
    pub fn on_pane(&self, i: usize) -> On {
        match i {
            _ if self.solid_on && self.solid_at == i => On::Solid,
            0 => On::Sheet,
            _ => On::Board,
        }
    }

    /// The drawing that commands go to.
    pub fn active(&self) -> On {
        let twin = self.view == View::Split && self.set.layout.twin;
        self.on_pane(usize::from(!self.sheet_active() && !(twin && self.on_sheet)))
    }

    /// Where a place in the window is on a drawing's canvas.
    pub fn on_canvas(&self, on: On, at: gpui::Point<Pixels>) -> [f64; 2] {
        let r = self.shown.panes[self.pane_of(on)];
        let [x, y] = pixels(at);
        [x - f64::from(r.x), y - f64::from(r.y)]
    }

    /// Where on the drawing that is. In 3D there may be nothing there.
    pub fn spot(&self, on: On, at: gpui::Point<Pixels>, cx: &App) -> Option<Point> {
        let at = self.on_canvas(on, at);
        match self.eye_of(on, cx) {
            Some(eye) => Some(eye.place(at)),
            None => self.solid.read(cx).drawer().hit(at).map(|h| h.1),
        }
    }

    /// The box being drawn on this drawing, and whether it takes what it only touches.
    pub fn drag_box(&self, on: On, cx: &App) -> Option<(Rect, bool)> {
        match &self.drag {
            Some(Drag::Drawing {
                on: here,
                from,
                last,
                moved: true,
                button: MouseButton::Left,
                ..
            }) if *here == on => {
                let area = Rect::around([self.spot(on, *from, cx)?, self.spot(on, *last, cx)?]);
                Some((area, last.x < from.x))
            }
            _ => None,
        }
    }

    /// The end of a press on a drawing: a click, a menu, a box, or nothing after the view was dragged.
    pub fn drawing_up(&mut self, drag: Drag, window: &mut Window, cx: &mut Context<Self>) {
        let Drag::Drawing {
            on,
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
        if on == On::Solid && moved {
            return;
        }
        let at = self.spot(on, from, cx);
        match (button, moved, at) {
            (MouseButton::Left, false, _) if self.view == View::Simulate => {
                let thing = self.thing_under(on, from, cx);
                self.sim_click(thing, cx);
            }
            // There is nothing to select or change on results.
            (MouseButton::Left | MouseButton::Right, ..) if self.view == View::Simulate => {}
            (MouseButton::Left, false, None) if !add => self.select(Pick::Nothing, false, cx),
            (MouseButton::Left, false, Some(at)) => match on {
                On::Sheet => self.sheet_click(at, add, net, cx),
                On::Board | On::Solid => {
                    let thing = self.thing_under(on, from, cx);
                    self.board_click(at, thing, add, net, cx);
                }
            },
            (MouseButton::Left, true, Some(at)) if self.tool == "select" => {
                let Some(end) = self.spot(on, last, cx) else { return };
                let area = Rect::around([at, end]);
                let touching = last.x < from.x;
                let pick = match on {
                    On::Sheet => self.sheet_box(area, touching, cx),
                    On::Board | On::Solid => self.board_box(area, touching, cx),
                };
                if add && pick == Pick::Nothing {
                    return;
                }
                let pick = if add && self.pick != Pick::Nothing {
                    self.pick.merged(pick)
                } else {
                    pick
                };
                self.clicked = Some((on, area.min));
                self.select(pick, false, cx);
            }
            (MouseButton::Right, false, at) => {
                if self.tool != "select" {
                    self.set_select(cx);
                    return;
                }
                let pick = match (on, at) {
                    (On::Sheet, Some(at)) => self.sheet_meant(at, net, cx),
                    _ => self.board_meant(self.thing_under(on, from, cx), net),
                };
                if pick != Pick::Nothing && !self.pick.holds(&pick) {
                    // The board in 3D is the same board, so its places count for both.
                    self.clicked = at.map(|at| (if on == On::Solid { On::Board } else { on }, at));
                    self.select(pick, false, cx);
                }
                self.canvas_menu(from.x.into(), from.y.into(), window, cx);
            }
            _ => {}
        }
    }

    /// The likeliest thing on the board at a place in the window.
    fn thing_under(&self, on: On, at: gpui::Point<Pixels>, cx: &App) -> Option<ecad_render::Item> {
        match on {
            On::Solid => {
                let hit = self.solid.read(cx).drawer().hit(self.on_canvas(on, at))?;
                hit.0.map(owner).filter(|i| self.lets(*i))
            }
            _ => self.thing_at(self.spot(on, at, cx)?, cx),
        }
    }

    /// Follows a press on a drawing. The left button draws a box and the others drag the view. In 3D the left one
    /// turns the board, and so does the right one with Shift.
    pub fn drawing_drag(&mut self, at: gpui::Point<Pixels>, cx: &mut Context<Self>) {
        let Some(Drag::Drawing {
            on,
            button,
            from,
            last,
            moved,
            add: shift,
            ..
        }) = &mut self.drag
        else {
            return;
        };
        let (on, button, shift) = (*on, *button, *shift);
        let way = at - *from;
        *moved |= f32::from(way.x).hypot(f32::from(way.y)) > 4.;
        if !*moved {
            return;
        }
        let by = at - *last;
        *last = at;
        self.hovered = None;
        if on == On::Solid && (button == MouseButton::Left || shift) {
            self.solid(cx, |s| s.eye.turn(pixels(by)));
        } else if button != MouseButton::Left {
            self.pan_view(on, pixels(by), cx);
        }
        self.pointer = self.spot(on, at, cx).map(|p| (on, p));
        cx.notify();
    }

    fn drawing_hover(&mut self, on: On, at: gpui::Point<Pixels>, cx: &mut Context<Self>) {
        if self.drag.is_some() {
            return;
        }
        let place = self.spot(on, at, cx);
        self.pointer = place.map(|p| (on, p));
        self.pointer_at = at;
        self.hovered = match (on, place) {
            (On::Sheet, Some(place)) => self.sheet_thing(place, cx).map(Thing::Sheet),
            _ => self.thing_under(on, at, cx).map(Thing::Board),
        }
        .filter(|_| self.tool == "select");
        cx.notify();
    }

    fn under(&self) -> Option<Under> {
        if self.view == View::Simulate {
            return self.sim_note();
        }
        match self.hovered {
            Some(Thing::Sheet(i)) => self.under_on_sheet(i),
            Some(Thing::Board(i)) => self.under_on_board(i),
            None => self.span_note(),
        }
    }

    /// Canvases filling a pane, one over the other, with everything the pointer does on it.
    pub fn drawing_view(
        &self,
        on: On,
        canvases: Vec<AnyElement>,
        failed: Option<String>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = &self.t;
        let here = self.pointer.is_some_and(|p| p.0 == on) && self.drag.is_none();
        let note = self.under().filter(|_| here);
        let mut body = div()
            .id("canvas")
            .absolute()
            // Over the pane's own border, which is only seen when it has the focus.
            .inset(px(-2.))
            .cursor(if self.tool == "select" {
                CursorStyle::Arrow
            } else {
                CursorStyle::Crosshair
            })
            .children(canvases)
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
        for button in [MouseButton::Left, MouseButton::Middle, MouseButton::Right] {
            body = body.on_mouse_down(
                button,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    this.hovered = None;
                    if on == On::Sheet && button == MouseButton::Left && e.click_count == 2 && this.enter_at(e, cx) {
                        return;
                    }
                    match on {
                        On::Solid => {
                            let at = this.on_canvas(on, e.position);
                            this.solid(cx, |s| s.grab(at));
                        }
                        _ => this.move_view(on, cx, Eye::halt),
                    }
                    this.drag = Some(Drag::Drawing {
                        on,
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
        body.on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| this.drawing_hover(on, e.position, cx)))
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                if !over && this.drag.is_none() && this.pointer.is_some_and(|p| p.0 == on) {
                    (this.hovered, this.pointer) = (None, None);
                    cx.notify();
                }
            }))
            .on_scroll(cx.listener(move |this, e: &ScrollEvent, _, cx| {
                let at = this.on_canvas(on, e.position);
                let zoom = e.modifiers.control || e.modifiers.platform;
                match e.delta {
                    // A trackpad moves the drawing and a wheel zooms it, unless a key says otherwise.
                    ScrollDelta::Pixels(d) if !zoom => this.pan_view(on, pixels(d), cx),
                    ScrollDelta::Pixels(d) => {
                        let by = f64::from(f32::from(d.y)).clamp(-120., 120.);
                        this.zoom_view(on, at, (by * 0.006).exp(), false, cx);
                    }
                    ScrollDelta::Lines(d) => {
                        let by = f64::from(d.y).clamp(-4., 4.);
                        this.zoom_view(on, at, (by * 0.3).exp(), true, cx);
                    }
                }
                this.drawing_hover(on, e.position, cx);
            }))
            .on_pinch(cx.listener(move |this, e: &PinchEvent, _, cx| {
                let at = this.on_canvas(on, e.position);
                this.zoom_view(on, at, f64::from(1. + e.delta).max(0.1), false, cx);
            }))
            .into_any_element()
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

    /// Moves a view by the keyboard. True when the key was one of those that do.
    pub fn drawing_key(&mut self, on: On, chord: &str, cx: &mut Context<Self>) -> bool {
        let step = match chord {
            "Left" => [40., 0.],
            "Right" => [-40., 0.],
            "Up" => [0., 40.],
            "Down" => [0., -40.],
            "PageUp" | "PageDown" => {
                let by = if chord == "PageUp" { 1.25 } else { 0.8 };
                let r = self.shown.panes[self.pane_of(on)];
                self.zoom_view(on, [r.w, r.h].map(|v| f64::from(v) / 2.), by, true, cx);
                return true;
            }
            _ => return false,
        };
        self.pan_view(on, step, cx);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let to = Camera {
            centre: [9e6, 7e6],
            ..a
        };
        assert_eq!(between(&a, &to, 0.25).centre, [6e6, 7e6]);
    }

    #[test]
    fn a_fitted_view_stays_fitted_until_it_is_moved() {
        let mut e = Eye::new(Rect::around([Point::ZERO, Point::mm(100., 50.)]));
        e.still = true;
        e.next([1000, 600], 2.);
        let whole = e.camera;
        assert_eq!(whole.centre, [50e6, 25e6]);
        e.next([500, 300], 2.);
        assert!(e.camera.scale < whole.scale);
        e.pan([10., 0.]);
        let moved = e.camera;
        e.next([1000, 600], 2.);
        assert_eq!(e.camera, moved);
        // Something already in view and large enough stays where it is, and the rest is brought in.
        e.fit();
        e.reveal(Rect::around([Point::mm(10., 10.), Point::mm(20., 20.)]), 60.);
        assert_eq!(e.camera, whole);
        e.reveal(Rect::around([Point::mm(200., 10.), Point::mm(201., 11.)]), 60.);
        assert_eq!(e.camera.centre, [200.5e6, 10.5e6]);
        assert!((e.camera.scale - 60. * 2. / 1e6).abs() < 1e-12);
    }

    #[test]
    fn turning_over_can_be_taken_back_on_the_way() {
        let mut e = Eye::new(Rect::around([Point::ZERO, Point::mm(100., 50.)]));
        assert!(!e.turn_over(), "there is nothing to see yet");
        e.next([1000, 600], 2.);
        let gone = |e: &mut Eye, k: f64| e.turning = Instant::now().checked_sub(Duration::from_secs_f64(k * TURN));
        assert_eq!(e.width(), 1.);
        assert!(e.turn_over() && e.next([1000, 600], 2.));
        gone(&mut e, 0.5);
        assert!(e.width() < 0.1);
        // Past half way it goes back from where it is.
        gone(&mut e, 0.8);
        let was = e.width();
        assert!(e.turn_over() && (e.width() - was).abs() < 0.05 && e.turned().is_some_and(|k| k < 0.3));
        gone(&mut e, 1.);
        assert!(!e.next([1000, 600], 2.) && e.width() == 1.);
        e.still = true;
        assert!(!e.turn_over());
    }
}
