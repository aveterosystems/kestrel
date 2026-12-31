//! The layers of the example board, and what they are made of.

use ecad_model::*;

/// Name, thickness in micrometres, material, permittivity, loss.
type Ply = (&'static str, f64, &'static str, Option<f64>, Option<f64>);

const STACK: [Ply; 15] = [
    ("F.Cu", 35., "Copper", None, None),
    ("", 100., "FR4", Some(4.5), Some(0.02)),
    ("In1.Cu", 35., "Copper", None, None),
    ("core", 300., "FR4", Some(4.6), Some(0.02)),
    ("In2.Cu", 35., "Copper", None, None),
    ("", 100., "FR4", Some(4.5), Some(0.02)),
    ("In3.Cu", 35., "Copper", None, None),
    ("core", 300., "FR4", Some(4.6), Some(0.02)),
    ("In4.Cu", 35., "Copper", None, None),
    ("", 100., "FR4", Some(4.5), Some(0.02)),
    ("In5.Cu", 35., "Copper", None, None),
    ("core", 300., "FR4", Some(4.6), Some(0.02)),
    ("In6.Cu", 35., "Copper", None, None),
    ("", 100., "FR4", Some(4.5), Some(0.02)),
    ("B.Cu", 35., "Copper", None, None),
];

/// The copper from the top, then the layers on the outside, and the edge last.
pub(crate) fn layers() -> Vec<Layer> {
    let layer = |name: &str, kind, side| Layer {
        name: name.into(),
        title: None,
        kind,
        side,
    };
    let mut layers: Vec<Layer> = STACK
        .iter()
        .filter(|s| s.0.ends_with(".Cu"))
        .map(|s| {
            let side = match s.0 {
                "F.Cu" => Side::Top,
                "B.Cu" => Side::Bottom,
                _ => Side::Inner,
            };
            layer(s.0, LayerKind::Copper(CopperUse::Signal), side)
        })
        .collect();
    for (name, kind) in [
        ("SilkS", LayerKind::Silk),
        ("Mask", LayerKind::Mask),
        ("Paste", LayerKind::Paste),
    ] {
        layers.push(layer(&format!("F.{name}"), kind, Side::Top));
        layers.push(layer(&format!("B.{name}"), kind, Side::Bottom));
    }
    layers.push(layer("Edge.Cuts", LayerKind::Edge, Side::Top));
    layers
}

pub(crate) fn stackup() -> Vec<StackLayer> {
    let mask = |name: &str| StackLayer {
        name: name.into(),
        kind: StackKind::Finish,
        thickness: 10_000,
        material: None,
        colour: Some("Black".into()),
        permittivity: Some(3.3),
        loss_tangent: None,
        roughness: Default::default(),
        spec_frequency: None,
        dielectric_model: Default::default(),
    };
    let mut copper = 0;
    let mut stackup = vec![mask("F.Mask")];
    stackup.extend(STACK.iter().map(|&(name, thick, material, er, loss)| {
        let kind = if name.ends_with(".Cu") {
            copper += 1;
            StackKind::Copper(LayerId(copper - 1))
        } else if name == "core" {
            StackKind::Core
        } else {
            StackKind::Prepreg
        };
        StackLayer {
            name: name.into(),
            kind,
            thickness: (thick * 1e3) as Nm,
            material: Some(material.into()),
            colour: None,
            permittivity: er,
            loss_tangent: loss,
            roughness: Default::default(),
            spec_frequency: None,
            dielectric_model: Default::default(),
        }
    }));
    stackup.push(mask("B.Mask"));
    stackup
}
