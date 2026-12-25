//! The job file: what the board is like and which Gerber file is which layer.
//!
//! The format is that of the Gerber Job Format Specification by Ucamco. What goes in follows
//! GERBER_JOBFILE_WRITER in KiCad's pcbnew/exporters/gerber_jobfile_writer.cpp.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use ecad_model::{
    Board, LayerId, LayerKind, LayerSet, NetId, Nm, PadUse, Point, Rect, Side, StackKind, StackLayer, to_mm,
};
use serde_json::{Map, Value, json};

use crate::gerber::{of_layer, project, time};
use crate::image::{Ink, TOLERANCE, marks};
use crate::options::Options;

/// The job file for these layers and the names of their files.
pub(crate) fn document(board: &Board, files: &[(LayerId, String)], options: &Options) -> String {
    let [name, identity, revision] = project(board, options);
    let program = &options.program;
    let mut general = json!({
        "ProjectId": { "Name": name, "GUID": identity, "Revision": revision },
        "LayerNumber": board.copper().count(),
    });
    if board.thickness > 0 {
        general["BoardThickness"] = to_mm(board.thickness).into();
    }
    if let Some((x, y)) = size(board, options) {
        general["Size"] = json!({ "X": to_mm(x), "Y": to_mm(y) });
    }
    if let Some(finish) = board.finish.as_deref().filter(|f| !f.is_empty()) {
        general["Finish"] = finish.into();
    }
    let any_pad = |used_as| {
        board
            .footprints
            .iter()
            .flat_map(|f| &f.pads)
            .any(|p| p.used_as == used_as)
    };
    let special = board.special;
    for (what, is_so) in [
        ("ImpedanceControlled", special.impedance),
        ("Castellated", any_pad(PadUse::Castellated)),
        ("Press-fit", any_pad(PadUse::PressFit)),
        ("EdgePlating", special.plated_edge),
        ("EdgeConnector", special.edge_connector),
        ("EdgeConnectorBevelled", special.slanted_connector),
    ] {
        if is_so {
            general[what] = true.into();
        }
    }
    let job = json!({
        "Header": {
            "GenerationSoftware": {
                "Vendor": program.vendor,
                "Application": program.name,
                "Version": program.version,
            },
            "CreationDate": time(options.created),
        },
        "GeneralSpecs": general,
        "DesignRules": design_rules(board),
        "FilesAttributes": files.iter().filter_map(|(id, name)| file(board, *id, name)).collect::<Vec<_>>(),
        "MaterialStackup": material(board),
    });
    format!("{job:#}\n")
}

/// Width and height of the board's edge, without the width of the lines that draw it.
fn size(board: &Board, options: &Options) -> Option<(Nm, Nm)> {
    let edge = board.layers.iter().position(|l| l.kind == LayerKind::Edge)?;
    let points = marks(board, LayerId(edge as u8), options)
        .0
        .into_iter()
        .flat_map(|m| match m.ink {
            Ink::Line { start, end, .. } => vec![start, end],
            Ink::Arc { arc, .. } => arc.flatten(TOLERANCE),
            ink => ink.outline().concat().concat(),
        });
    let bounds = Rect::around(points.collect::<Vec<Point>>());
    (!bounds.is_empty()).then(|| (bounds.max.x - bounds.min.x, bounds.max.y - bounds.min.y))
}

/// The smallest gaps and widths, for the outer copper layers and for the inner ones.
fn design_rules(board: &Board) -> Vec<Value> {
    let is_outer = |l: LayerId| board.layers.get(l.0 as usize).is_some_and(|l| l.side != Side::Inner);
    let side = |outer: bool| -> Vec<LayerId> { board.copper().filter(|&l| is_outer(l) == outer).collect() };
    [("Outer", side(true)), ("Inner", side(false))]
        .into_iter()
        .filter(|(_, layers)| !layers.is_empty())
        .map(|(name, layers)| rules_on(board, name, &layers))
        .collect()
}

fn rules_on(board: &Board, name: &str, layers: &[LayerId]) -> Value {
    let on = |set: LayerSet| layers.iter().any(|&l| set.contains(l));
    let classes = board.classes.iter().filter_map(|c| c.clearance).min();
    let pads = board
        .footprints
        .iter()
        .flat_map(|f| f.pads.iter().map(move |p| (p, f.clearance)));
    let pads = pads.filter(|(p, _)| on(p.layers));
    let pads = pads.filter_map(|(p, part)| p.clearance.or(part).or(class_clearance(board, p.net)));
    let pads = pads.chain(class_clearance(board, NetId::NONE)).min();
    let areas = board.zones.iter().filter(|z| z.keepout.is_none() && on(z.layers));
    // The larger of an area's own clearance and that of its net holds.
    let areas = areas.map(|z| class_clearance(board, z.net).map_or(z.clearance, |c| c.max(z.clearance)));
    let areas = areas.filter(|&c| c > 0).min();
    let tracks = board.tracks.iter().filter(|t| layers.contains(&t.layer));
    let mut rules = Map::from_iter([("Layers".to_owned(), name.into())]);
    for (key, value) in [
        ("PadToPad", pads),
        ("PadToTrack", pads),
        ("TrackToTrack", classes),
        ("MinLineWidth", tracks.map(|t| t.width).min()),
        ("TrackToRegion", areas),
        ("RegionToRegion", areas),
    ] {
        // No gap may be smaller than the board's own least.
        let least = board.limits.clearance.filter(|_| key != "MinLineWidth").unwrap_or(0);
        if let Some(value) = value {
            rules.insert(key.to_owned(), to_mm(value.max(least)).into());
        }
    }
    rules.into()
}

fn class_clearance(board: &Board, net: NetId) -> Option<Nm> {
    let class = board.nets.get(net.0 as usize).map_or(0, |n| n.class);
    let of = |class: u32| board.classes.get(class as usize).and_then(|c| c.clearance);
    of(class).or(of(0))
}

/// `None` for layers the maker has no use for.
fn file(board: &Board, id: LayerId, name: &str) -> Option<Value> {
    let kind = board.layers.get(id.0 as usize)?.kind;
    let (function, positive) = of_layer(board, id);
    // The job format has its own words for some layers.
    let function = match kind {
        LayerKind::Courtyard | LayerKind::Margin => return None,
        LayerKind::Mask => function.replace("Soldermask", "SolderMask"),
        LayerKind::Paste => function.replace("Paste", "SolderPaste"),
        LayerKind::Edge => "Profile".to_owned(),
        LayerKind::User => "Other,User".to_owned(),
        _ => function,
    };
    let polarity = if positive == Some(false) {
        "Negative"
    } else {
        "Positive"
    };
    Some(json!({ "Path": name, "FileFunction": function, "FilePolarity": polarity }))
}

fn material(board: &Board) -> Vec<Value> {
    let stack = &board.stackup;
    let is_copper = |s: &&StackLayer| matches!(s.kind, StackKind::Copper(_));
    let rows = stack.iter().enumerate().map(|(i, sheet)| {
        let mut row = Map::from_iter([("Type".to_owned(), kind(board, sheet).into())]);
        let name = match sheet.kind {
            StackKind::Core | StackKind::Prepreg => {
                let above = stack[..i].iter().rfind(is_copper).map_or("", |s| &s.name);
                let below = stack[i..].iter().find(is_copper).map_or("", |s| &s.name);
                let what = if sheet.kind == StackKind::Core {
                    "core"
                } else {
                    "prepreg"
                };
                row.insert("Notes".to_owned(), format!("{what}, from {above} to {below}").into());
                format!("{above}/{below}")
            }
            _ => sheet.name.to_string(),
        };
        row.insert("Name".to_owned(), name.into());
        if sheet.thickness > 0 {
            row.insert("Thickness".to_owned(), to_mm(sheet.thickness).into());
        }
        let number = |v: f64| Value::from(v.to_string());
        // Asking for these where nothing needs them only makes a board dearer.
        let is_kept = board.special.impedance;
        let more = [
            ("Material", sheet.material.as_deref().map(Value::from)),
            ("Color", sheet.colour.as_deref().map(|c| colour(c).into())),
            (
                "DielectricConstant",
                sheet.permittivity.filter(|v| is_kept && *v > 1.0).map(number),
            ),
            (
                "LossTangent",
                sheet.loss_tangent.filter(|v| is_kept && *v > 0.0).map(number),
            ),
        ];
        for (key, value) in more {
            if let Some(value) = value {
                row.insert(key.to_owned(), value);
            }
        }
        row.into()
    });
    rows.collect()
}

fn kind(board: &Board, sheet: &StackLayer) -> &'static str {
    let finish = || {
        board
            .layer(&sheet.name)
            .and_then(|l| board.layers.get(l.0 as usize))
            .map(|l| l.kind)
    };
    match sheet.kind {
        StackKind::Copper(_) => "Copper",
        StackKind::Core | StackKind::Prepreg => "Dielectric",
        StackKind::Finish => match finish() {
            Some(LayerKind::Silk) => "Legend",
            Some(LayerKind::Paste) => "SolderPaste",
            _ => "SolderMask",
        },
    }
}

/// A colour by its name, or `R255G255B255` for one given as `#ffffff`.
fn colour(name: &str) -> String {
    let part = |i: usize| name.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok());
    match (name.starts_with('#'), part(1), part(3), part(5)) {
        (true, Some(r), Some(g), Some(b)) => format!("R{r}G{g}B{b}"),
        _ => name.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_are_written_as_the_format_asks() {
        for (name, written) in [
            ("#0A10ff80", "R10G16B255"),
            ("Green", "Green"),
            ("#é", "#é"),
            ("#12", "#12"),
        ] {
            assert_eq!(colour(name), written);
        }
    }
}
