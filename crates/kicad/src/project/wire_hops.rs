//! How wires cross on the sheets of a project, as its file has it.

use std::path::Path;

use ecad_model::WireHops;
use serde_json::Value;

use super::{Project, open_project};
use crate::Error;
use crate::json_text::{JsonText, Step::Key};
use crate::write::project_settings;

/// Where the project file has the size of the arcs.
const PLACE: [&str; 3] = ["schematic", "drawing", "hop_over_size_choice"];

/// Without a size that is known wires cross as plain lines, as in KiCad.
pub(super) fn read(json: &Value) -> WireHops {
    let place = PLACE.iter().fold(json, |json, key| &json[key]).as_u64();
    let known = place.and_then(|place| WireHops::ALL.get(usize::try_from(place).ok()?));
    known.copied().unwrap_or_default()
}

/// How wires cross by a project file. As usual if it can't be read.
pub fn load_wire_hops(path: &Path) -> WireHops {
    let project = Project::read(path).ok().flatten();
    project.map(|project| project.wire_hops).unwrap_or_default()
}

/// The text of a project file with another size. All else in it stays. `text` is what it is to hold already, if that is
/// not what is on disk.
pub fn wire_hops_text(path: &Path, text: Option<String>, hops: WireHops) -> Result<String, Error> {
    let whole = |text: String| JsonText::new(text).map_err(|e| Error::file(path, e.into()));
    let mut file = match text {
        Some(text) => whole(text)?,
        None => match open_project(path)? {
            Some(file) => file,
            None => whole(project_settings(
                &path.file_stem().unwrap_or_default().to_string_lossy(),
            ))?,
        },
    };
    let place = WireHops::ALL.iter().position(|one| *one == hops).unwrap_or_default();
    file.set(&PLACE.map(Key), &place.into());
    Ok(file.into_text())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_size_is_written_beside_what_is_there() {
        let path = Path::new("none.kicad_pro");
        let text = r#"{"schematic": {"drawing": {"dashed_lines_gap_length_ratio":  3.0}, "legacy": 1}}"#;
        let hops = |text: &str| read(&serde_json::from_str(text).unwrap());
        assert_eq!(hops(text), WireHops::Off);
        let written = wire_hops_text(path, Some(text.into()), WireHops::Medium).unwrap();
        assert!(written.contains("\"dashed_lines_gap_length_ratio\":  3.0"), "{written}");
        // KiCad's own number for the size in the middle.
        assert!(written.contains("\"hop_over_size_choice\": 3"), "{written}");
        assert_eq!(hops(&written), WireHops::Medium);
        assert_eq!(
            hops(&wire_hops_text(path, Some("{}".into()), WireHops::Largest).unwrap()),
            WireHops::Largest
        );
        // A size from a later version of KiCad.
        assert_eq!(
            hops(r#"{"schematic": {"drawing": {"hop_over_size_choice": 9}}}"#),
            WireHops::Off
        );
    }
}
