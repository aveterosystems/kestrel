//! The board drawing: where it is looked at from, what it shows, and what the pointer does on it.

use std::{cell::RefCell, rc::Rc, sync::Arc};

use ecad_canvas::{Canvas, Draw, FORMAT, Frame, wgpu};
use ecad_model::{LayerId, LayerKind, LayerSet, NetId, Point, Rect, Side, mm};
use ecad_render::{
    GpuScene, Grid, Item, LayerMode, Light, Mark, Painting, Renderer, Scene, Strengths, Theme, View, three,
};
use gpui::{AnyElement, App, AppContext, Context, Entity, IntoElement, px};

use crate::{
    drawing::{Card, Eye, Loaded, On, Thing, Under, clear, colour},
    workspace::{Others, Pick, Workspace},
};

/// The most interface pixels a millimetre takes when something is brought into view.
pub const CLOSE: f64 = 60.;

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

/// What the 2D and 3D drawings of the board share on the graphics card.
#[derive(Default)]
pub struct Shared {
    scene: Loaded<Scene, Arc<GpuScene>>,
    /// Draws in 3D. The system can take seconds over it the first time ever, so it is begun before anyone asks.
    pub solid: Option<(wgpu::Device, Card<three::Renderer>)>,
}

impl Shared {
    pub fn prepare(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        if self.solid.as_ref().is_none_or(|s| s.0 != *device) {
            let (d, q) = (device.clone(), queue.clone());
            let made = Card::make(move || Ok(three::Renderer::new(&d, &q, FORMAT)));
            self.solid = Some((device.clone(), made));
        }
    }

    /// The board's scene on the graphics card, or on its way there.
    pub fn scene(&mut self, frame: &Frame, scene: &Arc<Scene>) -> &mut Card<Arc<GpuScene>> {
        let queue = frame.queue.clone();
        self.scene.get(frame.device, scene, move |device, scene| {
            let made = GpuScene::new(device, &queue, scene);
            made.map(Arc::new).map_err(|e| e.to_string())
        })
    }

    /// Why the board cannot be drawn, if it cannot.
    pub fn failed(&self) -> Option<&str> {
        self.scene.failed()
    }
}

pub type OnCard = Rc<RefCell<Shared>>;

/// Draws the board on a canvas.
pub struct BoardDraw {
    scene: Arc<Scene>,
    look: Look,
    /// What it changes to once the board has turned half way over.
    coming: Option<Look>,
    light: Option<Arc<Light>>,
    /// Results over the copper, while they are looked at.
    pub painting: Option<Arc<Painting>>,
    pub eye: Eye,
    renderer: Option<Renderer>,
    loaded: OnCard,
}

impl BoardDraw {
    pub fn new(scene: Arc<Scene>, loaded: OnCard) -> Self {
        let eye = Eye::new(scene.outline);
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
            coming: None,
            light: None,
            painting: None,
            eye,
            renderer: None,
            loaded,
        }
    }

    fn look_at(&mut self, look: Look) {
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
        let l = &self.look;
        View {
            camera: self.eye.camera(),
            width: self.eye.width(),
            pixel_ratio: self.eye.ratio() as f32,
            visible: l.visible,
            active: l.active,
            mode: l.mode,
            strengths: l.strengths,
            theme: l.theme.clone(),
            grid: l.grid,
            names: l.names,
            part_names: l.part_names,
            light: self.light.clone(),
            painting: self.painting.clone(),
            selected: l.selected.clone(),
            hovered: l.hovered,
            ratsnest: Arc::default(),
            marks: l.marks.clone(),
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

impl Workspace {
    pub fn board_theme(&self) -> Theme {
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

    pub fn picked_items(&self) -> Arc<Vec<Item>> {
        Arc::new(match &self.pick {
            Pick::Nothing | Pick::Net(_) | Pick::Drawn(_) => vec![],
            Pick::Tracks(l) => l.iter().map(|&i| Item::Track(i as u32)).collect(),
            Pick::Vias(l) => l.iter().map(|&i| Item::Via(i as u32)).collect(),
            Pick::Parts(l) => l.iter().map(|&i| Item::Footprint(i as u32)).collect(),
        })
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
        let [tracks, pads, vias, areas, dim] = s.strength;
        let usual = Strengths::default();
        let mut marks = vec![];
        if let Some((a, b, _)) = self.span().filter(|_| self.tool == "measure") {
            marks.push(Mark::Measure(a, b));
        }
        if let Some((area, touching)) = self.drag_box(On::Board, cx) {
            marks.push(Mark::Box { area, touching });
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
            selected: self.picked_items(),
            hovered: match self.hovered {
                Some(Thing::Board(i)) => Some(i),
                _ => None,
            },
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
        self.lighting = None;
        let scene = self.design.scene.clone();
        self.board(cx, |b| {
            b.eye.show(scene.outline);
            (b.scene, b.light, b.painting) = (scene, None, None);
        });
        self.solid_opened(cx);
    }

    /// Lights the net that is selected, from the place that was clicked if there was one, and otherwise brings what
    /// is selected into view.
    pub fn show_on_board(&mut self, from: Option<Point>, cx: &mut Context<Self>) {
        let scene = self.design.scene.clone();
        self.lighting = None;
        let nets = self.lit();
        if nets.is_empty() {
            self.light_up(None, cx);
        } else {
            let made = cx.background_spawn({
                let scene = scene.clone();
                async move { Arc::new(scene.light(&nets, from)) }
            });
            self.lighting = Some(cx.spawn(async move |this, cx| {
                let light = made.await;
                // The window may be gone by now.
                let _ = this.update(cx, |this, cx| this.light_up(Some(light), cx));
            }));
        }
        if from.is_some() {
            return;
        }
        let d = self.design.clone();
        if let [p, ..] = *self.picked_parts()
            && let Some(f) = d.board.footprints.get(p)
            && !f.pads.is_empty()
        {
            self.see_side(f.side == Side::Bottom, cx);
        }
        let mut area = Rect::EMPTY;
        let mut add = |i: Item| area = area.union(scene.item_bounds(i));
        match &self.pick {
            Pick::Nothing | Pick::Drawn(_) => {}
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
        self.board(cx, |b| b.eye.reveal(area, CLOSE));
        self.solid(cx, |s| s.eye.reveal(area));
    }

    fn light_up(&self, light: Option<Arc<Light>>, cx: &mut Context<Self>) {
        self.solid(cx, |s| s.light = light.clone());
        self.board(cx, |b| b.light = light);
    }

    /// Whether the drawing being worked on shows the bottom of the board.
    fn below(&self, cx: &App) -> bool {
        match self.active() {
            On::Solid => self.solid.read(cx).drawer().eye.below(),
            _ => self.shows.flipped,
        }
    }

    pub fn turn_over(&mut self, cx: &mut Context<Self>) {
        let below = !self.below(cx);
        self.see_side(below, cx);
    }

    /// Turns every drawing of the board to one side of it.
    fn see_side(&mut self, below: bool, cx: &mut Context<Self>) {
        if self.solid_on && self.solid.read(cx).drawer().eye.below() != below {
            self.solid(cx, |s| s.eye.turn_over());
        }
        if self.shows.flipped != below {
            self.shows.flipped = below;
            if self.solid_on && self.solid_at == 1 {
                // It is out of sight, so it does not have to be seen turning.
                self.board(cx, |b| b.eye.flip(below));
            }
            let last = self.shows.seen.len().saturating_sub(1);
            self.set_layer(if below { last } else { 0 }, cx);
        }
    }

    /// The two ends being measured, and whether the second is placed. Until then it follows the pointer.
    fn span(&self) -> Option<(Point, Point, bool)> {
        let (a, b) = self.measure?;
        Some((
            a,
            b.or(self.pointer.filter(|p| p.0 == On::Board).map(|p| p.1))?,
            b.is_some(),
        ))
    }

    /// The likeliest thing at a place that the filter lets through.
    pub fn thing_at(&self, at: Point, cx: &App) -> Option<Item> {
        let list = self.board.read(cx).drawer().pick(at);
        list.into_iter().map(owner).find(|i| self.lets(*i))
    }

    pub fn lets(&self, item: Item) -> bool {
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

    /// What a click on something, or on nothing, selects.
    pub fn board_meant(&self, thing: Option<Item>, net: bool) -> Pick {
        thing.map_or(Pick::Nothing, |i| self.meant(i, net))
    }

    pub fn board_click(&mut self, at: Point, thing: Option<Item>, add: bool, net: bool, cx: &mut Context<Self>) {
        if self.tool == "measure" {
            self.measure = match self.measure {
                Some((a, None)) => Some((a, Some(at))),
                _ => Some((at, None)),
            };
            cx.notify();
            return;
        }
        let pick = match thing {
            // Adding is always about parts and copper, never a whole net.
            Some(Item::Pad(i, _)) if add => Pick::Parts(vec![i as usize]),
            Some(i) => self.meant(i, net),
            None => Pick::Nothing,
        };
        if add && matches!(pick, Pick::Nothing | Pick::Net(_)) {
            return;
        }
        let pick = if add { self.pick.joined(pick) } else { pick };
        self.clicked = Some((On::Board, at));
        self.select(pick, false, cx);
    }

    /// Takes what is in a box: whole things when it was drawn to the right, and all it touches when to the left.
    pub fn board_box(&self, area: Rect, touching: bool, cx: &App) -> Pick {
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
        match (parts.is_empty(), tracks.is_empty(), vias.is_empty()) {
            (false, ..) => Pick::Parts(parts),
            (_, false, _) => Pick::Tracks(tracks),
            (.., false) => Pick::Vias(vias),
            _ => Pick::Nothing,
        }
    }

    /// How far it is between the two ends being measured.
    pub fn span_note(&self) -> Option<Under> {
        let u = self.unit();
        let (a, b, _) = self.span().filter(|_| self.tool == "measure")?;
        let by = b - a;
        Some(Under {
            name: u.full(a.distance(b), 3),
            about: format!("{} across, {} down", u.show(by.x as f64, 3), u.show(by.y as f64, 3)),
        })
    }

    pub fn under_on_board(&self, item: Item) -> Option<Under> {
        let (d, u) = (&self.design, self.unit());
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

    /// The board, filling its pane, with everything the pointer does on it. In 3D it lies over the flat drawing.
    pub fn board_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let solid = self.solid_view(1, cx);
        let on = self.on_pane(1);
        if let Some((view, true)) = solid {
            return self.drawing_view(on, vec![view], None, cx);
        }
        let look = self.board_look(cx);
        let radius = px(self.radius());
        self.board.update(cx, |b, cx| {
            b.set_radius(radius);
            if b.drawer().look != look {
                b.change(cx).look_at(look);
            }
        });
        let mut failed = self.loaded.borrow().failed().map(str::to_owned);
        if on == On::Solid {
            failed = failed.or(self.solid.read(cx).drawer().failed().map(str::to_owned));
        }
        let mut list = vec![self.board.clone().into_any_element()];
        list.extend(solid.map(|s| s.0));
        self.drawing_view(on, list, failed, cx)
    }
}

/// A part's own texts stand for the part.
pub fn owner(i: Item) -> Item {
    match i {
        Item::Property(f, _) | Item::PartText(f, _) => Item::Footprint(f),
        i => i,
    }
}

pub fn canvas(scene: Arc<Scene>, loaded: OnCard, cx: &mut App) -> Entity<Canvas<BoardDraw>> {
    cx.new(|_| Canvas::new(BoardDraw::new(scene, loaded)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext, point, size};
    use std::time::Instant;

    #[test]
    fn a_board_turning_over_changes_sides_half_way() {
        let mut b = BoardDraw::new(crate::example::design().scene, OnCard::default());
        let size = [800, 600];
        b.next(size, 1.);
        let below = |b: &BoardDraw| Look {
            flipped: true,
            active: LayerId(3),
            ..b.look.clone()
        };
        let look = below(&b);
        b.look_at(look.clone());
        assert!(b.next(size, 1.));
        assert_eq!((b.view().active, b.view().camera.flipped), (LayerId(0), false));
        // It is drawn again on the way, and even so it gets there.
        let from = Instant::now();
        let mut last = 1.;
        while !b.view().camera.flipped {
            assert!(from.elapsed().as_secs() < 5 && b.view().width <= last);
            last = b.view().width;
            b.look_at(look.clone());
            b.next(size, 1.);
        }
        assert_eq!(b.view().active, LayerId(3));
        while b.next(size, 1.) {
            assert!(from.elapsed().as_secs() < 5);
            b.look_at(look.clone());
        }
        assert_eq!((b.view().width, b.view().camera.flipped), (1., true));
        // With reduced motion it is over at once.
        b.look_at(Look {
            flipped: false,
            still: true,
            ..look
        });
        assert_eq!((b.view().width, b.view().camera.flipped), (1., false));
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
            this.move_view(On::Board, cx, |e| {
                e.next([r.w as u32, r.h as u32], 1.);
            });
        };
        view.update(cx, to);
        let at = |view: &Entity<Workspace>, cx: &mut VisualTestContext, p: Point| {
            view.read_with(cx, |this, cx| {
                let b = this.board.read(cx).drawer();
                let [x, y] = b.eye.on_canvas(p);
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
        let still = view.read_with(cx, |this, cx| this.board.read(cx).drawer().eye.camera());
        let edge = view.read_with(cx, |this, _| this.shown.panes[1]);
        click(cx, point(px(edge.x + 6.), px(edge.y + 60.)), none);
        view.read_with(cx, |this, cx| {
            assert_eq!(this.pick, Pick::Nothing);
            assert!(this.board.read(cx).drawer().light.is_none());
            assert_eq!(this.board.read(cx).drawer().eye.camera(), still);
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
        // The schematic alone has the parts and nets of the board, whose nets go by the same names.
        let full = crate::design::open_design(&feather).unwrap();
        let alone = crate::design::Design::new(ecad_model::Board::default(), full.schematic.clone());
        let names = |d: &crate::design::Design| -> std::collections::BTreeSet<String> {
            d.facts
                .net_list
                .iter()
                .map(|n| d.board.nets[n.0 as usize].name.to_string())
                .collect()
        };
        assert_eq!(names(&alone), names(&full));
        println!(
            "{} parts on the schematic, {} on the board",
            alone.facts.part_list.len(),
            full.facts.part_list.len()
        );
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
                "{big} in {:.0} ms, {} tracks, {} sheets",
                start.elapsed().as_secs_f64() * 1000.,
                d.board.tracks.len(),
                d.sheets.len()
            );
        }
        let missing = demos.join("royalblue54L_feather/nothing.kicad_pcb");
        assert!(crate::design::open_design(&missing).is_err());
        assert!(crate::design::open_design(&demos.join("CMakeLists.txt")).is_err());
    }
}
