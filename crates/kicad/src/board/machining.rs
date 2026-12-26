//! What is drilled and cut out of plated holes again, of pads and vias alike.

use ecad_model::{BackDrill, Machining, Recess};

use super::reader::Reader;
use crate::Node;
use crate::values::{first_length, first_number, first_raw};

impl<'a> Reader<'a> {
    /// Takes in a word such as `(backdrill (size 0.5) (layers "B.Cu" "In2.Cu"))` or
    /// `(front_post_machining countersink (size 1) (angle 90))`. Says whether it was one.
    pub fn machining(&self, word: Node<'a>, machining: &mut Option<Box<Machining>>) -> bool {
        let back_drill = match word.head() {
            b"backdrill" => Some(0),
            b"tertiary_drill" => Some(1),
            _ => None,
        };
        let recess = match word.head() {
            b"front_post_machining" => Some(0),
            b"back_post_machining" => Some(1),
            _ => None,
        };
        if let Some((n, drill)) = back_drill.and_then(|n| Some((n, self.back_drill(word)?))) {
            let drills = &mut machining.get_or_insert_default().back_drills;
            // As KiCad, the side is told by where the drill starts, not by its word: KiCad 10.0 wrote the top one second.
            let (front, back) = self.layers.outer_copper();
            let side = match drill.span.0 {
                start if start == front => 0,
                start if start == back => 1,
                _ => n,
            };
            let side = if drills[side].is_some() { 1 - side } else { side };
            drills[side] = Some(drill);
        }
        if let Some((n, recess)) = recess.and_then(|n| Some((n, read_recess(word)?))) {
            machining.get_or_insert_default().recesses[n] = Some(recess);
        }
        back_drill.is_some() || recess.is_some()
    }

    /// Nothing without a size and two layers of this board, which KiCad does not drill either.
    fn back_drill(&self, word: Node<'a>) -> Option<BackDrill> {
        let width = word.get("size").and_then(first_length).filter(|width| *width > 0)?;
        let mut ends = word.get("layers")?.args().filter_map(|name| self.layers.named(name));
        Some(BackDrill {
            width,
            span: (ends.next()?, ends.next()?),
        })
    }
}

fn read_recess(word: Node) -> Option<Recess> {
    let is_cone = match first_raw(word) {
        b"counterbore" => false,
        b"countersink" => true,
        _ => return None,
    };
    let length = |name: &str| word.get(name).and_then(first_length).unwrap_or(0);
    let angle = word.get("angle").and_then(first_number).unwrap_or(0.0);
    Some(Recess {
        width: length("size"),
        depth: length("depth"),
        cone: is_cone.then_some(angle),
    })
}
