//! The whole set of files a board maker and an assembler need.
//!
//! - `names`: what the files are called.
//! - `folder`: putting them in a folder, all or none.
//! - `zip`: putting them in a zip file.

mod folder;
mod names;
mod zip;

use std::collections::HashSet;
use std::io;
use std::path::PathBuf;

use ecad_model::{Board, LayerId, LayerKind, Shape};
use rayon::prelude::*;

use crate::assembly::{Positions, list};
use crate::finding::{Finding, FindingKind};
use crate::options::Options;
use crate::{drill, gerber, job};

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
    pub contents: String,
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
    let set = make(board, options);
    let mut findings = set.findings;
    match target {
        Target::Folder(path) => {
            let others = folder::write(path, &set.files)?;
            findings.extend(others.into_iter().map(|name| Finding {
                kind: FindingKind::OtherFile,
                what: name,
                layer: None,
                at: None,
            }));
        }
        Target::Zip(path) => zip::write(path, &set.files)?,
    }
    let written = |f: File| Written {
        bytes: f.contents.len(),
        name: f.name,
        about: f.about,
    };
    let files = set.files.into_iter().map(written).collect();
    Ok(Report { files, findings })
}

/// Makes every file in memory. A layer for drawings is left out when nothing is on it.
pub fn make(board: &Board, options: &Options) -> Set {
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
    if !has_outline(board) {
        set.findings.push(note(FindingKind::NoOutline, ""));
    }
    let layers = add_layers(&mut set, board, options, &name);
    let job = job::document(board, &layers, options);
    set.add(format!("{name}-job.gbrjob"), "Job file", job);
    add_drills(&mut set, board, options, &name);
    add_assembly(&mut set, board, options, &name);
    // The same copper area can be unfilled on many layers.
    let mut seen = HashSet::new();
    set.findings.retain(|f| {
        let place = f.at.map(|p| (p.x, p.y));
        seen.insert((f.kind, f.what.clone(), place))
    });
    set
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
    let positions = Positions::new(board, options);
    set.add(format!("{name}-positions.csv"), "Part positions", positions.csv());
    let about = "Part positions as KiCad writes them";
    set.add(format!("{name}-positions.pos"), about, positions.ascii(options));
    let parts = list(board, &options.columns);
    set.add(format!("{name}-parts.csv"), "Parts list", parts);
}

/// Adds the Gerber files, and gives the layers that have one with its name.
fn add_layers(set: &mut Set, board: &Board, options: &Options, name: &str) -> Vec<(LayerId, String)> {
    let ids: Vec<LayerId> = (0..board.layers.len().min(128)).map(|i| LayerId(i as u8)).collect();
    let made: Vec<_> = ids
        .into_par_iter()
        .filter(|&id| options.layers.contains(id))
        .map(|id| (id, gerber::layer(board, id, options)))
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
            contents,
        });
    }
}

#[cfg(test)]
mod tests;
