//! The schematic drawing: what it shows, and what the pointer does on it. A click selects the part or the net behind a
//! symbol or a wire, so the board follows, and the other way round.

use std::sync::Arc;

use ecad_canvas::{Canvas, Draw, FORMAT, Frame, wgpu};
use ecad_model::{NetId, Nm, Point, Rect};
use ecad_nets::{Item, Net, Owner, Page, pins, property, unescape};
use ecad_render::{GpuSheet, Grid, Mark, SheetLight, SheetRenderer, SheetScene, SheetTheme, SheetView};
use gpui::{AnyElement, App, AppContext, Context, Entity, IntoElement, MouseDownEvent, px};

use crate::{
    design::net_short,
    drawing::{Card, Eye, Loaded, On, Thing, Under, clear, colour},
    workspace::{Pick, View, Workspace},
};

/// The grid schematics are drawn on: 50 mil.
pub const GRID: Nm = 1_270_000;
/// The most interface pixels a millimetre takes when something is brought into view.
const CLOSE: f64 = 9.;

/// Everything on show that does not move by itself.
#[derive(Clone, PartialEq)]
struct Look {
    theme: Arc<SheetTheme>,
    selected: Arc<Vec<Item>>,
    hovered: Option<Item>,
    marks: Vec<Mark>,
}

/// Draws one use of a sheet on a canvas.
pub struct SheetDraw {
    scene: Option<Arc<SheetScene>>,
    look: Look,
    light: Option<Arc<SheetLight>>,
    pub eye: Eye,
    renderer: Option<SheetRenderer>,
    loaded: Loaded<SheetScene, GpuSheet>,
}

impl SheetDraw {
    fn view(&self) -> SheetView {
        let l = &self.look;
        SheetView {
            camera: self.eye.camera(),
            pixel_ratio: self.eye.ratio() as f32,
            theme: l.theme.clone(),
            grid: Some(Grid {
                step: GRID,
                origin: Point::ZERO,
                lines: false,
            }),
            light: self.light.clone(),
            selected: l.selected.clone(),
            hovered: l.hovered,
            marks: l.marks.clone(),
            time: self.eye.time(),
        }
    }
}

impl Draw for SheetDraw {
    fn prepare(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        self.renderer = Some(SheetRenderer::new(device, queue, FORMAT));
    }

    fn draw(&mut self, frame: &mut Frame) -> bool {
        let size = [frame.width, frame.height];
        let flying = self.eye.next(size, frame.scale.into());
        let view = self.view();
        let (Some(renderer), Some(scene)) = (&mut self.renderer, &self.scene) else {
            clear(frame, view.theme.ground);
            return false;
        };
        let card = self.loaded.get(frame.device, scene, |device, scene| {
            GpuSheet::new(device, scene).map_err(|e| e.to_string())
        });
        let sheet = match card {
            Card::Here(sheet) => sheet,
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
            sheet,
            &view,
        );
        busy || flying
    }
}

impl Workspace {
    /// Changes how the schematic is drawn or looked at, and draws it again.
    pub fn paper(&self, cx: &mut Context<Self>, f: impl FnOnce(&mut SheetDraw)) {
        self.paper.update(cx, |b, cx| f(b.change(cx)));
    }

    fn sheet_scene(&self) -> Option<&Arc<SheetScene>> {
        self.design.sheets.get(self.sheet)?.as_ref()
    }

    fn page(&self) -> Option<Page<'_>> {
        Page::new(&self.design.schematic, self.sheet)
    }

    /// Goes over to another sheet, with all of it in view.
    pub fn set_sheet(&mut self, i: usize, cx: &mut Context<Self>) {
        self.sheet = i;
        let scene = self.sheet_scene().cloned();
        let now = self.paper.read(cx).drawer().scene.as_ref();
        if now.map(Arc::as_ptr) == scene.as_ref().map(Arc::as_ptr) {
            return;
        }
        if matches!(self.hovered, Some(Thing::Sheet(_))) {
            self.hovered = None;
        }
        self.mark = self.mark.filter(|m| m.0 != On::Sheet);
        self.paper(cx, |b| {
            b.eye.arrive(whole(scene.as_deref()));
            b.scene = scene;
        });
        self.light_sheet(None, cx);
        cx.notify();
    }

    /// The same, making sure that the schematic can be seen.
    pub fn show_sheet(&mut self, i: usize, cx: &mut Context<Self>) {
        self.set_sheet(i, cx);
        let seen = self.view == View::Schematic || (self.view == View::Split && !self.set.layout.twin);
        if !seen {
            self.set.layout.twin = false;
            self.set_view(View::Split, cx);
        }
        cx.notify();
    }

    pub fn parent_sheet(&self) -> Option<usize> {
        self.design.schematic.instances.get(self.sheet)?.parent
    }

    /// The selected net under its name in the schematic, or whatever wires and buses are selected there.
    fn lit_on_sheet(&self) -> Vec<Net> {
        let d = &self.design;
        match &self.pick {
            Pick::Drawn(l) => {
                let on = l.iter().filter_map(|&(at, i)| d.nets.net(at as usize, i));
                on.flat_map(|n| std::iter::once(n).chain(d.nets.members(n).iter().copied()))
                    .collect()
            }
            _ => {
                let names = self.lit().into_iter().filter_map(|n| d.board.nets.get(n.0 as usize));
                names.filter_map(|n| d.nets.named(&n.name)).collect()
            }
        }
    }

    fn light_sheet(&self, from: Option<Point>, cx: &mut Context<Self>) {
        let nets = self.lit_on_sheet();
        let scene = self.sheet_scene().filter(|_| !nets.is_empty());
        let light = scene.map(|s| Arc::new(s.light(&nets, from)));
        self.paper(cx, |b| b.light = light);
    }

    /// Lights the net that is selected, from the place that was clicked if there was one, and otherwise brings what
    /// is selected into view.
    pub fn show_on_sheet(&mut self, from: Option<Point>, cx: &mut Context<Self>) {
        self.light_sheet(from, cx);
        let Some(scene) = self.sheet_scene().filter(|_| from.is_none()) else {
            return;
        };
        let mut area = Rect::EMPTY;
        let mut add = |i: Item| area = area.union(scene.item_bounds(i));
        self.picked_symbols().into_iter().for_each(&mut add);
        for n in self.lit_on_sheet() {
            let here = self.design.nets.items(n).iter().filter(|i| i.0 as usize == self.sheet);
            here.for_each(|i| add(i.1));
        }
        self.paper(cx, |b| b.eye.reveal(area, CLOSE));
    }

    /// What is selected on this sheet.
    fn picked_symbols(&self) -> Vec<Item> {
        let d = &self.design;
        match &self.pick {
            Pick::Parts(l) => l
                .iter()
                .filter_map(|&i| d.facts.symbols.get(d.board.footprints.get(i)?.reference()))
                .flatten()
                .filter(|s| s.0 == self.sheet)
                .map(|s| Item::Symbol(s.1))
                .collect(),
            Pick::Drawn(l) => l.iter().filter(|i| i.0 as usize == self.sheet).map(|i| i.1).collect(),
            _ => vec![],
        }
    }

    /// The likeliest thing at a place that can be selected.
    pub fn sheet_thing(&self, at: Point, cx: &App) -> Option<Item> {
        let b = self.paper.read(cx).drawer();
        let list = b.scene.as_ref()?.pick(&b.view(), at, b.eye.near());
        // A part's own texts stand for the part.
        let owner = |i| if let Item::Field(s, _) = i { Item::Symbol(s) } else { i };
        list.into_iter()
            .map(owner)
            .find(|i| !matches!(i, Item::Text(_) | Item::Shape(_)))
    }

    /// The part behind a symbol of this sheet.
    fn part_at(&self, symbol: u32) -> Option<usize> {
        let page = self.page()?;
        let y = page.sheet().symbols.get(symbol as usize)?;
        self.design.facts.part_of.get(page.reference(y)).copied()
    }

    fn net_at(&self, item: Item) -> Option<NetId> {
        let n = self.sheet_scene()?.net(item)?;
        let net = self.design.facts.net_of.get(n.0 as usize).copied();
        net.filter(|n| *n != NetId::NONE)
    }

    /// What a click on something selects. As on the board, a pin stands for its part first, and for its net once the
    /// part is selected.
    fn drawn_meant(&self, item: Item, net: bool) -> Pick {
        let on = self.net_at(item).map(Pick::Net);
        let alone = || Pick::Drawn(vec![(self.sheet as u32, item)]);
        match item {
            Item::Symbol(i) | Item::Pin(i, _) => {
                let part = self.part_at(i);
                let picked = part.is_some_and(|p| self.picked_parts().contains(&p));
                match (part, on) {
                    (_, Some(on)) if matches!(item, Item::Pin(..)) && (net || picked) => on,
                    (Some(p), _) => Pick::Parts(vec![p]),
                    // A power symbol is its net.
                    (None, on) => on.unwrap_or_else(alone),
                }
            }
            _ => on.unwrap_or_else(alone),
        }
    }

    pub fn sheet_meant(&self, at: Point, net: bool, cx: &App) -> Pick {
        self.sheet_thing(at, cx)
            .map_or(Pick::Nothing, |i| self.drawn_meant(i, net))
    }

    pub fn sheet_click(&mut self, at: Point, add: bool, net: bool, cx: &mut Context<Self>) {
        let pick = match self.sheet_thing(at, cx) {
            // Adding is always about parts, never a whole net.
            Some(Item::Pin(i, _)) if add => self.drawn_meant(Item::Symbol(i), false),
            Some(i) => self.drawn_meant(i, net),
            None => Pick::Nothing,
        };
        if add && matches!(pick, Pick::Nothing | Pick::Net(_)) {
            return;
        }
        let pick = if add { self.pick.joined(pick) } else { pick };
        self.clicked = Some((On::Sheet, at));
        self.select(pick, false, cx);
    }

    /// What is in a box: parts if there are any, and otherwise the child sheets.
    pub fn sheet_box(&self, area: Rect, touching: bool, _: &App) -> Pick {
        let list = self.sheet_scene().map_or(vec![], |s| s.pick_box(area, touching));
        let mut parts: Vec<usize> = list
            .iter()
            .filter_map(|i| {
                if let Item::Symbol(i) = i {
                    self.part_at(*i)
                } else {
                    None
                }
            })
            .collect();
        parts.sort_unstable();
        parts.dedup();
        if !parts.is_empty() {
            return Pick::Parts(parts);
        }
        let here = self.sheet as u32;
        let sheets: Vec<_> = list
            .into_iter()
            .filter(|i| matches!(i, Item::Sheet(_)))
            .map(|i| (here, i))
            .collect();
        if sheets.is_empty() {
            Pick::Nothing
        } else {
            Pick::Drawn(sheets)
        }
    }

    /// Opens the child sheet under the pointer. True when there was one.
    pub fn enter_at(&mut self, e: &MouseDownEvent, cx: &mut Context<Self>) -> bool {
        let Some(at) = self.spot(On::Sheet, e.position, cx) else {
            return false;
        };
        let child = match self.sheet_thing(at, cx) {
            Some(Item::Sheet(i) | Item::SheetPin(i, _)) => self.design.child(self.sheet, i),
            _ => None,
        };
        let Some(child) = child else { return false };
        if matches!(self.pick, Pick::Drawn(_)) {
            self.select(Pick::Nothing, true, cx);
        }
        self.set_sheet(child, cx);
        true
    }

    /// The name of what is on the schematic, and a line about it.
    fn drawn_name(&self, at: usize, item: Item) -> Option<(String, String)> {
        let d = &self.design;
        let page = Page {
            nets: Some(&d.nets),
            ..Page::new(&d.schematic, at)?
        };
        let sheet = page.sheet();
        let net = || {
            let n = d
                .nets
                .net(at, item)
                .map_or(String::new(), |n| net_short(d.nets.name(n)));
            if n.is_empty() { "No net name".to_owned() } else { n }
        };
        Some(match item {
            Item::Symbol(i) | Item::Field(i, _) => {
                let y = sheet.symbols.get(i as usize)?;
                let value = property(&y.properties, "Value").unwrap_or("");
                let value = page.shown(Owner::Symbol(i as usize), value).into_owned();
                if page.reference(y).starts_with('#') {
                    (value, String::new())
                } else {
                    (page.full_reference(y), value)
                }
            }
            Item::Pin(i, k) => {
                let y = sheet.symbols.get(i as usize)?;
                if page.reference(y).starts_with('#') {
                    return Some((net(), String::new()));
                }
                let pin = pins(sheet, y, page.unit(y)).nth(k as usize)?;
                let name = Some(&*pin.name).filter(|n| !matches!(*n, "" | "~"));
                let name = name.map_or(String::new(), |n| {
                    format!(", {}", crate::design::unbarred(&unescape(n)))
                });
                (format!("{} pin {}{name}", page.full_reference(y), pin.number), net())
            }
            Item::Sheet(i) => {
                let c = sheet.children.get(i as usize)?;
                (c.name.to_string(), c.file.to_string())
            }
            Item::NoConnect(_) => ("Not connected".into(), "On purpose".into()),
            _ => {
                let carries = d.nets.net(at, item).map_or(0, |n| d.nets.members(n).len());
                let about = if carries > 0 {
                    format!("Bus, {carries} nets")
                } else {
                    String::new()
                };
                (net(), about)
            }
        })
    }

    pub fn under_on_sheet(&self, item: Item) -> Option<Under> {
        let (name, about) = self.drawn_name(self.sheet, item)?;
        let about = if matches!(item, Item::Sheet(_)) {
            "Double-click to open".into()
        } else {
            about
        };
        Some(Under { name, about })
    }

    /// The name of something selected that is only on the schematic, a line about it, the sheet it opens and the nets
    /// it carries.
    pub fn drawn_about(&self, (at, item): (u32, Item)) -> (String, String, Option<usize>, Vec<NetId>) {
        let (d, at) = (&self.design, at as usize);
        let (name, about) = self.drawn_name(at, item).unwrap_or_default();
        let opens = if let Item::Sheet(i) = item {
            d.child(at, i)
        } else {
            None
        };
        let carries = d.nets.net(at, item).map_or(&[][..], |n| d.nets.members(n));
        let mut nets: Vec<NetId> = carries
            .iter()
            .filter_map(|n| d.facts.net_of.get(n.0 as usize).copied())
            .filter(|n| *n != NetId::NONE)
            .collect();
        nets.sort_by(|a, b| crate::design::by_name(&d.net_name(*a), &d.net_name(*b)));
        (name, about, opens, nets)
    }

    fn sheet_theme(&self) -> SheetTheme {
        let t = &self.t;
        let usual = if t.dark {
            SheetTheme::dark()
        } else {
            SheetTheme::light()
        };
        SheetTheme {
            ground: colour(t.ground),
            grid: colour(t.frame),
            ink: colour(t.ink),
            quiet: colour(t.ink2),
            zone: colour(t.ink3),
            gold: colour(t.gold),
            error: colour(t.err),
            action: colour(t.act),
            ..usual
        }
    }

    fn sheet_look(&self, cx: &App) -> Look {
        let boxed = self.drag_box(On::Sheet, cx);
        Look {
            theme: Arc::new(self.sheet_theme()),
            selected: Arc::new(self.picked_symbols()),
            hovered: match self.hovered {
                Some(Thing::Sheet(i)) => Some(i),
                _ => None,
            },
            marks: boxed
                .map(|(area, touching)| Mark::Box { area, touching })
                .into_iter()
                .collect(),
        }
    }

    /// The schematic, filling its pane, with everything the pointer does on it.
    pub fn sheet_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let look = self.sheet_look(cx);
        let radius = px(self.radius());
        let still = cx.reduce_motion();
        self.paper.update(cx, |b, cx| {
            b.set_radius(radius);
            if b.drawer().look != look || b.drawer().eye.still != still {
                let b = b.change(cx);
                (b.look, b.eye.still) = (look, still);
            }
        });
        let failed = self.paper.read(cx).drawer().loaded.failed().map(str::to_owned);
        self.drawing_view(On::Sheet, vec![self.paper.clone().into_any_element()], failed, cx)
    }
}

/// What fitting shows: what is on the sheet, or the whole page once that fills most of it.
fn whole(scene: Option<&SheetScene>) -> Rect {
    let Some(s) = scene else { return Rect::EMPTY };
    let (is, page) = (s.bounds.max - s.bounds.min, s.page.max - s.page.min);
    if is.x * 3 > page.x * 2 || is.y * 3 > page.y * 2 {
        s.bounds.union(s.page)
    } else {
        s.bounds
    }
}

pub fn canvas(scene: Option<Arc<SheetScene>>, cx: &mut App) -> Entity<Canvas<SheetDraw>> {
    cx.new(|_| {
        Canvas::new(SheetDraw {
            eye: Eye::new(whole(scene.as_deref())),
            scene,
            look: Look {
                theme: Arc::new(SheetTheme::dark()),
                selected: Arc::default(),
                hovered: None,
                marks: vec![],
            },
            light: None,
            renderer: None,
            loaded: Loaded::default(),
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{design::Design, workspace::open};
    use ecad_model::Board;
    use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext, point, size};

    /// Shows only the schematic, and gives its canvas a size, as there is no graphics card in a test.
    fn settle(view: &Entity<Workspace>, cx: &mut VisualTestContext) {
        view.update(cx, |this, cx| {
            this.view = View::Schematic;
            cx.notify();
        });
        cx.run_until_parked();
        view.update(cx, |this, cx| {
            let r = this.frame.panes[0];
            this.shown.panes[0] = r;
            this.move_view(On::Sheet, cx, |e| {
                e.still = true;
                e.next([r.w as u32, r.h as u32], 1.);
                e.fit();
            });
        });
    }

    fn at(view: &Entity<Workspace>, cx: &VisualTestContext, p: Point) -> gpui::Point<gpui::Pixels> {
        view.read_with(cx, |this, cx| {
            let ([x, y], r) = (this.eye_of(On::Sheet, cx).unwrap().on_canvas(p), this.shown.panes[0]);
            point(px(x as f32 + r.x), px(y as f32 + r.y))
        })
    }

    fn click(view: &Entity<Workspace>, cx: &mut VisualTestContext, p: Point) {
        let p = at(view, cx, p);
        cx.simulate_mouse_down(p, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(p, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
    }

    #[gpui::test]
    fn the_schematic_and_the_board_select_together(cx: &mut TestAppContext) {
        let (view, cx) = open(crate::example::design(), cx);
        cx.simulate_resize(size(px(1480.), px(872.)));
        // A part selected anywhere opens its sheet.
        view.update(cx, |this, cx| this.select_named(Some("U4".into()), cx));
        settle(&view, cx);
        let (part, middle, pin, gnd) = view.read_with(cx, |this, _| {
            let d = &this.design;
            assert_eq!(d.sheet_name(this.sheet), "Processor");
            let [Item::Symbol(i)] = this.picked_symbols()[..] else {
                panic!("one symbol")
            };
            let y = &this.sheet_scene().unwrap().sheet().symbols[i as usize];
            let part = d.facts.part_of["U4"];
            let pads = &d.board.footprints[part].pads;
            let k = pads.iter().position(|p| d.net_name(p.net) == "GND").unwrap();
            let sheet = this.sheet_scene().unwrap().sheet();
            let pin = pins(sheet, y, 1).nth(k).unwrap();
            // Along the pin, away from the label at its end.
            let way = if pin.angle == 0. { 3 } else { -3 };
            let along = y.apply(pin.at) + Point::new(way * 1_270_000, 0);
            (part, y.place.at, along, pads[k].net)
        });
        view.update(cx, |this, cx| this.select(Pick::Nothing, true, cx));
        click(&view, cx, middle);
        view.read_with(cx, |this, _| assert_eq!(this.pick, Pick::Parts(vec![part])));
        // The pin of a part that is selected already means its net, which lights up on both.
        click(&view, cx, pin);
        view.read_with(cx, |this, cx| {
            assert_eq!(this.pick, Pick::Net(gnd));
            let light = this.paper.read(cx).drawer().light.clone().unwrap();
            assert_eq!(this.design.nets.name(light.nets[0]), "GND");
            assert_eq!(this.lit(), [gnd]);
        });
        // Going to another sheet by hand keeps the net lit there.
        view.update(cx, |this, cx| {
            this.set_sheet(1, cx);
            assert!(this.paper.read(cx).drawer().light.is_some());
            this.select(Pick::Nothing, true, cx);
            assert!(this.paper.read(cx).drawer().light.is_none());
        });
    }

    #[gpui::test]
    fn a_double_click_opens_a_child_sheet_and_a_key_goes_back(cx: &mut TestAppContext) {
        let (view, cx) = open(crate::example::design(), cx);
        cx.simulate_resize(size(px(1480.), px(872.)));
        settle(&view, cx);
        let middle = view.read_with(cx, |this, _| {
            let c = &this.sheet_scene().unwrap().sheet().children[2];
            c.at + Point::new(c.size.0 / 2, c.size.1 / 2)
        });
        click(&view, cx, middle);
        view.read_with(cx, |this, _| {
            assert_eq!(this.pick, Pick::Drawn(vec![(0, Item::Sheet(2))]))
        });
        let e = MouseDownEvent {
            button: MouseButton::Left,
            position: at(&view, cx, middle),
            modifiers: Modifiers::default(),
            click_count: 2,
            first_mouse: false,
        };
        cx.simulate_event(e);
        cx.run_until_parked();
        view.read_with(cx, |this, _| {
            assert_eq!(this.design.sheet_name(this.sheet), "USB and debug");
            assert_eq!(this.pick, Pick::Nothing);
        });
        cx.simulate_keystrokes("alt-backspace");
        view.read_with(cx, |this, _| assert_eq!(this.sheet, 0));
    }

    /// Without a board the parts and nets come from the schematic, and are the same ones.
    #[test]
    fn a_schematic_alone_has_the_parts_and_nets_of_the_board() {
        let full = crate::example::design();
        let alone = Design::new(Board::default(), full.schematic.clone());
        assert!(!alone.has_board && full.has_board);
        let list = |d: &Design| {
            let pins = |i: &usize| {
                let f = &d.board.footprints[*i];
                let pads = f.pads.iter();
                let pads: Vec<_> = pads
                    .map(|p| {
                        (
                            p.number.to_string(),
                            d.net_name(p.net).replace("No net", "Not connected"),
                        )
                    })
                    .collect();
                (f.reference().to_owned(), f.value().to_owned(), f.library.clone(), pads)
            };
            let nets: Vec<_> = d.facts.net_list.iter().map(|n| d.net_name(*n)).collect();
            (d.facts.part_list.iter().map(pins).collect::<Vec<_>>(), nets)
        };
        let ((parts, nets), (want, want_nets)) = (list(&alone), list(&full));
        assert_eq!(parts.len(), want.len());
        for (a, b) in parts.iter().zip(&want) {
            assert_eq!(a, b);
        }
        assert_eq!(nets, want_nets);
    }
}
