//! What was asked for on the command line.

use std::path::PathBuf;

/// What the command line asked for. All but the file are for testing the window.
#[derive(Default)]
pub(crate) struct Arguments {
    pub(crate) file: Option<PathBuf>,
    /// Commands to run once the window is up, and the file is open if there is one.
    pub(crate) run: Vec<String>,
    /// A net or part to select once the design is open.
    pub(crate) select: Option<String>,
    /// What to search for in the part browser.
    pub(crate) find: Option<String>,
    /// Rows in a large made-up design.
    pub(crate) big: Option<u32>,
    pub(crate) size: Option<(f32, f32)>,
    /// Draws the menu bar in the window, as on Windows and Linux.
    pub(crate) menubar: bool,
    pub(crate) measure: bool,
    /// Installs a package in the place of this program and quits, to try that it can.
    pub(crate) update_from: Option<PathBuf>,
    /// Leaves the keyboard with the program that is in use, for pictures and timings beside other work.
    pub(crate) behind: bool,
}

impl Arguments {
    /// Reads the command line. What is not an option is the file to open.
    pub(crate) fn read() -> Self {
        let mut out = Self::default();
        let mut args = std::env::args().skip(1);
        while let Some(a) = args.next() {
            match a.as_str() {
                "--run" => out.run = args.next().unwrap_or_default().split(',').map(str::to_owned).collect(),
                "--select" => out.select = args.next(),
                "--find" => out.find = args.next(),
                "--big" => out.big = args.next().and_then(|n| n.parse().ok()),
                "--size" => {
                    out.size = args.next().and_then(|s| {
                        s.split_once('x')
                            .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
                    });
                }
                "--menubar" => out.menubar = true,
                "--measure" => out.measure = true,
                "--update-from" => out.update_from = args.next().map(PathBuf::from),
                "--behind" => out.behind = true,
                _ => out.file = Some(a.into()),
            }
        }
        out
    }
}
