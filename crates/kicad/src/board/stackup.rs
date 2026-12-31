//! The physical stack: what each sheet of the board is made of and how thick it is.

use std::sync::Arc;

use ecad_model::{DielectricModel, Layer, LayerId, LayerKind, SpecialWork, StackKind, StackLayer};

use crate::Node;
use crate::notes::Notes;
use crate::values::{first_length, first_number, first_raw, first_text, shared_text};

/// Gives the sheets from the top down, and fills in what it says of the whole board.
pub(super) fn read_stackup<'a>(
    node: Node<'a>,
    layers: &[Layer],
    (finish, special): (&mut Option<Arc<str>>, &mut SpecialWork),
    notes: &mut Notes<'a>,
) -> Vec<StackLayer> {
    let mut stack: Vec<StackLayer> = Vec::new();
    for word in node.args() {
        match word.head() {
            b"layer" => {
                let name = first_text(word);
                let on_board = layers.iter().position(|l| l.name == name);
                if on_board.is_some() && stack.iter().any(|s| s.name == name) {
                    notes.problem("a second stack after the first", word);
                    break;
                }
                read_sheets(word, name, on_board.map(|n| (n, &layers[n])), &mut stack, notes);
            }
            b"copper_finish" => *finish = word.arg(0).map(shared_text),
            b"dielectric_constraints" => special.impedance = word.is_on(),
            b"edge_plating" => special.plated_edge = word.is_on(),
            b"edge_connector" => {
                special.edge_connector = word.is_on();
                special.slanted_connector = first_raw(word) == b"bevelled";
            }
            // Pads say it themselves.
            b"castellated_pads" => {}
            _ => notes.unknown(word),
        }
    }
    stack
}

/// One layer of the stack. Insulation may be made of several sheets, and each becomes one of its own.
fn read_sheets<'a>(
    node: Node<'a>,
    name: Arc<str>,
    on_board: Option<(usize, &Layer)>,
    stack: &mut Vec<StackLayer>,
    notes: &mut Notes<'a>,
) {
    let blank = StackLayer {
        name,
        kind: match on_board {
            Some((n, layer)) if matches!(layer.kind, LayerKind::Copper(_)) => StackKind::Copper(LayerId(n as u8)),
            Some(_) => StackKind::Finish,
            None => StackKind::Core,
        },
        thickness: 0,
        material: None,
        colour: None,
        permittivity: None,
        loss_tangent: None,
        roughness: Default::default(),
        spec_frequency: None,
        dielectric_model: DielectricModel::Constant,
    };
    let mut sheet = blank.clone();
    for word in node.args().skip(1) {
        match word.word() {
            b"addsublayer" => {
                let next = StackLayer {
                    kind: sheet.kind,
                    ..blank.clone()
                };
                stack.push(std::mem::replace(&mut sheet, next));
            }
            b"type" => {
                if on_board.is_none() && first_text(word).eq_ignore_ascii_case("prepreg") {
                    sheet.kind = StackKind::Prepreg;
                }
            }
            b"thickness" => sheet.thickness = first_length(word).unwrap_or(0),
            b"material" => sheet.material = word.arg(0).map(shared_text),
            b"color" => sheet.colour = word.arg(0).map(shared_text),
            b"epsilon_r" => sheet.permittivity = first_number(word),
            b"loss_tangent" => sheet.loss_tangent = first_number(word),
            b"spec_frequency" => sheet.spec_frequency = first_number(word),
            b"dielectric_model" => match first_raw(word) {
                b"constant" => sheet.dielectric_model = DielectricModel::Constant,
                b"djordjevic_sarkar" => sheet.dielectric_model = DielectricModel::DjordjevicSarkar,
                _ => notes.unknown(word),
            },
            _ => notes.unknown(word),
        }
    }
    stack.push(sheet);
}
