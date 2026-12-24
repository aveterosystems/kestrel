//! - `writing`: files in a folder and in a zip file, stopping, and what stands in the way
//! - `warning`: what the window says of a board before its files are made, and where its buttons lead
//! - `choosing`: what is remembered, and what the choices make of the files
//! - `beside_kicad`: files for `crates/fab/tests/against_kicad` to compare

mod beside_kicad;
mod choosing;
mod warning;
mod writing;

use std::{
    fs,
    path::{Path, PathBuf},
};

use gpui::{
    Entity, InputEvent, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent,
    TestAppContext, VisualTestContext, px, size,
};

use super::Stage;
use crate::{
    design::{Design, open::open_design},
    workspace::{Workspace, tests::open},
};

const SMALL: &str = include_str!("../../../../edit/tests/files/small.kicad_pcb");

/// A folder of a test alone, which goes when the test is done.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("ecad-export-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    /// Opens a board that is saved here.
    fn design(&self, board: &str) -> Design {
        let path = self.0.join("small.kicad_pcb");
        fs::write(&path, board).unwrap();
        open_design(&path).unwrap()
    }

    fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The window over a design, opened by its keys.
fn shown(design: Design, cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    let (view, cx) = open(design, cx);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    // High enough for all that is folded away.
    cx.simulate_resize(size(px(1480.), px(1700.)));
    cx.run_until_parked();
    cx.simulate_keystrokes("f f");
    (view, cx)
}

fn click(name: &'static str, cx: &mut VisualTestContext) {
    let place = cx.debug_bounds(name).unwrap_or_else(|| panic!("“{name}” is not shown"));
    cx.simulate_click(place.center(), Modifiers::default());
}

/// Clicks before anything in the background gets on.
fn click_at_once(name: &'static str, cx: &mut VisualTestContext) {
    let position = cx.debug_bounds(name).expect("it is shown").center();
    let (button, modifiers, click_count) = (MouseButton::Left, Modifiers::default(), 1);
    let down = MouseDownEvent {
        button,
        position,
        modifiers,
        click_count,
        first_mouse: false,
    };
    let up = MouseUpEvent {
        button,
        position,
        modifiers,
        click_count,
    };
    cx.update(|window, cx| {
        window.dispatch_event(down.to_platform_input(), cx);
        window.dispatch_event(up.to_platform_input(), cx);
    });
}

/// Presses Enter and lets it go, as a button that was clicked before goes by both.
fn enter(cx: &mut VisualTestContext) {
    let keystroke = Keystroke::parse("enter").unwrap();
    cx.simulate_event(KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(KeyUpEvent { keystroke });
}

/// The names of what is in a folder.
fn names(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut names: Vec<_> = entries.map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

/// How many files were written, when they were.
fn written(this: &Workspace) -> Option<usize> {
    match &this.export.stage {
        Stage::Done(outcome) => Some(outcome.report.files.len()),
        _ => None,
    }
}
