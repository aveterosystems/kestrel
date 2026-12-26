//! The whole file: the board as one part, and the models of the parts placed beside it.

use ecad_fab::Progress;
use ecad_model::Board;
use ecad_render::three::{Library, Stack};
use ecad_step::Writer;

use crate::choice::{Choice, Made};
use crate::frame::Frame;
use crate::layers::{add_body, add_copper, add_silk};
use crate::parts::Parts;

/// How many steps of progress [`step`] takes, which whoever shares the progress adds before any work begins.
pub fn steps(board: &Board, choice: &Choice) -> usize {
    3 + if choice.parts { board.footprints.len() } else { 0 }
}

/// Makes the STEP file of a board, with its parts' models found through `library`. `None` when it was stopped.
pub fn step(board: &Board, choice: &Choice, library: &Library, progress: &Progress) -> Option<Made> {
    let stack = Stack::new(board);
    let frame = Frame::new(choice.origin, &stack);
    let mut writer = Writer::new(&choice.name);
    let mut notes = vec![];
    let pcb = writer.part(&format!("{}_PCB", choice.name));
    notes.extend(add_body(&mut writer, pcb, board, &stack, &frame));
    progress.step();
    if choice.copper {
        add_copper(&mut writer, pcb, board, &stack, &frame);
    }
    progress.step();
    if choice.silk {
        add_silk(&mut writer, pcb, board, &stack, &frame);
    }
    progress.step();
    writer.place(pcb, &format!("{}_PCB", choice.name), glam::DAffine3::IDENTITY);
    if choice.parts {
        let mut parts = Parts {
            board,
            library,
            frame: &frame,
            lands: stack.lands(),
            copied: Default::default(),
            notes: vec![],
        };
        for footprint in board.footprints.iter() {
            if progress.is_stopped() {
                return None;
            }
            parts.add(&mut writer, footprint);
            progress.step();
        }
        notes.append(&mut parts.notes);
    }
    let file = format!("{}.step", choice.name);
    Some(Made {
        text: writer.finish(&file, &choice.program),
        notes,
    })
}
