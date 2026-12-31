//! The window. The only crate that knows both the engines and the interface.
//!
//! What is open:
//! - `design`: the board and schematic together, and what is worked out from them
//! - `example`: a design made in the program, for timing the window and testing it
//! - `settings`, `theme`: what is remembered between runs, and the colours
//!
//! What is done with it:
//! - `workspace`: the state of the window. Every feature below adds its own methods to it.
//! - `editing`: changing the board, undoing it and saving it
//! - `find_text`: finding texts in the schematic, and replacing them
//! - `refilling`: filling copper areas again after each edit
//! - `routing`: laying tracks and vias by hand, and dragging them
//! - `copper_jobs`: teardrops, stitching and shielding with vias, and tidying tracks, over much copper at once
//! - `board_update`: making the board as its schematic has it, and the schematic as its board has it
//! - `compare`: what changed since an earlier version of the design
//! - `versions`: saving versions of the project in git, what each did, and bringing one back
//! - `assistant`: questions about the design, answered on the user's own Claude Code
//! - `dxf_import`: bringing a DXF drawing onto a layer of the board
//! - `variants`: the ways one design is built, and which of them is shown and made
//! - `net_classes`: which class nets are in, and the colours of nets and classes
//! - `net_rules`: what single nets ask for themselves, such as widths, layers and how they are routed
//! - `design_rules`: the rules beside the board: their order, the clearances, and which one holds between two objects
//! - `footprint_editor`: one footprint of a library by itself, in a view of its own
//! - `symbol_editor`: one symbol of a library by itself, in a view of its own
//! - `library_editor`: what those two editors share
//! - `bom`: the bill of materials: its columns and presets
//! - `export`: the files for the board maker and the assembler
//! - `commands`, `keys`: everything the user can ask for, and the shortcuts for it
//! - `blocks`: pieces of circuits with their layouts, saved to use again
//! - `sheet_shapes`: lines and shapes drawn on a sheet, how they look, and their corners
//! - `title_block`: the size of the page and what its title block says, of the board and of each sheet
//! - `settings_window`: how the program looks and works, with the pages of the board in the same window;
//!   `board_setup`: those pages, for its layers and the rules its copper keeps to; `figures`: the drawings beside them
//!
//! What is on screen:
//! - `shell`: the title bar, toolbar, status bar and messages
//! - `layout`, `panels`: where the panels go, and what is in them
//! - `part_names`: which parts show their name on the board
//! - `drawings`: the board, the schematic and the board in 3D
//! - `checks`: what is wrong with the board and the schematic
//! - `simulate`: voltage drop, current and heat over the board, and the impedance of its tracks
//! - `overlays`: menus, the palette, shortcuts and small windows
//! - `colouring`: choosing a colour for whatever has one
//! - `widgets`: the small pieces all of these are made of
//!
//! `by_hand` tries the window without a screen. `background` is for work that takes many seconds, and `faults` keeps a report when the program hits a fault. `releases` looks for a newer release of the program. `arguments`, `fonts` and `measure` are for starting the app and timing it.

// Without it, Windows opens a console beside the window. Kept in debug builds, for their messages.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod acting;
mod arguments;
mod assembly;
mod assistant;
mod autoplacing;
mod autorouting;
mod background;
mod blocks;
mod board_setup;
mod board_update;
mod bom;
#[cfg(all(test, target_os = "macos"))]
mod by_hand;
mod checks;
mod circuit;
mod colouring;
mod commands;
mod compare;
mod copper_jobs;
mod datasheets;
mod design;
mod design_rules;
mod dimensions;
mod drafting;
mod drawings;
mod dxf_import;
mod editing;
mod example;
mod export;
mod fanout;
mod faults;
mod figures;
mod find_text;
mod fonts;
mod footprint_editor;
mod grids;
mod keys;
mod layout;
mod layout_needs;
mod library_editor;
mod making;
mod measure;
mod net_classes;
mod net_rules;
mod outlines;
mod overlays;
mod panels;
mod part_names;
mod parts;
mod proposals;
mod refilling;
mod releases;
mod routing;
mod settings;
mod settings_window;
mod sheet_shapes;
mod sheet_tools;
mod shell;
mod silkscreen;
mod simulate;
mod start;
mod symbol_editor;
mod theme;
mod title_block;
mod variants;
mod versions;
mod widgets;
mod workspace;

use std::{borrow::Cow, time::Instant};

use gpui::{
    App, AppContext, Bounds, Context, Entity, QuitMode, TitlebarOptions, Window, WindowBounds, WindowOptions, point,
    px, size,
};

use crate::{
    arguments::Arguments, commands::Run, design::Design, editing::Then, fonts::FONTS, settings::Settings,
    workspace::Workspace,
};

/// The product's name.
const PRODUCT: &str = "Kestrel";

/// What this build goes by. A nightly has a name of its own from `scripts/package.sh`, and with it settings of its own.
const NAME: &str = match option_env!("ECAD_NAME") {
    Some(name) => name,
    None => PRODUCT,
};

/// The version of this build. That of a nightly is made up when it is built.
const VERSION: &str = match option_env!("ECAD_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};

/// The ending of a project's own file, beside KiCad's.
const PROJECT_ENDING: &str = "kestrel";

fn main() {
    let start = Instant::now();
    if let Some(folder) = settings::faults() {
        faults::watch(folder);
    }
    let arguments = Arguments::read();
    if let Some(package) = &arguments.update_from {
        return releases::update_from(package);
    }
    let app = gpui_platform::application().with_quit_mode(QuitMode::LastWindowClosed);
    app.run(move |cx: &mut App| {
        gpui_base::init(cx);
        if let Err(e) = cx.text_system().add_fonts(FONTS.map(Cow::Borrowed).to_vec()) {
            eprintln!("Couldn't load the fonts: {e}");
        }
        open_window(arguments, start, cx);
    });
}

fn open_window(arguments: Arguments, start: Instant, cx: &mut App) {
    let (settings, note) = settings::path()
        .as_deref()
        .map_or_else(|| (Settings::default(), None), Settings::load);
    let note = note.or_else(|| faults::note(&settings::faults()?));
    let found = (settings, note);
    let own_menus = arguments.menubar || cfg!(not(target_os = "macos"));
    let options = window_options(&found.0, &arguments, own_menus, cx);
    let design = match arguments.big {
        Some(rows) => example::big(rows),
        // There has to be something to draw.
        None if arguments.measure => example::design(),
        None => Design::nothing(),
    };
    let behind = arguments.behind;
    let opened = cx.open_window(options, move |window, cx| {
        let view = cx.new(|cx| Workspace::new(design, found, own_menus, window, cx));
        if arguments.measure {
            window.on_next_frame(move |_, _| {
                println!("First frame {:.0} ms after main", start.elapsed().as_secs_f64() * 1000.);
            });
            measure::run(view.clone(), arguments.file.is_some(), window, cx);
        }
        quit_from_the_menus(&view, window, cx);
        view.update(cx, |workspace, cx| {
            if !arguments.measure {
                workspace.watch_releases(cx);
            }
            follow(workspace, arguments, window, cx);
        });
        cx.new(|cx| gpui_base::Root::new(view, window, cx))
    });
    cx.spawn(async move |cx| {
        let opened = opened.await;
        cx.update(|cx| match opened {
            Ok(_) if behind => {}
            Ok(_) => cx.activate(true),
            Err(e) => {
                eprintln!("Couldn't open a window: {e}");
                cx.quit();
            }
        });
    })
    .detach();
}

/// The menu bar of a Mac can quit without the window being the one in front, and that has to ask about changes as well.
fn quit_from_the_menus(view: &Entity<Workspace>, window: &Window, cx: &mut App) {
    let (view, window) = (view.downgrade(), window.window_handle());
    cx.on_action(move |a: &Run, cx| {
        if a.id != "quit" {
            return;
        }
        let view = view.clone();
        // The window may be in the middle of something, and cannot be asked then.
        cx.defer(move |cx| {
            let asked = window.update(cx, |_, window, cx| {
                view.update(cx, |this, cx| this.leave(Then::Quit, window, cx)).is_ok()
            });
            if !asked.unwrap_or(false) {
                cx.quit();
            }
        });
    });
}

/// Opens the file, selects the part or net and runs the commands that were asked for.
fn follow(workspace: &mut Workspace, arguments: Arguments, window: &mut Window, cx: &mut Context<Workspace>) {
    let known = arguments.run.iter().filter_map(|id| commands::index(id));
    let commands: Vec<_> = known.map(|i| commands::COMMANDS[i].id).collect();
    if let Some(words) = arguments.find {
        let input = workspace.inputs.parts.clone();
        input.update(cx, |input, cx| input.set_value(words, window, cx));
    }
    match arguments.file {
        Some(file) => {
            workspace.select_when_open = arguments.select;
            workspace.run_when_open = commands;
            workspace.open_file(file, window, cx);
        }
        None => {
            workspace.select_named(arguments.select, cx);
            commands.into_iter().for_each(|id| workspace.run(id, window, cx));
        }
    }
}

/// The name as files and Linux have it.
fn file_name() -> String {
    NAME.to_lowercase().replace(' ', "-")
}

fn window_options(settings: &Settings, arguments: &Arguments, own_menus: bool, cx: &App) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(window_bounds(settings, arguments, cx)),
        // Menus in the window need more room than those of the system.
        window_min_size: Some(size(px(if own_menus { 1000. } else { 900. }), px(560.))),
        titlebar: Some(TitlebarOptions {
            title: Some(NAME.into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(16.), px(14.))),
        }),
        app_owns_titlebar_drag: true,
        // Linux finds the icon of a window by it: the name of the file in `packaging/linux`.
        app_id: Some(file_name()),
        focus: !arguments.behind,
        ..Default::default()
    }
}

/// Where the window goes: where it was last, unless that is off every screen now.
fn window_bounds(settings: &Settings, arguments: &Arguments, cx: &App) -> WindowBounds {
    if let (Some([x, y, width, height]), None) = (settings.window, arguments.size) {
        let was = Bounds::new(point(px(x), px(y)), size(px(width), px(height)));
        if cx.displays().iter().any(|d| d.bounds().contains(&was.center())) {
            return WindowBounds::Windowed(was);
        }
    }
    let (width, height) = arguments.size.unwrap_or((1480., 872.));
    WindowBounds::centered(None, size(px(width), px(height)), cx)
}
