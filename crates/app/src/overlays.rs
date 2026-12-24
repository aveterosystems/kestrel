//! What opens over the window: menus, small windows, the palette, shortcuts, messages.

use std::{rc::Rc, time::Instant};

use ecad_model::NetId;
use gpui::{
    Anchor, AnyElement, App, Bounds, ClickEvent, Context, Div, Entity, FocusHandle, FontWeight, IntoElement, Keystroke,
    MouseButton, Role, ScrollStrategy, SharedString, Styled, Task, UniformListScrollHandle, Window, anchored, canvas,
    div, fill, linear_color_stop, linear_gradient, point, prelude::*, px, size, uniform_list,
};
use gpui_base::{FocusTrapElement, Scrollbar, input::InputState, motion::Easing};

use crate::{
    NAME,
    commands::{
        COMMANDS, Command, index,
        menus::{MENUS, menu_items},
    },
    drawing::On,
    fuzzy,
    keys::{KeySet, show},
    layout::{BUILT_IN, Layout, Panel, Rect, built_in},
    solid::{Body, MASKS},
    theme::{Mode, SCHEMES, Scheme, hex, oklch, to_hex, to_oklch},
    widgets::{
        POP, Seg, button, choice, field, follows, icon, icon_button, icons, link, ms, press, progress, quiet, seg,
        slider, tick, tip, wash,
    },
    workspace::{FILTERS, Pick, SHOWS, STRENGTHS, View, Workspace, panel_id},
};

type Act = Rc<dyn Fn(&mut Workspace, &mut Window, &mut Context<Workspace>)>;

/// A line in a menu. `None` in a list of them is a line between groups.
#[derive(Clone)]
pub struct Item {
    name: SharedString,
    keys: String,
    on: bool,
    /// `None` for one that cannot be used now.
    act: Option<Act>,
    head: bool,
}

impl Item {
    pub fn new(
        name: impl Into<SharedString>,
        act: impl Fn(&mut Workspace, &mut Window, &mut Context<Workspace>) + 'static,
    ) -> Self {
        Self {
            name: name.into(),
            keys: String::new(),
            on: false,
            act: Some(Rc::new(act)),
            head: false,
        }
    }
    pub fn on(self, on: bool) -> Self {
        Self { on, ..self }
    }
    pub fn keys(self, keys: String) -> Self {
        Self { keys, ..self }
    }
    pub fn head(name: impl Into<SharedString>) -> Self {
        Self {
            act: None,
            head: true,
            ..Self::new(name, |_, _, _| {})
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pop {
    View,
    Filter,
    Layout,
    Looks,
    Tools,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Command,
    Part,
    Net,
    Sheet,
}

#[derive(Clone, Copy)]
enum Go {
    Run(&'static str),
    Part(usize),
    Net(NetId),
    Sheet(usize),
}

#[derive(Clone)]
pub struct Found {
    name: String,
    sub: String,
    keys: String,
    kind: Kind,
    go: Go,
}

pub enum What {
    /// The lines, and which menu of the bar they belong to.
    Menu(Vec<Option<Item>>, Option<usize>),
    Pop(Pop),
    /// Everything, or only one kind.
    Palette(Option<Kind>),
    Keys,
    About,
}

/// A colour open for editing.
#[derive(Clone, Copy, PartialEq)]
pub enum Paint {
    Accent,
    Layer(usize),
}

pub struct Over {
    what: What,
    at: Rect,
    since: Instant,
    pub closing: Option<Instant>,
    /// Where the keyboard goes back to.
    back: Option<FocusHandle>,
    focus: FocusHandle,
    at_row: Option<usize>,
    found: Vec<Found>,
    scroll: UniformListScrollHandle,
    paint: Option<Paint>,
}

/// New keys on their way in for a command.
pub struct Capture {
    pub id: &'static str,
    got: Vec<String>,
    timer: Option<Task<()>>,
}

impl Workspace {
    pub fn open_over(&mut self, what: What, at: Rect, window: &mut Window, cx: &mut Context<Self>) {
        // Going from one straight to the next, the keyboard still returns to where it began.
        let back = match self.over.take() {
            Some(o) if o.closing.is_none() => o.back,
            _ => window.focused(cx),
        };
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let menu = matches!(what, What::Menu(..));
        self.scrolls.remove("pop");
        self.scrolls.remove("shortcuts");
        self.over = Some(Over {
            what,
            at,
            since: Instant::now(),
            closing: None,
            back,
            focus,
            at_row: None,
            found: vec![],
            scroll: UniformListScrollHandle::new(),
            paint: None,
        });
        if menu && window.last_input_was_keyboard() {
            self.menu_step(1);
        }
        cx.notify();
    }

    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.capture = None;
        if let Some(o) = &mut self.over
            && o.closing.is_none()
        {
            o.closing = Some(Instant::now());
            match o.back.take() {
                Some(f) => f.focus(window, cx),
                None => self.focus.focus(window, cx),
            }
            cx.notify();
        }
    }

    pub fn open_pop(&mut self, pop: Pop, at: Option<Rect>, window: &mut Window, cx: &mut Context<Self>) {
        let mid = f32::from(window.viewport_size().width) / 2. - 126.;
        self.open_over(What::Pop(pop), at.unwrap_or(Rect::new(mid, 62., 0., 0.)), window, cx);
    }

    /// Which menu of the bar is open.
    pub fn open_bar(&self) -> Option<usize> {
        match &self.over {
            Some(Over {
                what: What::Menu(_, bar),
                closing: None,
                ..
            }) => *bar,
            _ => None,
        }
    }

    pub fn open_menu_bar(&mut self, menu: usize, at: Rect, window: &mut Window, cx: &mut Context<Self>) {
        let list = menu_items(menu, self.sheet_active())
            .iter()
            .map(|id| self.command_item(id));
        let list = list.collect();
        self.open_over(What::Menu(list, Some(menu)), at, window, cx);
    }

    fn command_item(&self, id: &'static str) -> Option<Item> {
        let c = &COMMANDS[index(id)?];
        let mut item = Item::new(c.title, move |this, window, cx| this.run(id, window, cx))
            .keys(self.keys.text(id))
            .on(self.ticked(id));
        if !self.available(id) {
            item.act = None;
        }
        Some(item)
    }

    pub fn open_recent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let list = self.set.recent.iter().map(|p| {
            let path = p.clone();
            let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
            Some(Item::new(name, move |this, _, cx| this.open(path.clone(), cx)))
        });
        let mut list: Vec<_> = list.collect();
        if list.is_empty() {
            list.push(Some(Item::head("Nothing opened yet")));
        }
        self.open_over(What::Menu(list, None), Rect::new(16., 36., 0., 0.), window, cx);
    }

    pub fn open_at(&mut self, list: Vec<Option<Item>>, x: f32, y: f32, window: &mut Window, cx: &mut Context<Self>) {
        self.open_over(What::Menu(list, None), Rect::new(x, y - 4., 0., 0.), window, cx);
    }

    // ---- right-click menus ----

    pub fn net_menu(&self, net: NetId) -> Vec<Option<Item>> {
        let name = self.design.net_name(net);
        vec![
            self.command_item("route"),
            self.command_item("copper"),
            None,
            Some(Item::new("Show in both views", move |this, _, cx| {
                this.set_view(View::Split, cx);
                this.select(Pick::Net(net), false, cx);
            })),
            Some(Item::new("Copy net name", move |this, _, cx| {
                this.copy(name.clone(), cx)
            })),
        ]
    }

    pub fn part_menu(&self, part: usize) -> Vec<Option<Item>> {
        let name = self.design.board.footprints[part].reference().to_owned();
        vec![
            self.command_item("rotate"),
            self.command_item("lock"),
            self.command_item("side"),
            self.command_item("similar"),
            None,
            Some(Item::new("Show in both views", move |this, _, cx| {
                this.set_view(View::Split, cx);
            })),
            Some(Item::new("Copy part name", move |this, _, cx| {
                this.copy(name.clone(), cx)
            })),
        ]
    }

    pub fn canvas_menu(&mut self, x: f32, y: f32, window: &mut Window, cx: &mut Context<Self>) {
        let ids: &[&str] = match self.active() {
            On::Sheet => &["symbol", "wire", "label", "power", "", "fit", "upsheet"],
            On::Board => &[
                "route", "via", "part", "measure", "", "fit", "flip", "d3", "", "viewopts", "filter", "all",
            ],
            On::Solid => &[
                "see-top",
                "see-bottom",
                "see-iso",
                "",
                "fit",
                "flip",
                "",
                "bodies",
                "ortho",
                "image",
            ],
        };
        let list = match (&self.pick, self.picked_net()) {
            (Pick::Parts(p), _) => self.part_menu(p[0]),
            (_, Some(n)) => self.net_menu(n),
            _ => ids
                .iter()
                .map(|id| {
                    COMMANDS
                        .iter()
                        .find(|c| c.id == *id)
                        .and_then(|c| self.command_item(c.id))
                })
                .collect(),
        };
        self.open_at(list, x, y, window, cx);
    }

    pub fn panel_menu(&mut self, p: Panel, at: Rect, window: &mut Window, cx: &mut Context<Self>) {
        let l = &self.set.layout;
        let side = l.side_of(p);
        let groups = l.groups(side);
        let i = groups.iter().position(|g| g.contains(&p)).unwrap_or(0);
        let low = side == crate::layout::Side::Bottom;
        let relay = |name: String, f: fn(&mut Layout, Panel)| {
            Some(Item::new(name, move |this, _, cx| this.relay(cx, |l| f(l, p))))
        };
        let mut list: Vec<Option<Item>> = crate::layout::Side::ALL
            .into_iter()
            .filter(|s| *s != side)
            .map(|s| {
                Some(Item::new(format!("Move to the {}", s.name()), move |this, _, cx| {
                    this.relay(cx, |l| l.move_to(p, s, usize::MAX));
                }))
            })
            .collect();
        if i > 0 {
            let name = if low { "Move earlier" } else { "Move up" };
            list.push(relay(name.into(), |l, p| l.nudge(p, false)));
        }
        if i + 1 < groups.len() {
            let name = if low { "Move later" } else { "Move down" };
            list.push(relay(name.into(), |l, p| l.nudge(p, true)));
        }
        if groups.get(i).is_some_and(|g| g.len() > 1) {
            list.push(relay("Take out of the tabs".into(), Layout::take_out));
        }
        for (k, to) in l.fronts(side).into_iter().enumerate() {
            if k != i {
                list.push(Some(Item::new(
                    format!("Make it a tab with {}", to.title()),
                    move |this, _, cx| this.relay(cx, |l| l.join(p, to)),
                )));
            }
        }
        list.push(None);
        if p == Panel::Tables && self.available("csv") {
            list.push(self.command_item("csv"));
        }
        let fold = if l.fold.contains(&p) { "Unfold" } else { "Fold" };
        list.push(relay(fold.into(), Layout::toggle_fold));
        list.push(relay("Hide".into(), |l, p| l.show(p, false)));
        self.open_over(What::Menu(list, None), at, window, cx);
    }

    // ---- keys while something is open ----

    fn menu_step(&mut self, by: isize) {
        let Some(Over {
            what: What::Menu(list, _),
            at_row,
            ..
        }) = &mut self.over
        else {
            return;
        };
        let usable: Vec<usize> = (0..list.len())
            .filter(|i| list[*i].as_ref().is_some_and(|x| x.act.is_some()))
            .collect();
        let n = usable.len() as isize;
        if n == 0 {
            return;
        }
        let k = at_row.and_then(|r| usable.iter().position(|u| *u == r));
        let k = k.map_or(if by > 0 { 0 } else { n - 1 }, |k| (k as isize + by).rem_euclid(n));
        *at_row = Some(usable[k as usize]);
    }

    fn menu_go(&mut self, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Over {
            what: What::Menu(list, _),
            ..
        }) = &self.over
        else {
            return;
        };
        let act = list.get(row).cloned().flatten().and_then(|i| i.act);
        if let Some(act) = act {
            self.close(window, cx);
            act(self, window, cx);
            cx.notify();
        }
    }

    pub fn over_key(&mut self, k: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(over) = &mut self.over else { return false };
        if k.key == "escape" {
            self.close(window, cx);
            return true;
        }
        // The system's own shortcuts, such as quit, still work.
        let system = k.modifiers.platform || k.modifiers.control;
        match &over.what {
            What::Menu(list, bar) => {
                let (bar, row, len) = (*bar, over.at_row, list.len());
                match k.key.as_str() {
                    "down" => self.menu_step(1),
                    "up" => self.menu_step(-1),
                    "tab" => self.close(window, cx),
                    "home" | "end" => {
                        over.at_row = None;
                        self.menu_step(if k.key == "home" { 1 } else { -1 });
                    }
                    "enter" | "space" => {
                        if let Some(r) = row {
                            self.menu_go(r, window, cx);
                        }
                    }
                    "left" | "right" => {
                        if let Some(b) = bar {
                            let n = MENUS.len();
                            let to = if k.key == "left" { b + n - 1 } else { b + 1 } % n;
                            // Where that menu's own button is, is only known to the button, so it
                            // opens a step along from here until the pointer moves.
                            let at = self.bar_spot(to, window);
                            self.open_menu_bar(to, at, window, cx);
                            self.menu_step(1);
                        }
                    }
                    _ if system => return false,
                    // A letter goes to the next line that starts with it.
                    c if c.chars().count() == 1 => {
                        let from = row.map_or(0, |r| r + 1);
                        let hit = (from..len).chain(0..from).find(|i| {
                            list[*i].as_ref().is_some_and(|x| {
                                x.act.is_some() && x.name.to_lowercase().starts_with(&k.key.to_lowercase())
                            })
                        });
                        if hit.is_some() {
                            over.at_row = hit;
                        }
                    }
                    _ => {}
                }
                cx.notify();
                true
            }
            What::Palette(_) => {
                let n = over.found.len();
                let by = match k.key.as_str() {
                    "down" => 1,
                    "up" => n.saturating_sub(1),
                    "k" if system => {
                        self.close(window, cx);
                        return true;
                    }
                    _ => return false,
                };
                if n > 0 {
                    let to = (over.at_row.unwrap_or(0) + by) % n;
                    over.at_row = Some(to);
                    over.scroll.scroll_to_item(to, ScrollStrategy::Nearest);
                    cx.notify();
                }
                true
            }
            _ => false,
        }
    }

    fn bar_spot(&self, menu: usize, window: &mut Window) -> Rect {
        let style = window.text_style();
        let font = style.font();
        let wide = |i: usize, name: &str| {
            let mut font = font.clone();
            if i == 0 {
                font.weight = FontWeight::SEMIBOLD;
            }
            let run = gpui::TextRun {
                len: name.len(),
                font,
                ..Default::default()
            };
            let line = window
                .text_system()
                .shape_line(name.to_owned().into(), px(12.5), &[run], None);
            f32::from(line.width) + 14.
        };
        let start = if cfg!(target_os = "macos") { 86. } else { 8. };
        let x = start + (0..menu).map(|i| wide(i, MENUS[i].0)).sum::<f32>();
        Rect::new(x, 9., wide(menu, MENUS[menu].0), 24.)
    }

    // ---- the palette ----

    pub fn open_palette(&mut self, kind: Option<Kind>, window: &mut Window, cx: &mut Context<Self>) {
        self.open_over(What::Palette(kind), Rect::default(), window, cx);
        let ask = match kind {
            Some(Kind::Part) => "Jump to a part",
            Some(Kind::Net) => "Jump to a net",
            _ => "Search or run a command",
        };
        self.inputs.palette.clone().update(cx, |i, cx| {
            i.set_value("", window, cx);
            i.set_placeholder(ask, window, cx);
            i.focus(window, cx);
        });
        self.find(cx);
    }

    /// Fills the palette with what matches.
    pub fn find(&mut self, cx: &mut Context<Self>) {
        let ask = self.inputs.palette.read(cx).value().trim().to_lowercase();
        let Some(Over {
            what: What::Palette(only),
            ..
        }) = &self.over
        else {
            return;
        };
        let only = *only;
        let want = |k: Kind| only.is_none_or(|o| o == k);
        let d = self.design.clone();
        let mut all: Vec<Found> = vec![];
        if want(Kind::Command) {
            let listed = COMMANDS.iter().filter(|c| c.ready && !c.hide);
            all.extend(listed.map(|c| Found {
                name: c.title.into(),
                sub: String::new(),
                keys: self.keys.text(c.id),
                kind: Kind::Command,
                go: Go::Run(c.id),
            }));
        }
        if want(Kind::Part) {
            all.extend(d.facts.part_list.iter().map(|&i| Found {
                name: d.board.footprints[i].reference().into(),
                sub: d.board.footprints[i].value().into(),
                keys: String::new(),
                kind: Kind::Part,
                go: Go::Part(i),
            }));
        }
        if want(Kind::Net) {
            all.extend(d.facts.net_list.iter().map(|&n| {
                let pins = d.net(n).pins.len();
                Found {
                    name: d.net_name(n),
                    sub: format!("{pins} {}", if pins == 1 { "pin" } else { "pins" }),
                    keys: String::new(),
                    kind: Kind::Net,
                    go: Go::Net(n),
                }
            }));
        }
        if want(Kind::Sheet) {
            all.extend(d.facts.sheet_list.iter().map(|l| l.at).map(|i| Found {
                name: d.sheet_name(i).into(),
                sub: String::new(),
                keys: String::new(),
                kind: Kind::Sheet,
                go: Go::Sheet(i),
            }));
        }
        if !ask.is_empty() {
            let mut scored: Vec<(i32, Found)> = all
                .into_iter()
                .filter_map(|f| {
                    let name = fuzzy::score(&f.name.to_lowercase(), &ask);
                    // A part found by its value counts for less than one found by name.
                    let sub = (f.kind == Kind::Part).then(|| fuzzy::score(&f.sub.to_lowercase(), &ask));
                    Some((name.max(sub.flatten().map(|s| s - 5))?, f))
                })
                .collect();
            scored.sort_by(|(a, x), (b, y)| b.cmp(a).then(x.name.len().cmp(&y.name.len())));
            all = scored.into_iter().map(|(_, f)| f).collect();
        }
        all.truncate(40);
        if let Some(over) = &mut self.over {
            over.at_row = (!all.is_empty()).then_some(0);
            over.found = all;
            over.scroll.scroll_to_item(0, ScrollStrategy::Top);
        }
        cx.notify();
    }

    pub fn palette_go(&mut self, row: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(over) = &self.over else { return };
        let Some(go) = row.or(over.at_row).and_then(|r| over.found.get(r)).map(|f| f.go) else {
            return;
        };
        self.close(window, cx);
        match go {
            Go::Run(id) => self.run(id, window, cx),
            Go::Part(i) => {
                if self.view == View::Simulate {
                    self.set_view(View::Board, cx);
                }
                self.select(Pick::Parts(vec![i]), false, cx);
            }
            Go::Net(n) => {
                if self.view == View::Simulate {
                    self.set_view(View::Split, cx);
                }
                self.select(Pick::Net(n), false, cx);
            }
            Go::Sheet(i) => {
                self.show_sheet(i, cx);
            }
        }
        cx.notify();
    }

    fn palette_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let t = self.t.clone();
        let Some(over) = &self.over else { return div() };
        let (n, scroll) = (over.found.len(), over.scroll.clone());
        let high = (n.max(1) as f32 * 32. + 14.).min(416.);
        let input = gpui_base::input::Input::new(&self.inputs.palette);
        let _ = window;
        div()
            .w(px(580.))
            .max_w_full()
            .overflow_hidden()
            .rounded(px(14.))
            .bg(t.float)
            .shadow(t.lift())
            .child(
                div()
                    .h(px(50.))
                    .px(px(20.))
                    .flex()
                    .items_center()
                    .text_size(px(15.))
                    .line_height(px(21.))
                    .border_b_1()
                    .border_color(t.line)
                    .child(input),
            )
            .child(
                div()
                    .relative()
                    .h(px(high))
                    .px(px(7.))
                    .id("results")
                    .role(Role::ListBox)
                    .aria_label("Results")
                    .when(n == 0, |s| {
                        s.child(
                            div()
                                .h(px(32.))
                                .mt(px(7.))
                                .px(px(13.))
                                .flex()
                                .items_center()
                                .child("No match"),
                        )
                    })
                    .when(n > 0, |s| {
                        s.child(
                            uniform_list(
                                "found",
                                n,
                                cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                                    range.filter_map(|i| this.found_row(i, cx)).collect()
                                }),
                            )
                            .track_scroll(&scroll)
                            .py(px(7.))
                            .size_full(),
                        )
                        .child(div().absolute().inset_0().child(Scrollbar::vertical(&scroll)))
                    }),
            )
    }

    fn found_row(&self, i: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let t = &self.t;
        let over = self.over.as_ref()?;
        let f = over.found.get(i)?;
        let on = over.at_row == Some(i);
        let small = |s: String| div().flex_none().text_size(px(12.)).text_color(t.ink3).child(s);
        let kind = ["Command", "Part", "Net", "Sheet"][f.kind as usize];
        Some(
            div()
                .id(i)
                .role(Role::ListBoxOption)
                .aria_label(f.name.clone())
                .aria_selected(on)
                .flex()
                .items_center()
                .gap(px(12.))
                .w_full()
                .h(px(32.))
                .px(px(13.))
                .rounded(px(8.))
                .cursor_pointer()
                .when(on, |s| s.bg(t.pick).text_color(t.pick_ink))
                .on_mouse_move(cx.listener(move |this, _, _, cx| {
                    if let Some(o) = &mut this.over
                        && o.at_row != Some(i)
                    {
                        o.at_row = Some(i);
                        cx.notify();
                    }
                }))
                .on_click(cx.listener(move |this, _, window, cx| this.palette_go(Some(i), window, cx)))
                .child(div().flex_1().min_w_0().truncate().child(f.name.clone()))
                .when(!f.sub.is_empty(), |s| s.child(small(f.sub.clone())))
                .when(!f.keys.is_empty(), |s| {
                    s.child(div().flex_none().text_color(t.ink3).child(f.keys.clone()))
                })
                .child(small(kind.into()))
                .into_any_element(),
        )
    }

    // ---- menus ----

    fn menu_view(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = &self.t;
        let Some(Over {
            what: What::Menu(list, bar),
            at_row,
            at,
            ..
        }) = &self.over
        else {
            return div();
        };
        let commands = bar.is_some() || at.w == 0. || list.len() > 6;
        let mut body = div()
            .id("menu")
            .role(Role::Menu)
            .aria_label("Actions")
            .min_w(px(if commands { 224. } else { at.w.max(116.) }))
            .max_h(px(f32::from(window.viewport_size().height) - 60.))
            .overflow_y_scroll()
            .p(px(6.))
            .rounded(px(12.))
            .bg(t.float)
            .shadow(t.lift());
        for (i, item) in list.iter().enumerate() {
            let Some(item) = item else {
                body = body.child(div().h(px(1.)).my(px(6.)).mx(px(10.)).bg(t.line));
                continue;
            };
            if item.head {
                body = body.child(div().px(px(10.)).py(px(4.)).text_color(t.ink3).child(item.name.clone()));
                continue;
            }
            let can = item.act.is_some();
            let on = can && *at_row == Some(i);
            body = body.child(
                div()
                    .id(i)
                    .role(Role::MenuItem)
                    .aria_label(item.name.clone())
                    .when(!can, |s| s.aria_description("Not available"))
                    .aria_keyshortcuts(item.keys.clone())
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(px(28.))
                    .pl(px(12.))
                    .pr(px(10.))
                    .rounded(px(7.))
                    .whitespace_nowrap()
                    .when(!can, |s| s.text_color(t.ink3))
                    .when(can, |s| s.cursor_pointer())
                    .when(on, |s| s.bg(t.pick).text_color(t.pick_ink))
                    .child(
                        div()
                            .w(px(18.))
                            .flex_none()
                            .text_color(t.act)
                            .when(item.on, |s| s.child(icon(icons::TICK).size(px(14.)))),
                    )
                    .child(div().flex_1().child(item.name.clone()))
                    .child(div().pl(px(24.)).text_color(t.ink3).child(item.keys.clone()))
                    .on_mouse_move(cx.listener(move |this, _, _, cx| {
                        if let Some(o) = &mut this.over
                            && o.at_row != Some(i)
                        {
                            o.at_row = Some(i);
                            cx.notify();
                        }
                    }))
                    // On release, so one press can open the menu, slide down it and let go.
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| this.menu_go(i, window, cx)),
                    ),
            );
        }
        div().child(body)
    }

    // ---- small windows ----

    fn pop_view(&mut self, pop: Pop, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let t = self.t.clone();
        let list: Vec<AnyElement> = match pop {
            Pop::View => self.view_pop(window, cx),
            Pop::Filter => self.filter_pop(cx),
            Pop::Layout => self.layout_pop(window, cx),
            Pop::Looks => self.looks_pop(cx),
            Pop::Tools => self.tools_pop(cx),
        };
        let name = match pop {
            Pop::View => "What the board shows",
            Pop::Filter => "Selection filter",
            Pop::Layout => "Layout and panels",
            Pop::Looks => "Appearance",
            Pop::Tools => "Tools on the toolbar",
        };
        let high = f32::from(window.viewport_size().height) - 60.;
        div().child(follows(
            div()
                .id("pop")
                .role(Role::Dialog)
                .aria_label(name)
                .w(px(252.))
                .max_h(px(high))
                .overflow_y_scroll()
                .px(px(14.))
                .pt(px(4.))
                .pb(px(14.))
                .rounded(px(12.))
                .bg(t.float)
                .shadow(t.lift()),
            &self.scroll("pop"),
            div().children(list),
        ))
    }

    fn head(&self, name: &'static str) -> Div {
        div()
            .flex()
            .justify_between()
            .items_center()
            .pt(px(11.))
            .pb(px(5.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(name)
    }

    /// Something the user saved under a name, to use again or delete.
    fn saved_row(
        &self,
        i: usize,
        what: &str,
        name: String,
        again: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        delete: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> AnyElement {
        let t = &self.t;
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                press(("mine", i), format!("Use the {what} {name}"), t)
                    .flex_1()
                    .min_w_0()
                    .h(px(25.))
                    .px(px(9.))
                    .rounded(px(8.))
                    .hover(|s| s)
                    .child(wash(t.raised, 8.))
                    .child(div().relative().min_w_0().truncate().child(name.clone()))
                    .on_click(again),
            )
            .child(
                quiet(("forget", i), "Delete", false, t)
                    .aria_label(format!("Delete the {what} {name}"))
                    .on_click(delete),
            )
            .into_any_element()
    }

    /// A box for a name, and a button to save under it.
    fn save_row(
        &self,
        name: &Entity<InputState>,
        save: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        window: &Window,
        cx: &App,
    ) -> AnyElement {
        div()
            .flex()
            .gap(px(4.))
            .mt(px(6.))
            .child(field(name, &self.t, window, cx).flex_1().min_w_0())
            .child(button("save", "Save", &self.t).on_click(save))
            .into_any_element()
    }

    fn view_pop(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t = &self.t;
        let count = self.shows.seen.len();
        let mut out = vec![self.head("Layers").into_any_element()];
        /// Whether a layer shows, given its role and whether it is on the outside.
        type Keep = fn(&str, bool) -> bool;
        let presets: [(&str, Keep); 4] = [
            ("All", |_, _| true),
            ("Signals", |role, _| !role.contains("Ground")),
            ("Ground", |role, _| role.contains("Ground")),
            ("Outer", |_, outer| outer),
        ];
        out.push(
            div()
                .flex()
                .gap(px(4.))
                .children(presets.into_iter().map(|(name, keep)| {
                    button(name, name, t)
                        .flex_1()
                        .px(px(6.))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let role = &this.design.facts.role;
                            let seen: Vec<bool> = (0..count)
                                .map(|i| keep(role.get(i).map_or("", |r| r), i == 0 || i + 1 == count))
                                .collect();
                            // The layer being worked on has to be one that shows.
                            if let Some(first) = seen.iter().position(|s| *s) {
                                if !seen[this.shows.layer] {
                                    this.shows.layer = first;
                                }
                                this.shows.seen = seen;
                            } else {
                                this.flash(format!("No layer is named {}.", name.to_lowercase()), cx);
                            }
                            cx.notify();
                        }))
                }))
                .into_any_element(),
        );
        for (i, name) in self.set.views.keys().cloned().enumerate() {
            let (mine, gone) = (name.clone(), name.clone());
            out.push(self.saved_row(
                i,
                "view",
                name,
                cx.listener(move |this, _, _, cx| {
                    if let Some(v) = this.set.views.get(&mine) {
                        this.shows.load(v);
                    }
                    cx.notify();
                }),
                cx.listener(move |this, _, _, cx| {
                    this.set.views.remove(&gone);
                    this.keep(cx);
                    cx.notify();
                }),
            ));
        }
        let save = cx.listener(|this, _, window, cx| this.save_view(window, cx));
        out.push(self.save_row(&self.inputs.view, save, window, cx));
        out.push(self.head("Strength").into_any_element());
        for (i, name) in STRENGTHS.into_iter().enumerate() {
            let v = self.shows.strength[i];
            out.push(
                slide_row(
                    name,
                    slider(("strength", i), name, v, true, t, cx, move |this, v, _, cx| {
                        this.shows.strength[i] = v;
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .w(px(40.))
                        .text_right()
                        .text_size(px(12.))
                        .text_color(t.ink3)
                        .child(format!("{:.0}%", v * 100.)),
                )
                .into_any_element(),
            );
        }
        out.push(self.head("Show").into_any_element());
        out.extend(SHOWS.map(|(id, name, _)| {
            tick(id, name, self.shows.extras.contains(id), t)
                .on_click(cx.listener(move |this, _, _, cx| this.show_extra(id, cx)))
                .into_any_element()
        }));
        if self.solid_on {
            let b = &self.body;
            out.push(self.head("In 3D").into_any_element());
            type Of = fn(&mut Body) -> &mut bool;
            let list: [(&str, bool, Of); 3] = [
                ("Parts", b.parts, |b| &mut b.parts),
                ("Solder mask", b.mask, |b| &mut b.mask),
                ("Board material", b.board, |b| &mut b.board),
            ];
            out.extend(list.map(|(name, on, of)| {
                tick(name, name, on, t)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let on = of(&mut this.body);
                        *on = !*on;
                        cx.notify();
                    }))
                    .into_any_element()
            }));
            out.push(self.head("Mask colour").into_any_element());
            let dots = MASKS.iter().enumerate().map(|(i, &(name, colour))| {
                let on = b.colour == Some(i);
                press(name, name, t)
                    .aria_selected(on)
                    .size(px(22.))
                    .rounded(px(11.))
                    .bg(gpui::rgb(colour))
                    .border_1()
                    .border_color(t.line)
                    .when(on, |s| s.border_2().border_color(t.act))
                    .tooltip(tip(t, name, String::new()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.body.colour = (!on).then_some(i);
                        this.body.mask = true;
                        cx.notify();
                    }))
            });
            out.push(div().flex().gap(px(8.)).py(px(4.)).children(dots).into_any_element());
        }
        out
    }

    fn filter_pop(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t = &self.t;
        let mut out = vec![self.head("Clicks and boxes select").into_any_element()];
        for (i, name) in FILTERS.into_iter().enumerate() {
            out.push(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        tick(name, name, self.shows.filter[i], t).on_click(cx.listener(move |this, _, _, cx| {
                            this.shows.filter[i] = !this.shows.filter[i];
                            cx.notify();
                        })),
                    )
                    .child(
                        quiet(("only", i), "Only", false, t).on_click(cx.listener(move |this, _, _, cx| {
                            this.shows.filter = std::array::from_fn(|k| k == i);
                            cx.notify();
                        })),
                    )
                    .into_any_element(),
            );
        }
        out.push(
            button("every", "Everything", t)
                .mt(px(8.))
                .w_full()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.shows.filter = [true; 5];
                    cx.notify();
                }))
                .into_any_element(),
        );
        out
    }

    fn layout_pop(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t = self.t.clone();
        let mut out = vec![self.head("Layout").into_any_element()];
        let over = t.ink;
        out.push(
            div()
                .flex()
                .gap(px(6.))
                .children(BUILT_IN.map(|name| {
                    press(name, format!("{name} layout"), &t)
                        .flex_1()
                        .flex_col()
                        .pt(px(5.))
                        .pb(px(4.))
                        .rounded(px(7.))
                        .text_size(px(11.5))
                        .text_color(t.ink2)
                        .hover(move |s| s.text_color(over))
                        .child(wash(t.raised, 7.))
                        .child(thumbnail(&built_in(name), t.line, t.ink3))
                        .child(div().relative().child(name))
                        .on_click(cx.listener(move |this, _, _, cx| this.use_layout(built_in(name), cx)))
                }))
                .into_any_element(),
        );
        for (i, name) in self.set.layouts.keys().cloned().enumerate() {
            let (mine, gone) = (name.clone(), name.clone());
            out.push(self.saved_row(
                i,
                "layout",
                name,
                cx.listener(move |this, _, _, cx| {
                    if let Some(l) = this.set.layouts.get(&mine).cloned() {
                        this.use_layout(l, cx);
                    }
                }),
                cx.listener(move |this, _, _, cx| {
                    this.set.layouts.remove(&gone);
                    this.keep(cx);
                    cx.notify();
                }),
            ));
        }
        let save = cx.listener(|this, _, window, cx| this.save_layout(window, cx));
        out.push(self.save_row(&self.inputs.layout, save, window, cx));
        out.push(self.head("Panels").into_any_element());
        for p in Panel::ALL {
            let on = self.set.layout.is_on(p);
            out.push(
                tick(panel_id(p), p.title(), on, &t)
                    .on_click(cx.listener(move |this, _, _, cx| this.relay(cx, |l| l.show(p, !l.is_on(p)))))
                    .into_any_element(),
            );
        }
        out.push(self.head("Two drawings").into_any_element());
        out.push(
            seg(
                "stack",
                Seg::Wide,
                vec![choice("Side by side"), choice("Stacked")],
                Some(usize::from(self.set.layout.stack)),
                &t,
                cx,
                |this, i, _, cx| this.relay(cx, |l| l.stack = i == 1),
            )
            .into_any_element(),
        );
        out.push(self.head("Rows").into_any_element());
        out.push(
            seg(
                "compact",
                Seg::Wide,
                vec![choice("Comfortable"), choice("Compact")],
                Some(usize::from(self.set.layout.compact)),
                &t,
                cx,
                |this, i, _, cx| this.relay(cx, |l| l.compact = i == 1),
            )
            .into_any_element(),
        );
        out.push(
            div()
                .mt(px(12.))
                .text_color(t.ink3)
                .child(
                    "Drag a panel by its header to move it, or drop it on another header to make tabs. Drag the gaps \
                     to resize. Double-click a gap to put it back.",
                )
                .into_any_element(),
        );
        out
    }

    fn tools_pop(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t = &self.t;
        let l = &self.set.layout;
        let set = if self.view == View::Schematic {
            crate::chrome::SHEET_TOOLS
        } else {
            crate::chrome::BOARD_TOOLS
        };
        let mut out = vec![self.head("On the toolbar").into_any_element()];
        out.extend(set.into_iter().filter(|id| *id != "select").map(|id| {
            tick(id, crate::chrome::tool_name(id), !l.hidden_tools.contains(id), t)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let hidden = &mut this.set.layout.hidden_tools;
                    if !hidden.remove(id) {
                        hidden.insert(id.to_owned());
                    }
                    this.keep(cx);
                    cx.notify();
                }))
                .into_any_element()
        }));
        out.push(self.head("Look").into_any_element());
        out.push(
            tick("names", "Show the names", l.tool_names, t)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.set.layout.tool_names = !this.set.layout.tool_names;
                    this.keep(cx);
                    cx.notify();
                }))
                .into_any_element(),
        );
        out.push(
            div()
                .mt(px(8.))
                .text_color(t.ink3)
                .child("Everything stays in the menus and search.")
                .into_any_element(),
        );
        out
    }

    fn looks_pop(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t = &self.t;
        let looks = &self.set.looks;
        let s = looks.scheme();
        let paint = self.over.as_ref().and_then(|o| o.paint);
        let mut out = vec![self.head("Appearance").into_any_element()];
        out.push(
            seg(
                "mode",
                Seg::Wide,
                vec![choice("Dark"), choice("Light")],
                Some(usize::from(looks.mode == Mode::Light)),
                t,
                cx,
                |this, i, _, cx| this.restyle(cx, |l| l.mode = if i == 0 { Mode::Dark } else { Mode::Light }),
            )
            .into_any_element(),
        );
        out.push(self.head("Scheme").into_any_element());
        let named = |n: &str| looks.scheme == n || (looks.scheme.is_empty() && n == SCHEMES[0].0);
        out.push(
            div()
                .flex()
                .gap(px(8.))
                .py(px(3.))
                .children(SCHEMES.map(|(name, v)| {
                    let on = looks.own.is_none() && named(name);
                    let (a, b) = (oklch(0.42, v.chroma * 0.0026, v.hue), hex(v.accent));
                    press(name, name, t)
                        .aria_toggled(if on { gpui::Toggled::True } else { gpui::Toggled::False })
                        .size(px(22.))
                        .rounded(px(11.))
                        .bg(linear_gradient(
                            135.,
                            linear_color_stop(a, 0.49),
                            linear_color_stop(b, 0.51),
                        ))
                        .when(on, |s| {
                            let ring = div().absolute().inset(px(-4.)).rounded(px(15.)).border_2();
                            s.child(ring.border_color(t.ink))
                        })
                        .tooltip(crate::widgets::tip(t, name, String::new()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.restyle(cx, |l| {
                                l.scheme = name.into();
                                l.own = None;
                            });
                        }))
                }))
                .into_any_element(),
        );
        out.push(self.head("Your own").into_any_element());
        let own = move |this: &mut Self, cx: &mut Context<Self>, f: &dyn Fn(&mut Scheme)| {
            this.restyle(cx, |l| {
                let mut s = l.scheme();
                f(&mut s);
                l.own = Some(s);
            });
        };
        out.push(
            slide_row(
                "Tint",
                slider("tint", "Tint", s.hue / 360., false, t, cx, move |this, v, _, cx| {
                    own(this, cx, &|s| s.hue = v * 360.);
                }),
            )
            .into_any_element(),
        );
        out.push(
            slide_row(
                "Strength",
                slider(
                    "chroma",
                    "Strength",
                    s.chroma / 50.,
                    false,
                    t,
                    cx,
                    move |this, v, _, cx| {
                        own(this, cx, &|s| s.chroma = v * 50.);
                    },
                ),
            )
            .into_any_element(),
        );
        out.push(
            self.colour_row("Accent".into(), Paint::Accent, s.accent, cx)
                .into_any_element(),
        );
        if paint == Some(Paint::Accent) {
            out.push(self.colour_editor(Paint::Accent, s.accent, cx).into_any_element());
        }

        out.push(
            self.head("Layer colours")
                .child(
                    quiet("reset", "Reset", false, t)
                        .font_weight(FontWeight::NORMAL)
                        .on_click(cx.listener(|this, _, _, cx| this.restyle(cx, |l| l.my_layers().clear()))),
                )
                .into_any_element(),
        );
        let d = &self.design;
        let count = d.facts.copper.len();
        for pair in (0..count).collect::<Vec<_>>().chunks(2) {
            out.push(
                div()
                    .flex()
                    .gap(px(14.))
                    .children(pair.iter().map(|&i| {
                        let name = d.layer_name(d.facts.copper[i]).to_owned();
                        self.colour_row(name.into(), Paint::Layer(i), looks.layer(i, count), cx)
                    }))
                    .when(pair.len() == 1, |s| s.child(div().flex_1()))
                    .into_any_element(),
            );
            if let Some(Paint::Layer(i)) = paint
                && pair.contains(&i)
            {
                out.push(
                    self.colour_editor(Paint::Layer(i), looks.layer(i, count), cx)
                        .into_any_element(),
                );
            }
        }
        out
    }

    fn colour_row(
        &self,
        name: SharedString,
        what: Paint,
        colour: u32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let t = &self.t;
        let open = self.over.as_ref().is_some_and(|o| o.paint == Some(what));
        let id = match what {
            Paint::Accent => 1000,
            Paint::Layer(i) => i,
        };
        div()
            .flex_1()
            .flex()
            .items_center()
            .gap(px(8.))
            .min_h(px(28.))
            .child(div().flex_1().child(name.clone()))
            .child(
                press(("colour", id), format!("{name} colour"), t)
                    .aria_expanded(open)
                    .w(px(26.))
                    .h(px(22.))
                    .rounded(px(6.))
                    .bg(hex(colour))
                    .border_1()
                    .border_color(if open { t.ink } else { t.line })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(o) = &mut this.over {
                            o.paint = if o.paint == Some(what) { None } else { Some(what) };
                        }
                        cx.notify();
                    })),
            )
    }

    fn colour_editor(&self, what: Paint, colour: u32, cx: &mut Context<Self>) -> Div {
        let t = &self.t;
        let (l, c, h) = to_oklch(colour);
        let set = move |this: &mut Self, cx: &mut Context<Self>, colour: u32| {
            this.restyle(cx, |looks| match what {
                Paint::Accent => {
                    let mut s = looks.scheme();
                    s.accent = colour;
                    looks.own = Some(s);
                }
                Paint::Layer(i) => {
                    looks.my_layers().insert(i, colour);
                }
            });
        };
        let mix = |l, c, h| to_hex(oklch(l, c, h));
        div()
            .mb(px(6.))
            .px(px(10.))
            .py(px(5.))
            .mx(px(-6.))
            .rounded(px(8.))
            .bg(t.field)
            .child(slide_row(
                "Light",
                slider("light", "Lightness", l, true, t, cx, move |this, v, _, cx| {
                    set(this, cx, mix(v.clamp(0.05, 0.98), c, h));
                }),
            ))
            .child(slide_row(
                "Colour",
                slider(
                    "vivid",
                    "Strength of colour",
                    (c / 0.3).min(1.),
                    true,
                    t,
                    cx,
                    move |this, v, _, cx| {
                        // Never quite grey, or the hue would be lost with it.
                        set(this, cx, mix(l, (v * 0.3).max(0.004), h));
                    },
                ),
            ))
            .child(slide_row(
                "Hue",
                slider("hue", "Hue", h / 360., false, t, cx, move |this, v, _, cx| {
                    set(this, cx, mix(l, c, (v * 360.).min(359.9)));
                }),
            ))
            .child(
                div()
                    .text_color(t.ink3)
                    .text_size(px(12.))
                    .child(format!("#{colour:06x}")),
            )
    }

    // ---- shortcuts and about ----

    fn sheet_head(&self, name: &'static str, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .justify_between()
            .items_start()
            .child(
                div()
                    .text_size(px(20.))
                    .line_height(px(30.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(name),
            )
            .child(
                icon_button("close", "Close", icons::CLOSE, false, &self.t)
                    .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
            )
    }

    fn keys_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let t = self.t.clone();
        let ask = self.inputs.keys.read(cx).value().trim().to_lowercase();
        let screen = window.viewport_size();
        let (w, h) = (f32::from(screen.width).min(892.) - 32., f32::from(screen.height) * 0.86);
        let columns = (((w - 52.) + 20.) / 250.).floor().max(1.) as usize;

        let mut seen = std::collections::BTreeSet::new();
        // Room at the left for the key buttons, which start a little before the text.
        let mut body = div().pl(px(7.)).pr(px(4.)).pb(px(24.));
        let mut any = false;
        let groups = MENUS
            .iter()
            .enumerate()
            .map(|(i, m)| (m.0, [menu_items(i, false), menu_items(i, true)].concat()))
            .chain([("Everything else", COMMANDS.iter().map(|c| c.id).collect())]);
        for (name, ids) in groups {
            let list: Vec<&'static Command> = ids
                .into_iter()
                .filter_map(|id| index(id).map(|i| &COMMANDS[i]))
                .filter(|c| c.ready && seen.insert(c.id))
                .filter(|c| {
                    ask.is_empty()
                        || c.title.to_lowercase().contains(&ask)
                        || self
                            .keys
                            .of(c.id)
                            .iter()
                            .any(|k| k.to_lowercase().starts_with(&ask) || show(k).to_lowercase() == ask)
                })
                .collect();
            if list.is_empty() {
                continue;
            }
            any = true;
            body = body.child(
                div()
                    .mt(px(16.))
                    .mb(px(6.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(name),
            );
            for row in list.chunks(columns) {
                body = body.child(
                    div()
                        .flex()
                        .gap(px(20.))
                        .mb(px(3.))
                        .children(row.iter().map(|c| self.key_row(c, cx)))
                        .children((row.len()..columns).map(|_| div().flex_1())),
                );
            }
        }
        if !any {
            body = body.child(div().mt(px(16.)).text_color(t.ink3).child("No shortcut matches."));
        }
        let own = !self.keys.own().is_empty();
        let on = KeySet::ALL.iter().position(|s| *s == self.set.key_set);
        let sets = seg(
            "sets",
            Seg::Plain,
            KeySet::ALL.iter().map(|s| choice(s.title())).collect(),
            on,
            &t,
            cx,
            |this, i, _, cx| {
                this.set.key_set = KeySet::ALL[i];
                this.keys = crate::keys::Keys::new(this.set.key_set, this.set.keys.clone());
                this.keys_changed(cx);
            },
        )
        .aria_label("Keys from");
        div()
            .w(px(w))
            .h(px(h))
            .flex()
            .flex_col()
            .pt(px(22.))
            .pl(px(26.))
            .pr(px(22.))
            .rounded(px(14.))
            .bg(t.float)
            .shadow(t.lift())
            .child(self.sheet_head("Shortcuts", cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .mt(px(10.))
                    .mb(px(8.))
                    .child(field(&self.inputs.keys, &t, window, cx).h(px(30.)).flex_1().min_w_0())
                    .child(div().text_color(t.ink3).child("Keys from"))
                    .child(sets)
                    .when(own, |s| {
                        s.child(
                            button("resetkeys", "Reset all", &t).on_click(cx.listener(|this, _, _, cx| {
                                this.keys.reset_all();
                                this.keys_changed(cx);
                                this.flash("All shortcuts are back to the set you chose.", cx);
                            })),
                        )
                    }),
            )
            .child(div().text_color(t.ink2).child(format!(
                "Click a shortcut to change it, and Backspace to clear it. Press the first key of a pair, such as P, \
                 and {NAME} lists what can follow."
            )))
            .child(follows(
                div().id("shortcuts").flex_1().min_h_0().overflow_y_scroll().ml(px(-7.)),
                &self.scroll("shortcuts"),
                body,
            ))
    }

    fn key_row(&self, c: &'static Command, cx: &mut Context<Self>) -> Div {
        let t = &self.t;
        let id = c.id;
        let waiting = self.capture.as_ref().filter(|w| w.id == id);
        let text = match waiting {
            Some(w) if w.got.is_empty() => "Press keys".to_owned(),
            Some(w) => show(&w.got.join(" ")),
            None => self.keys.text(id),
        };
        let (wait, unset) = (waiting.is_some(), text.is_empty());
        let over = t.gold_text;
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .gap(px(10.))
            .line_height(px(19.))
            .child(
                div().w(px(104.)).flex_none().child(
                    press(
                        ("key", index(id).unwrap_or(0)),
                        format!("Keys for {}: {text}", c.title),
                        t,
                    )
                    .max_w_full()
                    .w_auto()
                    .ml(px(-7.))
                    .px(px(7.))
                    .rounded(px(6.))
                    .font_weight(if unset {
                        FontWeight::NORMAL
                    } else {
                        FontWeight::SEMIBOLD
                    })
                    .when(unset, |s| s.text_color(t.ink3))
                    .when(wait, |s| s.bg(t.raised).text_color(t.gold_text))
                    .hover(move |s| s.text_color(over))
                    .child(wash(t.raised, 6.))
                    .child(div().relative().child(if unset { "Set".to_owned() } else { text }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.capture = Some(Capture {
                            id,
                            got: vec![],
                            timer: None,
                        });
                        cx.notify();
                    })),
                ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .text_color(t.ink2)
                    .child(div().min_w_0().child(c.title))
                    .when(self.keys.own().contains_key(id), |s| {
                        s.child(
                            quiet(("unkey", index(id).unwrap_or(0)), "Reset", false, t)
                                .h(px(19.))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.keys.reset(id);
                                    this.keys_changed(cx);
                                })),
                        )
                    }),
            )
    }

    /// One key or a pair. Backspace clears the shortcut and Escape leaves it alone.
    pub fn capture_key(&mut self, chord: Option<String>, cx: &mut Context<Self>) {
        let (Some(c), Some(chord)) = (&mut self.capture, chord) else {
            return;
        };
        let id = c.id;
        if c.got.is_empty() && (chord == "Escape" || chord == "Backspace") {
            self.capture = None;
            if chord == "Backspace" {
                self.rekeyed(id, "", cx);
            }
            cx.notify();
            return;
        }
        c.got.push(chord);
        let all = c.got.join(" ");
        if c.got.len() == 2 {
            self.capture = None;
            self.rekeyed(id, &all, cx);
        } else {
            c.timer = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(ms(900)).await;
                let _ = this.update(cx, |this, cx| {
                    if this.capture.take().is_some() {
                        this.rekeyed(id, &all, cx);
                    }
                });
            }));
        }
        cx.notify();
    }

    fn about_view(&self, cx: &mut Context<Self>) -> Div {
        let t = &self.t;
        let line = |s: String| div().mt(px(8.)).text_color(t.ink2).child(s);
        div()
            .w(px(440.))
            .px(px(26.))
            .pt(px(22.))
            .pb(px(24.))
            .rounded(px(14.))
            .bg(t.float)
            .shadow(t.lift())
            .child(self.sheet_head(NAME, cx))
            .child(line(format!("Version {}, an early build.", env!("CARGO_PKG_VERSION"))))
            .child(line(
                "It shows a design and lets you arrange the window. Drawing, editing, checks and simulation are not \
                 connected yet."
                    .into(),
            ))
            .child(line(
                "Free software under the GNU General Public Licence, version 3 or later.".into(),
            ))
            .child(line(
                "Set in Geist and IBM Plex Sans Condensed, both under the SIL Open Font Licence.".into(),
            ))
            .child(
                div().mt(px(12.)).flex().child(
                    link("toKeys", "Shortcuts", t)
                        .on_click(cx.listener(|this, _, window, cx| this.run("keys", window, cx))),
                ),
            )
    }

    // ---- where they all sit ----

    pub fn over_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let o = self.over.as_ref()?;
        let (mut seen, mut rise) = (
            progress(o.since, 200, window, cx),
            POP.sample(progress(o.since, 300, window, cx)),
        );
        if let Some(at) = o.closing {
            let p = progress(at, 130, window, cx);
            if p >= 1. {
                self.over = None;
                return None;
            }
            seen *= 1. - p;
            rise = 1.;
        }
        let seen = Easing::EaseOut.sample(seen);
        let (at, focus, closing) = (o.at, o.focus.clone(), o.closing.is_some());
        let (pop, bar) = match &o.what {
            What::Pop(p) => (Some(*p), None),
            What::Menu(_, b) => (None, *b),
            _ => (None, None),
        };
        let screen = window.viewport_size();
        let high = f32::from(screen.height);
        let what = std::mem::discriminant(&o.what);
        let is = |w: &What| std::mem::discriminant(w) == what;

        let (body, modal) = if is(&What::Palette(None)) {
            (self.palette_view(window, cx), Some(68.))
        } else if is(&What::Keys) {
            (self.keys_view(window, cx), Some(high * 0.07))
        } else if is(&What::About) {
            (self.about_view(cx), Some(high * 0.22))
        } else if let Some(p) = pop {
            (self.pop_view(p, window, cx), None)
        } else {
            (self.menu_view(window, cx), None)
        };

        // Windows drop into place and everything small slides out of its button.
        let shift = -8. * (1. - rise);
        let body = div()
            .id("over")
            .track_focus(&focus)
            .occlude()
            .opacity(seen)
            // Said again here, as what is drawn last does not take these from the window.
            .text_size(px(12.5))
            .line_height(px(17.5))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(body);
        let body = body.focus_trap("trap", &focus);
        let dark = self.t.dark;
        let layer = div()
            .id("scrim")
            .absolute()
            .left_0()
            .right_0()
            .bottom_0()
            // The bar of menus stays in reach while one of them is open.
            .top(px(if bar.is_some() { crate::layout::TITLE } else { 0. }))
            .when(!closing, |s| {
                s.occlude().on_any_mouse_down(cx.listener(|this, _, window, cx| {
                    this.close(window, cx);
                    cx.stop_propagation();
                }))
            });
        let layer = if let Some(top) = modal {
            layer
                .bg(gpui::hsla(0.61, 0.14, 0.025, if dark { 0.42 } else { 0.32 } * seen))
                .flex()
                .justify_center()
                .items_start()
                .px(px(16.))
                .child(div().mt(px(top + shift)).child(body))
        } else {
            // Near the foot of the window there is only room above the button.
            let up = at.y > high * 0.6;
            let gap = if pop.is_some() { 6. } else { 4. };
            let (corner, y, shift) = if up {
                (Anchor::BottomLeft, at.y - gap, -shift)
            } else {
                (Anchor::TopLeft, at.bottom() + gap, shift)
            };
            layer.child(gpui::deferred(
                anchored()
                    .anchor(corner)
                    .position(point(px(at.x), px(y + shift)))
                    .snap_to_window_with_margin(px(8.))
                    .child(body),
            ))
        };
        Some(layer.into_any_element())
    }

    /// What can follow the first key of a pair.
    pub fn hint_bar(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (first, since) = self.held.as_ref()?;
        let t = &self.t;
        let p = progress(*since, 280, window, cx);
        let list = self.keys.after(first, |c| self.applies(c));
        let bar = div()
            .id("hint")
            .role(Role::Status)
            .aria_label("Keys that can follow")
            .occlude()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(px(4.))
            .gap_y(px(2.))
            .max_w(px(760.))
            .px(px(7.))
            .py(px(6.))
            .rounded(px(10.))
            .bg(t.float)
            .shadow(t.lift())
            .child(div().px(px(8.)).font_weight(FontWeight::SEMIBOLD).child(show(first)))
            .children(list.into_iter().map(|(key, c)| {
                let can = self.available(c.id);
                press(c.id, c.title, t)
                    .when(!can, |s| s.text_color(t.ink3).aria_description("Not available"))
                    .h(px(28.))
                    .px(px(10.))
                    .gap(px(7.))
                    .rounded(px(10.))
                    .hover(|s| s)
                    .child(wash(t.pick, 10.))
                    .child(
                        div()
                            .relative()
                            .when(can, |s| s.text_color(t.gold_text))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(show(&key)),
                    )
                    .child(div().relative().child(c.title))
                    .on_click(cx.listener(move |this, _, window, cx| this.run(c.id, window, cx)))
            }));
        Some(foot(46., p, bar).into_any_element())
    }

    pub fn toast_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let toast = self.toast.as_ref()?;
        let mut p = progress(toast.at, 280, window, cx);
        if let Some(gone) = toast.gone {
            let out = progress(gone, 200, window, cx);
            if out >= 1. {
                self.toast = None;
                return None;
            }
            p = 1. - out;
        }
        let t = &self.t;
        let up = if self.held.is_some() { 100. } else { 62. };
        let text = div()
            .id("toast")
            .role(Role::Status)
            .aria_label(toast.text.clone())
            .px(px(16.))
            .py(px(9.))
            .rounded(px(10.))
            .bg(t.float)
            .shadow(t.lift())
            .child(toast.text.clone());
        Some(foot(up, p, text).into_any_element())
    }
}

/// Puts something in the middle near the foot of the window, rising as it comes.
fn foot(up: f32, p: f32, body: impl IntoElement) -> Div {
    div()
        .absolute()
        .left_0()
        .right_0()
        .bottom(px(up - 10. * (1. - POP.sample(p))))
        .px(px(16.))
        .flex()
        .justify_center()
        .opacity(Easing::EaseOut.sample(p))
        .child(body)
}

fn slide_row(name: &'static str, slider: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .min_h(px(26.))
        .child(div().w(px(74.)).flex_none().child(name))
        .child(slider)
}

/// A small picture of a layout: the drawings in the middle and the sides round them.
fn thumbnail(l: &Layout, line: gpui::Hsla, ink: gpui::Hsla) -> impl IntoElement + use<> {
    use crate::layout::Side;
    let on = |s: Side| !l.off[s as usize] && !l.groups(s).is_empty();
    let left = if on(Side::Left) { 11. } else { 0. };
    let right = if on(Side::Right) { 13. } else { 0. };
    let foot = if on(Side::Bottom) { 9. } else { 0. };
    canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            let mut put = |x: f32, y: f32, w: f32, h: f32, c| {
                let r = Bounds::new(b.origin + point(px(x), px(y)), size(px(w), px(h)));
                window.paint_quad(fill(r, c).corner_radii(px(1.5)));
            };
            let wide = 48. - left - right;
            put(left, 0., wide, 32. - foot, ink);
            if left > 0. {
                put(0., 0., left - 1.5, 32., line);
            }
            if right > 0. {
                put(48. - right + 1.5, 0., right - 1.5, 32., line);
            }
            if foot > 0. {
                put(left, 33.5 - foot, wide, foot - 1.5, line);
            }
        },
    )
    .w(px(48.))
    .h(px(32.))
    .mb(px(4.))
}
