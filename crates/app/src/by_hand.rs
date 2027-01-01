//! Tries the window by hand without a screen: the real window with real letters and real drawing, clicks and keys from
//! a script, and pictures of what is seen. Nothing shows on the Mac or takes its mouse, so whoever uses it can go on.
//!
//! `TRY_FILE=<copy of a board> TRY_STEPS=<script> ECAD_SETTINGS=<own file> cargo test --release -p ecad-app by_hand -- --ignored`
//!
//! The script has one step on each line, in points from the top left of the window:
//! `click x y`, `add x y` (a click with Shift), `double x y`, `right x y`, `move x y`, `down x y`, `up x y`,
//! `wheel x y dy` (`wheel x y dy cmd` zooms), `key cmd-z`, `text words`, `wait <ms>`, `size width height` and
//! `picture <file.png>`. `portrait <file.png>` takes the picture of the board that the opening screen would show, with the
//! results that are on show over it. What is after a `#` is not read.
//! Without `TRY_FILE` it starts at the opening screen. `open <file>` opens another project, as if it were dropped on
//! the window. What is kept between runs is kept at the end, as when the program is quit.
//!
//! `dxf <file>`, `compare <file>` and `datasheet <file>` stand for the answer of the file dialogue of importing a drawing, of comparing
//! with a file and of choosing the first datasheet that is waited for, and `bringback <n>` for agreeing to bring back the n-th version from the top.
//!
//! `model <file>` stands for choosing a 3D model's file in the footprint editor, and `ibis <file>` for choosing the IBIS
//! file of a pin in the Signals view.
//!
//! `watch <ms> <file>` has the tools of the assistant do again what they did in an earlier run of `a_board_from_a_brief`,
//! by what that printed, with a pause before each step. No agent is asked, and its questions wait for a click. `film <count> <folder>` takes so many pictures,
//! one for each step of the clock, for a recording.
//!
//! With `TRY_THREADS=1` long work goes on while the steps do, so that its progress can be seen and it can be stopped.
//! Without, each step waits until it is done.
//!
//! For a Mac only. It is GPUI's own window but not the system's: the menu bar, file dialogues and how smoothly it moves are not tried.

use std::{borrow::Cow, fs::File, io::BufWriter, path::Path, sync::Arc, time::Duration};

use gpui::{
    AnyWindowHandle, AppContext as _, Entity, HeadlessAppContext, InputEvent, Keystroke, Modifiers, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollDelta, ScrollEvent, point, px, size,
};

use crate::{
    assistant::trial::building::watch_again, design::Design, drawings::board_3d::portrait::load_whole, editing::Then,
    fonts::FONTS, settings, settings::Settings, workspace::Workspace,
};

/// How long each step of the clock is, in milliseconds.
const TICK: u64 = 16;

struct Trial {
    cx: HeadlessAppContext,
    window: AnyWindowHandle,
    view: Entity<Workspace>,
    /// The button that is down, as a move with one is a drag.
    held: Option<MouseButton>,
    /// What the keyboard holds while the mouse is used.
    modifiers: Modifiers,
}

#[test]
#[ignore = "needs a board and a script"]
fn by_hand() {
    let given = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set"));
    let steps = std::fs::read_to_string(given("TRY_STEPS")).unwrap();
    given("ECAD_SETTINGS");
    let mut trial = Trial::new();
    if let Some(file) = std::env::var_os("TRY_FILE") {
        trial.update(|w, window, cx| w.open_file(file.into(), window, cx));
        trial.wait(1000);
    }
    for step in steps.lines().map(|l| l.split('#').next().unwrap_or_default().trim()) {
        if !step.is_empty() {
            trial.step(step);
        }
    }
}

impl Trial {
    fn new() -> Self {
        let letters = Arc::new(gpui_platform_apple::AppleTextSystem::new());
        let mut cx = HeadlessAppContext::with_platform(letters, Arc::new(()), gpui_platform::current_headless_renderer);
        cx.allow_parking();
        cx.update(|cx| {
            gpui_base::init(cx);
            cx.text_system().add_fonts(FONTS.map(Cow::Borrowed).to_vec()).unwrap();
        });
        let mut view = None;
        let window = cx.open_window(size(px(1480.), px(873.)), |window, cx| {
            let found = Settings::load(&settings::path().unwrap());
            let made = cx.new(|cx| Workspace::new(Design::nothing(), found, false, window, cx));
            view = Some(made.clone());
            cx.new(|cx| gpui_base::Root::new(made, window, cx))
        });
        let window = window.unwrap().into();
        cx.simulate_window_scale_factor_change(window, 2.);
        // As the window in front, so that a box is told when it is left.
        cx.update_window(window, |_, window, _| window.activate_window())
            .unwrap();
        let view = view.unwrap();
        Self {
            cx,
            window,
            view,
            held: None,
            modifiers: Modifiers::default(),
        }
    }

    fn update(&mut self, change: impl FnOnce(&mut Workspace, &mut gpui::Window, &mut gpui::Context<Workspace>)) {
        let view = self.view.clone();
        let changed = self.cx.update_window(self.window, |_, window, cx| {
            view.update(cx, |workspace, cx| change(workspace, window, cx));
        });
        changed.unwrap();
    }

    fn step(&mut self, step: &str) {
        let (what, rest) = step.split_once(' ').unwrap_or((step, ""));
        let number = |i: usize| rest.split_whitespace().nth(i)?.parse::<f32>().ok();
        let read = |i: usize| number(i).unwrap_or_else(|| panic!("a number is missing: {step}"));
        let at = || point(px(read(0)), px(read(1)));
        match what {
            "move" => self.move_to(at()),
            "click" => self.click(at(), MouseButton::Left, 1),
            "add" => {
                self.modifiers.shift = true;
                self.click(at(), MouseButton::Left, 1);
                self.modifiers.shift = false;
            }
            "right" => self.click(at(), MouseButton::Right, 1),
            "double" => {
                self.click(at(), MouseButton::Left, 1);
                self.click(at(), MouseButton::Left, 2);
            }
            "down" => self.press(at(), MouseButton::Left, 1),
            "up" => self.let_go(at(), MouseButton::Left, 1),
            "wheel" => self.send(ScrollEvent {
                position: at(),
                delta: ScrollDelta::Pixels(point(px(0.), px(read(2)))),
                modifiers: Modifiers {
                    platform: rest.split_whitespace().nth(3) == Some("cmd"),
                    ..Modifiers::default()
                },
                ..Default::default()
            }),
            "key" => self.key(rest),
            "text" => rest.chars().for_each(|c| self.letter(c)),
            "wait" => self.wait(read(0) as u64),
            "size" => {
                let window = self.window;
                self.cx
                    .update_window(window, |_, window, _| window.resize(size(px(read(0)), px(read(1)))))
                    .unwrap();
                // The unseen window keeps its new size to itself; this is what tells the app.
                self.cx.simulate_window_scale_factor_change(window, 2.);
            }
            "open" => self.update(|w, window, cx| w.open_file(rest.into(), window, cx)),
            "portrait" => self.portrait(Path::new(rest)),
            "picture" => self.picture(Path::new(rest)),
            // What the file dialogue would answer, which this cannot open.
            "dxf" => self.update(|w, window, cx| w.read_dxf(rest.into(), window, cx)),
            "compare" => self.update(|w, window, cx| w.compare_with_file(rest.into(), window, cx)),
            "datasheet" => self.update(|w, _, cx| w.give_first_document(rest.into(), cx)),
            "model" => self.update(|w, window, cx| w.use_model_file(rest.into(), window, cx)),
            "ibis" => self.update(|w, _, cx| w.use_ibis_file(rest.into(), cx)),
            "watch" => {
                let (pause, file) = rest.split_once(' ').unwrap();
                let pause = Duration::from_millis(pause.parse().unwrap());
                self.update(|w, _, cx| watch_again(w, Path::new(file), pause, cx));
            }
            "film" => {
                let (count, folder) = rest.split_once(' ').unwrap();
                for n in 0..count.parse::<usize>().unwrap() {
                    self.picture(&Path::new(folder).join(format!("{n:05}.png")));
                    self.wait(TICK);
                }
            }
            "bringback" => self.update(|w, window, cx| {
                let version = w.versions.list.as_ref().unwrap()[read(0) as usize - 1].clone();
                w.save_first(Then::BringBack(version), window, cx);
            }),
            _ => panic!("no such step: {step}"),
        }
        self.wait(TICK);
    }

    fn send(&mut self, event: impl InputEvent) {
        let event = event.to_platform_input();
        let sent = self
            .cx
            .update_window(self.window, |_, window, cx| window.dispatch_event(event, cx));
        sent.unwrap();
        self.wait(TICK);
    }

    fn move_to(&mut self, position: Point<Pixels>) {
        self.send(MouseMoveEvent {
            position,
            pressed_button: self.held,
            ..Default::default()
        });
    }

    fn click(&mut self, position: Point<Pixels>, button: MouseButton, click_count: usize) {
        self.move_to(position);
        self.press(position, button, click_count);
        self.let_go(position, button, click_count);
    }

    fn press(&mut self, position: Point<Pixels>, button: MouseButton, click_count: usize) {
        self.held = Some(button);
        self.send(MouseDownEvent {
            position,
            button,
            click_count,
            modifiers: self.modifiers,
            first_mouse: false,
        });
    }

    fn let_go(&mut self, position: Point<Pixels>, button: MouseButton, click_count: usize) {
        self.held = None;
        self.send(MouseUpEvent {
            position,
            button,
            click_count,
            modifiers: self.modifiers,
        });
    }

    fn letter(&mut self, c: char) {
        self.key(&if c == ' ' { "space".to_owned() } else { c.to_string() });
    }

    fn key(&mut self, key: &str) {
        let os = self.cx.update(|cx| cx.platform_info().os);
        let key = Keystroke::parse_with_os(key, os).unwrap();
        let sent = self
            .cx
            .update_window(self.window, |_, window, cx| window.dispatch_keystroke(key, cx));
        sent.unwrap();
        self.wait(TICK);
    }

    /// Lets so much real time go by, as work on other threads and the clock of an animation need it.
    fn wait(&mut self, milliseconds: u64) {
        for _ in 0..milliseconds.div_ceil(TICK) {
            std::thread::sleep(Duration::from_millis(TICK));
            self.cx.advance_clock(Duration::from_millis(TICK));
            let next = self
                .cx
                .update_window(self.window, |_, window, cx| window.simulate_next_frame(cx));
            next.unwrap();
            self.cx.run_until_parked();
        }
    }

    fn portrait(&mut self, file: &Path) {
        self.update(|w, window, cx| {
            let (device, queue) = ecad_canvas::device(window, cx).unwrap();
            let (scene, library) = (w.design.scene.clone(), w.design.library.clone());
            let made = load_whole(&device, &queue, scene, library).unwrap();
            let results = w.board_3d.canvas.read(cx).drawer().painting.clone();
            let shot = w.draw_portrait(&made, results, cx).expect("3D is ready");
            std::fs::write(file, shot.png().unwrap()).unwrap();
        });
    }

    fn picture(&mut self, file: &Path) {
        let image = self.cx.capture_screenshot(self.window).unwrap();
        let mut png = png::Encoder::new(
            BufWriter::new(File::create(file).unwrap()),
            image.width(),
            image.height(),
        );
        png.set_color(png::ColorType::Rgba);
        png.set_depth(png::BitDepth::Eight);
        png.write_header().unwrap().write_image_data(image.as_raw()).unwrap();
    }
}
