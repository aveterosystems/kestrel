//! The whole board as an ODB++ product: the matrix of layers, the features on each, the drills, the profile, the
//! parts, the nets and the netlist for testing, packed in one tgz file. What is on each layer comes from the same
//! marks as the Gerber files, so the two always agree.
//!
//! The layout of the folders and files follows the ODB++ Design Format Specification 8.1, and what goes in was checked
//! against what kicad-cli 10.0.0 writes, from KiCad's pcbnew/pcb_io/odbpp.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//!
//! - `matrix`: the layers in their order, and the matrix file.
//! - `features`: one layer's lines, arcs, pads and surfaces.
//! - `parts`: packages, parts, nets and the netlist.
//! - `tar`: packing the folder.

mod features;
mod matrix;
mod parts;
mod tar;

use std::io;
use std::time::UNIX_EPOCH;

use ecad_model::{Board, LayerKind};

use self::features::Features;
use self::matrix::{OdbLayer, Of, folder_name};
use self::parts::Parts;
use crate::drill::passes;
use crate::gerber::time;
use crate::image::marks;
use crate::options::Options;
use crate::outline::rings;
use crate::progress::Progress;

/// How many steps of progress the product takes.
pub(crate) fn steps(board: &Board) -> usize {
    board.layers.len() + 1
}

/// The product as a tgz file. `None` when it was stopped.
pub(crate) fn document(board: &Board, options: &Options, progress: &Progress) -> Option<io::Result<Vec<u8>>> {
    // A short name keeps every path within what a tar file holds.
    let job: String = folder_name(&options.name).chars().take(40).collect();
    let passes = passes(board);
    let layers = matrix::layers(board, &passes);
    let copper: Vec<&OdbLayer> = layers.iter().filter(|l| is_copper(board, l.of)).collect();
    let mut parts = Parts::new(board);
    let mut files: Vec<(String, Vec<u8>)> = vec![];
    let step = format!("{job}/steps/pcb");
    for layer in &layers {
        if progress.is_stopped() {
            return None;
        }
        let mut features = Features::new(options.origin);
        match layer.of {
            Of::Board(id) => {
                let wired = copper.iter().position(|l| l.of == layer.of);
                for mark in marks(board, id, options).0 {
                    let first = features.mark(&mark);
                    let net = mark.owner.net.filter(|n| !n.is_empty() && *n != "N/C");
                    if let (Some(layer), Some(net)) = (wired, net.and_then(|n| board.net(n))) {
                        parts.wiring.entry(net).or_default().push((layer, first));
                    }
                }
                progress.step();
            }
            Of::Drill(i) => features.holes(&passes[i]),
            Of::Sheet(_) => {}
            Of::Parts(side) => {
                let text = parts.components(side, options.origin);
                files.push((format!("{step}/layers/{}/components", layer.name), text.into_bytes()));
            }
        }
        files.push((
            format!("{step}/layers/{}/features", layer.name),
            features.text().into_bytes(),
        ));
        files.push((format!("{step}/layers/{}/attrlist", layer.name), b"UNITS=MM\n".to_vec()));
    }
    let names: Vec<String> = copper.iter().map(|l| l.name.clone()).collect();
    let program = format!("{} {}", options.program.name, options.program.version);
    files.push((
        format!("{step}/eda/data"),
        parts.eda_data(&names, &program).into_bytes(),
    ));
    files.push((
        format!("{step}/netlists/cadnet/netlist"),
        parts.netlist(options.origin).into_bytes(),
    ));
    files.push((format!("{step}/profile"), profile(board, options).into_bytes()));
    files.push((format!("{step}/stephdr"), step_header().into_bytes()));
    files.push((
        format!("{job}/matrix/matrix"),
        matrix::matrix(board, &layers, &passes).into_bytes(),
    ));
    files.push((format!("{job}/misc/info"), info(&job, options).into_bytes()));
    let seconds = options.created.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let packed = tar::tgz(&files, seconds);
    progress.step();
    (!progress.is_stopped()).then_some(packed)
}

/// Whether a layer of the product is copper, which the nets refer to.
fn is_copper(board: &Board, of: Of) -> bool {
    let Of::Board(id) = of else {
        return false;
    };
    board
        .layers
        .get(usize::from(id.0))
        .is_some_and(|l| matches!(l.kind, LayerKind::Copper(_)))
}

/// The board's outline as one surface with its cut-outs.
fn profile(board: &Board, options: &Options) -> String {
    let mut features = Features::new(options.origin);
    if let Some(rings) = rings(board, options) {
        features.surface(&rings, 'P');
    }
    features.text()
}

fn step_header() -> String {
    "UNITS=MM\nX_DATUM=0\nY_DATUM=0\nX_ORIGIN=0\nY_ORIGIN=0\nTOP_ACTIVE=0\nBOTTOM_ACTIVE=0\nRIGHT_ACTIVE=0\nLEFT_ACTIVE=0\n\
     AFFECTING_BOM=\nAFFECTING_BOM_CHANGED=0\n"
        .to_owned()
}

/// What the product is and which program made it.
fn info(job: &str, options: &Options) -> String {
    // The file wants the date as 20261225.205239.
    let date: String = time(options.created)
        .chars()
        .filter(char::is_ascii_digit)
        .take(14)
        .collect();
    let date = format!("{}.{}", &date[..date.len().min(8)], &date[date.len().min(8)..]);
    let program = &options.program;
    format!(
        "JOB_NAME={job}\nUNITS=MM\nODB_VERSION_MAJOR=8\nODB_VERSION_MINOR=1\nODB_SOURCE={}\nCREATION_DATE={date}\n\
         SAVE_DATE={date}\nSAVE_APP={} {}\n",
        program.vendor, program.name, program.version
    )
}
