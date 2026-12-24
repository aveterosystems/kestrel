mod board;
mod canvas;
mod chrome;
mod commands;
mod design;
mod dock;
mod drawing;
mod example;
mod fuzzy;
mod keys;
mod layout;
mod measure;
mod overlays;
mod panels;
mod props;
mod settings;
mod sheet;
mod sim;
mod solid;
mod supply;
mod tables;
mod theme;
mod widgets;
mod workspace;

use std::{borrow::Cow, path::PathBuf, time::Instant};

use gpui::{App, AppContext, Bounds, QuitMode, TitlebarOptions, WindowBounds, WindowOptions, point, px, size};

use crate::{commands::Run, settings::Settings, workspace::Workspace};

/// The product's name. A placeholder until the real one is chosen.
pub const NAME: &str = "Via";

const FONTS: [&[u8]; 5] = [
    include_bytes!("../fonts/Geist-Regular.ttf"),
    include_bytes!("../fonts/Geist-Medium.ttf"),
    include_bytes!("../fonts/Geist-SemiBold.ttf"),
    include_bytes!("../fonts/IBMPlexSansCondensed-Regular.ttf"),
    include_bytes!("../fonts/IBMPlexSansCondensed-SemiBold.ttf"),
];

/// What the command line asked for. All but the file are for testing the window.
#[derive(Default)]
struct Asked {
    file: Option<PathBuf>,
    /// Commands to run once the window is up.
    run: Vec<String>,
    /// A net or part to select once the design is open.
    select: Option<String>,
    /// Rows in a large made-up design.
    big: Option<u32>,
    size: Option<(f32, f32)>,
    /// Draws the menu bar in the window, as on Windows and Linux.
    menubar: bool,
    measure: bool,
}

fn asked() -> Asked {
    let mut out = Asked::default();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--run" => out.run = args.next().unwrap_or_default().split(',').map(str::to_owned).collect(),
            "--select" => out.select = args.next(),
            "--big" => out.big = args.next().and_then(|n| n.parse().ok()),
            "--size" => {
                out.size = args.next().and_then(|s| {
                    s.split_once('x')
                        .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
                });
            }
            "--menubar" => out.menubar = true,
            "--measure" => out.measure = true,
            _ => out.file = Some(a.into()),
        }
    }
    out
}

/// Where the window goes: where it was last, unless that is off every screen now.
fn bounds(set: &Settings, asked: &Asked, cx: &App) -> WindowBounds {
    if let (Some([x, y, w, h]), None) = (set.window, asked.size) {
        let was = Bounds::new(point(px(x), px(y)), size(px(w), px(h)));
        if cx.displays().iter().any(|d| d.bounds().contains(&was.center())) {
            return WindowBounds::Windowed(was);
        }
    }
    let (w, h) = asked.size.unwrap_or((1480., 872.));
    WindowBounds::centered(None, size(px(w), px(h)), cx)
}

fn main() {
    let start = Instant::now();
    let asked = asked();
    let app = gpui_platform::application().with_quit_mode(QuitMode::LastWindowClosed);
    app.run(move |cx: &mut App| {
        gpui_base::init(cx);
        if let Err(e) = cx.text_system().add_fonts(FONTS.map(Cow::Borrowed).to_vec()) {
            eprintln!("Could not load the fonts: {e}");
        }
        cx.on_action(|a: &Run, cx| {
            if a.id == "quit" {
                cx.quit();
            }
        });
        let found = settings::path()
            .as_deref()
            .map_or_else(|| (Settings::default(), None), Settings::load);
        let options = WindowOptions {
            window_bounds: Some(bounds(&found.0, &asked, cx)),
            window_min_size: Some(size(px(900.), px(560.))),
            titlebar: Some(TitlebarOptions {
                title: Some(NAME.into()),
                appears_transparent: true,
                traffic_light_position: Some(point(px(16.), px(14.))),
            }),
            app_owns_titlebar_drag: true,
            ..Default::default()
        };
        let own_menus = asked.menubar || cfg!(not(target_os = "macos"));
        let design = asked.big.map_or_else(example::design, example::big);
        let opened = cx.open_window(options, move |window, cx| {
            let view = cx.new(|cx| Workspace::new(design, found, own_menus, window, cx));
            if asked.measure {
                window.on_next_frame(move |_, _| {
                    println!("First frame {:.0} ms after main", start.elapsed().as_secs_f64() * 1000.);
                });
                measure::run(view.clone(), window, cx);
            }
            view.update(cx, |this, cx| {
                match asked.file {
                    Some(f) => {
                        this.to_select = asked.select;
                        this.open(f, cx);
                    }
                    None => this.select_named(asked.select, cx),
                }
                for i in asked.run.iter().filter_map(|id| commands::index(id)) {
                    this.run(commands::COMMANDS[i].id, window, cx);
                }
            });
            cx.new(|cx| gpui_base::Root::new(view, window, cx))
        });
        cx.spawn(async move |cx| {
            let opened = opened.await;
            cx.update(|cx| match opened {
                Ok(_) => cx.activate(true),
                Err(e) => {
                    eprintln!("Could not open a window: {e}");
                    cx.quit();
                }
            });
        })
        .detach();
    });
}
