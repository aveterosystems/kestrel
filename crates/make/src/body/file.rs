//! A body as a STEP file. The lines of the description are in it as a comment, so that it can be changed later.

use ecad_step::{Mesh, Writer};
use glam::{DAffine3, DVec3};

use super::{Body, Built};

/// What the comment with the description starts with.
const BEFORE: &str = "/* Body in lines\n";

/// The file of a body under the name of its footprint. `program` is what made it.
pub fn step(body: &Body, built: &Built, name: &str, program: &str) -> String {
    let mut writer = Writer::new(name);
    for piece in &built.pieces {
        let part = writer.part(&piece.name);
        match &piece.turned {
            Some((rings, to)) => writer.turned(part, piece.material.colour(), rings, *to),
            None => writer.solid(
                part,
                &Mesh {
                    pieces: vec![piece.coloured(DVec3::ZERO)],
                    ..Default::default()
                },
            ),
        };
        for (i, at) in piece.copies.iter().enumerate() {
            let name = match piece.pads.get(i) {
                Some((number, _)) => format!("Pin {number}"),
                None => piece.name.clone(),
            };
            writer.place(part, &name, DAffine3::from_translation(*at));
        }
    }
    let text = writer.finish(&format!("{name}.step"), program);
    let lines = body.to_string().replace("*/", "* /");
    text.replacen("\nDATA;\n", &format!("\n{BEFORE}{lines}*/\nDATA;\n"), 1)
}

/// The lines of the description in a file that [`step`] wrote.
pub fn description(file: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(file);
    let (_, after) = text.split_once(BEFORE)?;
    Some(after.split_once("*/")?.0.to_owned())
}
