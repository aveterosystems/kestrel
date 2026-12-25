//! The layers of the board, what each is for, and the physical stack with its materials.

use ecad_model::{Board, CopperUse, LayerKind, Side, StackKind, StackLayer};

use super::xml::{Xml, mm, name, number};
use crate::drill::Pass;

/// A layer as the file names it, and what it is for.
pub(super) struct FileLayer {
    pub name: String,
    pub function: &'static str,
    pub side: &'static str,
    /// For drill layers, the copper layers they run between.
    pub span: Option<(String, String)>,
}

/// Every layer: those drawn on, the sheets between copper, and the passes of the drill.
pub(super) fn layers(board: &Board, passes: &[Pass]) -> Vec<FileLayer> {
    let drawn = board.layers.iter().map(|layer| FileLayer {
        name: name(&layer.name),
        function: function(layer.kind),
        side: match (layer.kind, layer.side) {
            (LayerKind::Edge | LayerKind::User | LayerKind::Margin, _) => "NONE",
            (_, Side::Top) => "TOP",
            (_, Side::Inner) => "INTERNAL",
            (_, Side::Bottom) => "BOTTOM",
        },
        span: None,
    });
    let names = sheet_names(board);
    let sheets = board
        .stackup
        .iter()
        .zip(&names)
        .filter(|(s, _)| is_dielectric(s))
        .map(|(sheet, name)| FileLayer {
            name: name.clone(),
            function: if sheet.kind == StackKind::Core {
                "DIELCORE"
            } else {
                "DIELPREG"
            },
            side: "INTERNAL",
            span: None,
        });
    let copper: Vec<String> = board.copper().map(|l| name(&board.layers[l.0 as usize].name)).collect();
    let end = |number: usize| copper.get(number.saturating_sub(1)).cloned().unwrap_or_default();
    let drills = passes.iter().filter(|p| !p.tools.is_empty()).map(|pass| FileLayer {
        name: drill_layer(pass),
        function: "DRILL",
        side: "ALL",
        span: Some((end(pass.from), end(pass.to))),
    });
    drawn.chain(sheets).chain(drills).collect()
}

/// The layer of the file that holds the holes of one pass.
pub(super) fn drill_layer(pass: &Pass) -> String {
    format!("Drill_{}", pass.name())
}

/// The materials of the stack, which the stack refers to by name.
pub(super) fn specs(board: &Board, xml: &mut Xml) {
    for (sheet, name) in board.stackup.iter().zip(sheet_names(board)) {
        let properties = [
            ("MATERIAL", sheet.material.as_deref().map(|m| ("text", m.to_owned()))),
            ("DIELECTRIC_CONSTANT", sheet.permittivity.map(|v| ("value", number(v)))),
            ("LOSS_TANGENT", sheet.loss_tangent.map(|v| ("value", number(v)))),
        ];
        if properties.iter().all(|(_, p)| p.is_none()) {
            continue;
        }
        xml.open("Spec", &[("name", spec(&name))]);
        for (kind, property) in properties {
            let Some((key, value)) = property else { continue };
            let tag = if kind == "MATERIAL" { "General" } else { "Dielectric" };
            xml.open(tag, &[("type", kind.to_owned())]);
            xml.empty("Property", &[(key, value)]);
            xml.close();
        }
        xml.close();
    }
}

/// The layers in their order through the board, with their thicknesses.
pub(super) fn stack(board: &Board, xml: &mut Xml) {
    if board.stackup.is_empty() {
        return;
    }
    let thickness = mm(board.thickness.max(board.stackup.iter().map(|s| s.thickness).sum()));
    let tolerances = || [("tolPlus", "0".to_owned()), ("tolMinus", "0".to_owned())];
    let mut attributes = vec![
        ("name", "Primary_Stackup".to_owned()),
        ("overallThickness", thickness.clone()),
    ];
    attributes.extend(tolerances());
    attributes.extend([
        ("whereMeasured", "MASK".to_owned()),
        ("stackupStatus", "PROPOSED".to_owned()),
    ]);
    xml.open("Stackup", &attributes);
    let mut attributes = vec![("name", "Primary_Stackup_Group".to_owned()), ("thickness", thickness)];
    attributes.extend(tolerances());
    xml.open("StackupGroup", &attributes);
    for (sequence, (sheet, name)) in board.stackup.iter().zip(sheet_names(board)).enumerate() {
        let mut attributes = vec![("layerOrGroupRef", name.clone()), ("thickness", mm(sheet.thickness))];
        attributes.extend(tolerances());
        attributes.push(("sequence", sequence.to_string()));
        let has_spec = sheet.material.is_some() || sheet.permittivity.is_some() || sheet.loss_tangent.is_some();
        if has_spec {
            xml.open("StackupLayer", &attributes);
            xml.empty("SpecRef", &[("id", spec(&name))]);
            xml.close();
        } else {
            xml.empty("StackupLayer", &attributes);
        }
    }
    xml.close();
    xml.close();
}

/// Sheets of the stack that are not on the list of layers drawn on.
fn is_dielectric(sheet: &StackLayer) -> bool {
    matches!(sheet.kind, StackKind::Core | StackKind::Prepreg)
}

fn spec(sheet: &str) -> String {
    format!("SPEC_{sheet}")
}

/// What the file calls each sheet of the stack. Sheets of one dielectric share a name in the board, and get a number
/// after it here.
fn sheet_names(board: &Board) -> Vec<String> {
    let mut seen: std::collections::HashMap<String, usize> = Default::default();
    let unique = |sheet: &StackLayer| {
        let plain = name(&sheet.name);
        let count = seen.entry(plain.clone()).or_default();
        *count += 1;
        if *count == 1 { plain } else { format!("{plain}_{count}") }
    };
    board.stackup.iter().map(unique).collect()
}

fn function(kind: LayerKind) -> &'static str {
    match kind {
        LayerKind::Copper(CopperUse::Power) => "PLANE",
        LayerKind::Copper(CopperUse::Mixed) => "MIXED",
        LayerKind::Copper(_) => "SIGNAL",
        LayerKind::Silk => "SILKSCREEN",
        LayerKind::Mask => "SOLDERMASK",
        LayerKind::Paste => "SOLDERPASTE",
        LayerKind::Adhesive => "GLUE",
        LayerKind::Courtyard => "COURTYARD",
        LayerKind::Fab => "ASSEMBLY",
        LayerKind::Edge => "BOARD_OUTLINE",
        LayerKind::Margin | LayerKind::User => "DOCUMENT",
    }
}
