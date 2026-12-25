//! The whole set of files a board maker and an assembler need.
//!
//! - `names`: what the files are called.
//! - `folder`: putting them in a folder, all or none.
//! - `zip`: putting them in a zip file.
//! - `earlier`: knowing the files of an earlier export again.

mod earlier;
mod folder;
mod names;
mod zip;

use std::collections::HashSet;
use std::io;
use std::path::PathBuf;

use ecad_model::{Board, LayerId, LayerKind, Shape};
use rayon::prelude::*;

use crate::assembly::Positions;
use crate::finding::{Finding, FindingKind};
use crate::options::Options;
use crate::parts::PartsList;
use crate::progress::Progress;
use crate::{drill, gerber, ipc2581, job, odb, test_netlist};

pub use earlier::{Sums, strangers};
pub use names::safe as safe_name;

/// Every file in memory, and what to know about them.
#[derive(Clone, Debug, Default)]
pub struct Set {
    pub files: Vec<File>,
    pub findings: Vec<Finding>,
}

/// One file of a [`Set`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    pub name: String,
    /// What it holds, in a few words.
    pub about: String,
    pub contents: Vec<u8>,
}

impl File {
    /// What it holds as text, or nothing when it is not text, such as a PDF.
    pub fn text(&self) -> &str {
        std::str::from_utf8(&self.contents).unwrap_or_default()
    }
}

/// Where a set goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// A folder, made if it is not there. Files in it with the same names are replaced.
    Folder(PathBuf),
    /// A zip file, replaced if it is there.
    Zip(PathBuf),
}

/// What was written.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub files: Vec<Written>,
    pub findings: Vec<Finding>,
    /// What [`strangers`] knows these files by, at the next export to the same place.
    pub sums: Sums,
}

/// One file that was written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Written {
    /// Its name in the folder or zip file.
    pub name: String,
    pub about: String,
    pub bytes: usize,
}

/// Makes every file and writes them. After an error the target is as it was.
pub fn export(board: &Board, options: &Options, target: &Target) -> io::Result<Report> {
    write(make(board, options), target, &Progress::default())
}

/// Writes the files of a set. After an error the target is as it was, and so it is when it was stopped, for which
/// the error is [`io::ErrorKind::Interrupted`].
pub fn write(set: Set, target: &Target, progress: &Progress) -> io::Result<Report> {
    let mut findings = set.findings;
    let mut sums = Sums::new();
    match target {
        Target::Folder(path) => {
            let others = folder::write(path, &set.files, progress)?;
            let sum = |f: &File| (f.name.clone(), earlier::sum(&f.contents));
            sums.extend(set.files.iter().map(sum));
            findings.extend(others.into_iter().map(|name| Finding {
                kind: FindingKind::OtherFile,
                what: name,
                layer: None,
                at: None,
            }));
        }
        Target::Zip(path) => {
            let sum = zip::write(path, &set.files, progress)?;
            sums.extend(earlier::name_of(path).map(|name| (name, sum)));
        }
    }
    let written = |f: File| Written {
        bytes: f.contents.len(),
        name: f.name,
        about: f.about,
    };
    let files = set.files.into_iter().map(written).collect();
    Ok(Report { files, findings, sums })
}

/// An error once the work was stopped.
fn go_on(progress: &Progress) -> io::Result<()> {
    if progress.is_stopped() {
        return Err(io::ErrorKind::Interrupted.into());
    }
    Ok(())
}

/// Makes every file in memory. A layer for drawings is left out when nothing is on it.
pub fn make(board: &Board, options: &Options) -> Set {
    make_watched(board, options, &Progress::default()).unwrap_or_default()
}

/// The same, for a thread that others follow. `None` when it was stopped.
pub fn make_watched(board: &Board, options: &Options, progress: &Progress) -> Option<Set> {
    let contents = options.contents;
    let name = names::safe(&options.name);
    let mut set = Set::default();
    let note = |kind, what: &str| Finding {
        kind,
        what: what.to_owned(),
        layer: None,
        at: None,
    };
    let not_read = options.not_read.iter().map(|what| note(FindingKind::NotRead, what));
    set.findings.extend(not_read);
    // Every layer is a step, and so are the drill files, those for the assembler and each file of the whole board.
    let layers = if contents.board { board.layers.len() + 1 } else { 0 };
    let whole = if contents.ipc2581 { ipc2581::steps(board) } else { 0 };
    let odb = if contents.odb { odb::steps(board) } else { 0 };
    progress.begin(layers + 1 + whole + odb);
    if contents.board {
        if !has_outline(board) {
            set.findings.push(note(FindingKind::NoOutline, ""));
        }
        let layers = add_layers(&mut set, board, options, &name, progress);
        if progress.is_stopped() {
            return None;
        }
        let job = job::document(board, &layers, options);
        set.add(format!("{name}-job.gbrjob"), "Job file", job);
        add_drills(&mut set, board, options, &name);
        let untold = drill::untold(board);
        set.findings
            .extend(untold.iter().map(|what| note(FindingKind::HolesToFinish, what)));
        progress.step();
    }
    add_assembly(&mut set, board, options, &name);
    progress.step();
    if contents.ipc2581 {
        let file = ipc2581::document(board, options, progress)?;
        set.add(format!("{name}-ipc2581.xml"), "IPC-2581", file);
    }
    if contents.odb {
        match odb::document(board, options, progress)? {
            Ok(packed) => set.files.push(File {
                name: format!("{name}-odb.tgz"),
                about: "ODB++".to_owned(),
                contents: packed,
            }),
            Err(why) => set
                .findings
                .push(note(FindingKind::NotRead, &format!("the ODB++ file, as {why}"))),
        }
    }
    if contents.test_netlist {
        set.add(
            format!("{name}.d356"),
            "Netlist for testing",
            test_netlist::document(board, options),
        );
    }
    // The same copper area can be unfilled on many layers.
    let mut seen = HashSet::new();
    set.findings.retain(|f| {
        let place = f.at.map(|p| (p.x, p.y));
        seen.insert((f.kind, f.what.clone(), place))
    });
    (!progress.is_stopped()).then_some(set)
}

fn add_drills(set: &mut Set, board: &Board, options: &Options, name: &str) {
    for pass in drill::passes(board) {
        let (file, about) = (format!("{name}-{}", pass.name()), pass.about());
        let map = drill::drawing(board, &pass, options);
        set.add(format!("{file}.drl"), &about, drill::document(board, &pass, options));
        let about = format!("Map of {}", about.to_lowercase());
        set.add(format!("{file}-map.gbr"), &about, map);
    }
}

fn add_assembly(set: &mut Set, board: &Board, options: &Options, name: &str) {
    if options.contents.positions {
        let positions = Positions::new(board, options);
        set.add(format!("{name}-positions.csv"), "Part positions", positions.csv());
        let about = "Part positions as KiCad writes them";
        set.add(format!("{name}-positions.pos"), about, positions.ascii(options));
    }
    if options.contents.parts {
        let list = PartsList::new(board, &options.list, None);
        set.add(format!("{name}-parts.csv"), "Parts list", list.csv(&list.lines));
    }
}

/// Adds the Gerber files, and gives the layers that have one with its name.
fn add_layers(
    set: &mut Set,
    board: &Board,
    options: &Options,
    name: &str,
    progress: &Progress,
) -> Vec<(LayerId, String)> {
    let ids: Vec<LayerId> = (0..board.layers.len().min(128)).map(|i| LayerId(i as u8)).collect();
    let made: Vec<_> = ids
        .into_par_iter()
        .filter_map(|id| {
            let is_wanted = options.layers.contains(id) && !progress.is_stopped();
            let made = is_wanted.then(|| (id, gerber::layer(board, id, options)));
            progress.step();
            made
        })
        .collect();
    let mut out = vec![];
    for (id, made) in made {
        let layer = &board.layers[id.0 as usize];
        set.findings.extend(made.findings);
        if made.is_empty && !is_always_made(layer.kind) {
            continue;
        }
        let file = format!("{name}-{}.gbr", names::layer(layer));
        let title = layer.title.as_deref().filter(|t| **t != *layer.name);
        let about = title.map_or(layer.name.to_string(), |t| format!("{} ({t})", layer.name));
        set.add(file.clone(), &about, made.text);
        out.push((id, file));
    }
    out
}

fn has_outline(board: &Board) -> bool {
    let on_edge = |s: &Shape| {
        board
            .layers
            .get(s.layer.0 as usize)
            .is_some_and(|l| l.kind == LayerKind::Edge)
    };
    board.shapes.iter().any(on_edge) || board.footprints.iter().any(|f| f.shapes.iter().any(on_edge))
}

/// Whether a maker would miss the file of an empty layer.
fn is_always_made(kind: LayerKind) -> bool {
    matches!(
        kind,
        LayerKind::Copper(_) | LayerKind::Mask | LayerKind::Paste | LayerKind::Silk | LayerKind::Edge
    )
}

impl Set {
    fn add(&mut self, name: String, about: &str, contents: String) {
        self.files.push(File {
            name,
            about: about.to_owned(),
            contents: contents.into_bytes(),
        });
    }
}

#[cfg(test)]
mod tests;
