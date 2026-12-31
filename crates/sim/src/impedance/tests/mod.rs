//! Checks against outside truth. Run with `--nocapture` to see the errors.

mod along;
mod behaviour;
mod care;
mod coupled;
mod edge;
mod exact;
mod formulas;
mod laminate;
mod losses;
mod noise;
mod openings;
mod published;
mod rough;
mod search;
mod speed;
mod spread;

use std::sync::Arc;

use ecad_model::{Board, CopperUse, Layer, LayerId, LayerKind, Roughness, Side, StackKind, StackLayer, mm};

use super::Stackup;

/// Prints a figure beside the truth, and fails when they are further apart than `limit` percent.
fn compare(name: &str, here: f64, truth: f64, limit: f64) {
    let error = (here / truth - 1.0) * 100.0;
    println!("{name:<58} {here:>10.4} {truth:>10.4} {error:>+8.3} %");
    assert!(error.abs() <= limit, "{name}: {here} is {error:+.3} % off {truth}");
}

/// A sheet of a made-up stackup.
#[derive(Clone, Copy)]
enum Sheet {
    /// Thickness in micrometres, dielectric constant and loss tangent.
    Core(f64, f64, f64),
    Prepreg(f64, f64, f64),
    /// Thickness and ten-point roughness Rz of both faces, in micrometres.
    Copper(f64, f64),
    /// Thickness in micrometres and dielectric constant.
    Mask(f64, f64),
}

/// A board with this stack, top first. Copper layers count from 0.
fn board(sheets: &[Sheet]) -> Board {
    let mut layers = Vec::new();
    let mut stack = Vec::new();
    for (i, sheet) in sheets.iter().enumerate() {
        let (kind, name, thickness, medium) = match *sheet {
            Sheet::Core(t, e, d) => (StackKind::Core, "core".to_string(), t, Some((e, d))),
            Sheet::Prepreg(t, e, d) => (StackKind::Prepreg, "prepreg".to_string(), t, Some((e, d))),
            Sheet::Mask(t, e) => {
                let name = if i == 0 { "F.Mask" } else { "B.Mask" };
                (StackKind::Finish, name.to_string(), t, Some((e, 0.0)))
            }
            Sheet::Copper(t, _) => {
                let id = LayerId(layers.len() as u8);
                let name = format!("L{}.Cu", layers.len() + 1);
                layers.push(Layer {
                    name: name.as_str().into(),
                    title: None,
                    kind: LayerKind::Copper(CopperUse::Signal),
                    side: Side::Inner,
                });
                (StackKind::Copper(id), name, t, None)
            }
        };
        stack.push(StackLayer {
            name: name.into(),
            kind,
            thickness: mm(thickness * 1e-3),
            material: None,
            colour: None,
            permittivity: medium.map(|m| m.0),
            loss_tangent: medium.map(|m| m.1),
            roughness: match sheet {
                Sheet::Copper(_, rough) => Roughness {
                    upper: Some(mm(rough * 1e-3)),
                    lower: Some(mm(rough * 1e-3)),
                },
                _ => Roughness::default(),
            },
            spec_frequency: None,
            dielectric_model: Default::default(),
        });
    }
    Board {
        layers: Arc::new(layers),
        stackup: Arc::new(stack),
        ..Default::default()
    }
}

/// The same with tracks as rectangles, as formulas take them.
fn square_stack(sheets: &[Sheet]) -> Stackup {
    let mut stack = Stackup::new(&board(sheets)).unwrap();
    stack.taper = 0.0;
    stack
}
