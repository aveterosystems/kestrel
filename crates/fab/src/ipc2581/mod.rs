//! The whole board in one IPC-2581 revision C file: the stack and its materials, every layer's copper and drawings,
//! the holes, the parts, the nets and the bill of materials. What is on each layer comes from the same marks as the
//! Gerber files, so the two always agree.
//!
//! The file follows the IPC-2581C schema; which elements to fill was checked against what kicad-cli 10.0.0 writes,
//! from KiCad's pcbnew/pcb_io/ipc2581/pcb_io_ipc2581.cpp.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//!
//! - `xml`: writing elements, and lengths as the file has them.
//! - `dictionary`: pad shapes and line widths, each written once.
//! - `stackup`: the layers, the stack and its materials.
//! - `profile`: the board's outline.
//! - `features`: what is on each layer, and the holes.
//! - `parts`: packages, parts, nets and the bill of materials.

mod dictionary;
mod features;
mod parts;
mod profile;
mod stackup;
mod xml;

use ecad_model::{Board, LayerId};

use self::dictionary::Dictionary;
use self::xml::{Xml, name};
use crate::drill::passes;
use crate::gerber::time;
use crate::options::Options;
use crate::progress::Progress;

/// How many steps of progress the file takes.
pub(crate) fn steps(board: &Board) -> usize {
    board.layers.len() + 1
}

/// The whole file. `None` when it was stopped.
pub(crate) fn document(board: &Board, options: &Options, progress: &Progress) -> Option<String> {
    let step = name(&options.name);
    let passes = passes(board);
    let layers = stackup::layers(board, &passes);
    let mut dictionary = Dictionary::default();
    let mut body = Xml::default();
    let packages = parts::packages(board, &mut body, &mut dictionary);
    parts::components(board, &packages, options.origin, &mut body);
    parts::nets(board, &packages, &mut body);
    for id in (0..board.layers.len().min(128)).map(|i| LayerId(i as u8)) {
        if progress.is_stopped() {
            return None;
        }
        body.out.extend(features::layer(board, id, options, &mut dictionary));
        progress.step();
    }
    for pass in &passes {
        body.out.extend(features::holes(pass, options, progress));
    }
    let mut bill = Xml::default();
    parts::bill(board, &step, &packages, &mut bill);
    let mut xml = Xml::default();
    xml.out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    xml.open(
        "IPC-2581",
        &[
            ("revision", "C".to_owned()),
            ("xmlns", "http://webstds.ipc.org/2581".to_owned()),
            ("xmlns:xsi", "http://www.w3.org/2001/XMLSchema-instance".to_owned()),
        ],
    );
    content(&mut xml, &step, &layers, !bill.out.is_empty(), &dictionary);
    header(&mut xml, options);
    xml.out.push_str(&indented(&bill.out, 1));
    xml.open("Ecad", &[("name", "Design".to_owned())]);
    xml.open("CadHeader", &[("units", "MILLIMETER".to_owned())]);
    stackup::specs(board, &mut xml);
    xml.close();
    xml.open("CadData", &[]);
    for layer in &layers {
        let attributes = [
            ("name", layer.name.clone()),
            ("layerFunction", layer.function.to_owned()),
            ("side", layer.side.to_owned()),
            ("polarity", "POSITIVE".to_owned()),
        ];
        match &layer.span {
            Some((from, to)) => {
                xml.open("Layer", &attributes);
                xml.empty("Span", &[("fromLayer", from.clone()), ("toLayer", to.clone())]);
                xml.close();
            }
            None => xml.empty("Layer", &attributes),
        }
    }
    stackup::stack(board, &mut xml);
    xml.open("Step", &[("name", step.clone()), ("type", "BOARD".to_owned())]);
    xml.empty("Datum", &[("x", "0".to_owned()), ("y", "0".to_owned())]);
    profile::profile(board, options, &mut xml);
    xml.out.push_str(&indented(&body.out, 4));
    xml.close();
    xml.close();
    xml.close();
    xml.close();
    progress.step();
    (!progress.is_stopped()).then_some(xml.out)
}

/// What the file holds, and the dictionaries its features refer to.
fn content(xml: &mut Xml, step: &str, layers: &[stackup::FileLayer], has_bill: bool, dictionary: &Dictionary) {
    xml.open("Content", &[("roleRef", "Owner".to_owned())]);
    xml.empty("FunctionMode", &[("mode", "ASSEMBLY".to_owned())]);
    xml.empty("StepRef", &[("name", step.to_owned())]);
    for layer in layers {
        xml.empty("LayerRef", &[("name", layer.name.clone())]);
    }
    if has_bill {
        xml.empty("BomRef", &[("name", format!("{step}_BOM"))]);
    }
    dictionary.write(xml);
    xml.close();
}

/// Who sent the file, and from which program.
fn header(xml: &mut Xml, options: &Options) {
    let program = &options.program;
    let now = time(options.created);
    let unknown = || "UNKNOWN".to_owned();
    xml.open("LogisticHeader", &[]);
    xml.empty(
        "Role",
        &[("id", "Owner".to_owned()), ("roleFunction", "SENDER".to_owned())],
    );
    xml.empty("Enterprise", &[("id", unknown()), ("code", "NONE".to_owned())]);
    xml.empty(
        "Person",
        &[
            ("name", unknown()),
            ("enterpriseRef", unknown()),
            ("roleRef", "Owner".to_owned()),
        ],
    );
    xml.close();
    let record = [
        ("number", "1".to_owned()),
        ("origination", now.clone()),
        ("software", program.name.clone()),
        ("lastChange", now),
    ];
    xml.open("HistoryRecord", &record);
    xml.open(
        "FileRevision",
        &[("fileRevisionId", "1".to_owned()), ("comment", String::new())],
    );
    let package = [
        ("name", program.name.clone()),
        ("revision", program.version.clone()),
        ("vendor", program.vendor.clone()),
    ];
    xml.open("SoftwarePackage", &package);
    xml.empty("Certification", &[("certificationStatus", "SELFTEST".to_owned())]);
    xml.close();
    xml.close();
    xml.close();
}

/// Text written on its own, moved in to where it goes.
fn indented(text: &str, depth: usize) -> String {
    let pad = "  ".repeat(depth);
    text.lines().map(|line| format!("{pad}{line}\n")).collect()
}
