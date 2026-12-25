//! The project's own file, which stands beside KiCad's and has what they have no place for: which layers vias may run
//! between, and the choices of output sets that a KiCad job set cannot hold.
//!
//! It is JSON with a version number. What this version does not know in it is kept, and a file that it cannot read, or
//! that is from a newer version, is never written over.

use std::{
    fs,
    io::{self, ErrorKind},
    path::{Path, PathBuf},
};

use ecad_model::{Board, LayerId, ViaSpan};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::PROJECT_ENDING;

/// The newest version that is known here.
const VERSION: u64 = 1;

const SPANS: &str = "via_spans";

/// A span as the file has it, with KiCad's names of the layers.
#[derive(Serialize, Deserialize)]
struct Span {
    from: String,
    to: String,
    #[serde(default)]
    microvia: bool,
}

/// Where the file belongs, for any file of a project.
pub(crate) fn beside(path: &Path) -> PathBuf {
    path.with_extension(PROJECT_ENDING)
}

/// Puts what the file says of a board into the board. `Err` has what to tell the user, and then what can be read is in.
pub(super) fn read_into(board: &mut Board, file: &Path) -> Result<(), String> {
    let (spans, is_whole) = spans_in(&read(file)?, board);
    board.spans = spans.into();
    if is_whole {
        return Ok(());
    }
    Err("Some via spans of the project are between layers that this board does not have. They are left out.".into())
}

/// What the file has to say for a board. `None` when it says that already.
///
/// shortcut: what another program wrote there since the project was opened counts for less than the board that is open,
/// ask as for the board's own file once more than via spans are kept in it.
pub(crate) fn text(board: &Board, file: &Path) -> Result<Option<Vec<u8>>, String> {
    let mut all = match read(file) {
        Ok(all) => all,
        // Nothing was read from it, and there is nothing to put into it.
        Err(_) if board.spans.is_empty() => return Ok(None),
        Err(why) => return Err(why),
    };
    if spans_in(&all, board).0 == **board.spans {
        return Ok(None);
    }
    let name = |layer: LayerId| {
        board
            .layers
            .get(usize::from(layer.0))
            .map_or(String::new(), |l| l.name.to_string())
    };
    let spans = board.spans.iter().map(|span| Span {
        from: name(span.layers.0),
        to: name(span.layers.1),
        microvia: span.is_micro,
    });
    all.insert("version".into(), VERSION.into());
    if board.spans.is_empty() {
        all.remove(SPANS);
    } else {
        let spans = serde_json::to_value(spans.collect::<Vec<_>>()).map_err(|e| e.to_string())?;
        all.insert(SPANS.into(), spans);
    }
    let mut text = serde_json::to_vec_pretty(&all).map_err(|e| e.to_string())?;
    text.push(b'\n');
    Ok(Some(text))
}

/// One part of the file, by its key. Nothing when the file or the part is not there.
pub(crate) fn part(file: &Path, key: &str) -> Result<Option<Map<String, Value>>, String> {
    Ok(read(file)?.get(key).and_then(Value::as_object).cloned())
}

/// Changes one part of the file and writes it, keeping the rest. A part left empty goes.
pub(crate) fn change_part(file: &Path, key: &str, change: impl FnOnce(&mut Map<String, Value>)) -> Result<(), String> {
    let mut all = read(file)?;
    let mut part = all.get(key).and_then(Value::as_object).cloned().unwrap_or_default();
    change(&mut part);
    if part.is_empty() {
        if all.remove(key).is_none() {
            return Ok(());
        }
    } else {
        all.insert(key.into(), part.into());
    }
    all.insert("version".into(), VERSION.into());
    let mut text = serde_json::to_vec_pretty(&all).map_err(|e| e.to_string())?;
    text.push(b'\n');
    write_whole(&text, file).map_err(|e| format!("The project's own file could not be written: {e}."))
}

/// Writes a file beside the old one first, so that a crash cannot leave half of it.
pub(crate) fn write_whole(text: &[u8], path: &Path) -> io::Result<()> {
    let part = path.with_extension("part");
    fs::write(&part, text)?;
    fs::rename(part, path)
}

/// Everything in the file. Nothing when there is none.
fn read(file: &Path) -> Result<Map<String, Value>, String> {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let text = match fs::read(file) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Map::new()),
        Err(e) => return Err(format!("{name} cannot be read: {e}.")),
    };
    let all: Map<String, Value> =
        serde_json::from_slice(&text).map_err(|e| format!("{name} is damaged and is left as it is: {e}."))?;
    match all.get("version").and_then(Value::as_u64) {
        Some(1..=VERSION) => Ok(all),
        Some(_) => Err(format!("{name} is from a newer version and is left as it is.")),
        None => Err(format!("{name} does not say its version, so it is left as it is.")),
    }
}

/// The spans between layers that a board has, and whether that is all of them.
fn spans_in(all: &Map<String, Value>, board: &Board) -> (Vec<ViaSpan>, bool) {
    let listed = all.get(SPANS).and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    let copper = |name: &str| board.copper().find(|l| *board.layers[usize::from(l.0)].name == *name);
    let read = |value: &Value| {
        let span = Span::deserialize(value).ok()?;
        let (from, to) = (copper(&span.from)?, copper(&span.to)?);
        (from != to).then_some(ViaSpan {
            layers: (from.min(to), from.max(to)),
            is_micro: span.microvia,
        })
    };
    let mut spans: Vec<ViaSpan> = listed.iter().filter_map(read).collect();
    let is_whole = spans.len() == listed.len();
    // Plain vias are always among them, or a list without them would forbid every via.
    if let Some(through) = board
        .through_span()
        .filter(|one| !listed.is_empty() && !spans.contains(one))
    {
        spans.insert(0, through);
    }
    (spans, is_whole)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    struct File(PathBuf);

    impl File {
        fn new(name: &str) -> Self {
            let name = format!("ecad-project-{name}-{}.{PROJECT_ENDING}", std::process::id());
            Self(std::env::temp_dir().join(name))
        }

        fn with(self, text: &str) -> Self {
            fs::write(&self.0, text).unwrap();
            self
        }
    }

    impl Drop for File {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    fn span(from: u8, to: u8, is_micro: bool) -> ViaSpan {
        ViaSpan {
            layers: (LayerId(from), LayerId(to)),
            is_micro,
        }
    }

    fn board(spans: Vec<ViaSpan>) -> Board {
        Board {
            spans: spans.into(),
            ..crate::example::design().board
        }
    }

    #[test]
    fn spans_come_back_and_the_rest_of_the_file_stays() {
        let file = File::new("rest").with(r#"{"version": 1, "review": {"by": "sam"}}"#);
        let with = board(vec![span(0, 7, false), span(0, 1, true)]);
        write_whole(&text(&with, &file.0).unwrap().unwrap(), &file.0).unwrap();
        let mut read = board(vec![]);
        assert_eq!(read_into(&mut read, &file.0), Ok(()));
        assert_eq!(read.spans, with.spans);
        assert_eq!(text(&read, &file.0), Ok(None), "nothing is new");
        read.spans = Arc::default();
        let without = String::from_utf8(text(&read, &file.0).unwrap().unwrap()).unwrap();
        assert!(without.contains("sam") && !without.contains(SPANS), "{without}");
    }

    #[test]
    fn a_part_is_changed_and_the_rest_stays() {
        let file = File::new("part").with(r#"{"version": 1, "via_spans": [{"from": "F.Cu", "to": "B.Cu"}]}"#);
        change_part(&file.0, "sets", |all| {
            all.insert("fab".into(), 3.into());
        })
        .unwrap();
        assert_eq!(part(&file.0, "sets").unwrap().unwrap()["fab"], 3);
        change_part(&file.0, "sets", |all| {
            all.remove("fab");
        })
        .unwrap();
        assert_eq!(part(&file.0, "sets"), Ok(None));
        assert!(fs::read_to_string(&file.0).unwrap().contains("via_spans"));
        let newer = File::new("newer").with(r#"{"version": 2}"#);
        assert!(
            change_part(&newer.0, "sets", |_| {}).is_err(),
            "a newer file is never written over"
        );
    }

    #[test]
    fn a_project_without_spans_gets_no_file() {
        assert_eq!(text(&board(vec![]), &File::new("none").0), Ok(None));
    }

    #[test]
    fn a_file_that_is_not_understood_is_never_written_over() {
        for bad in [r#"{"version": 2}"#, "{", r#"{"via_spans": []}"#, "[]"] {
            let file = File::new("bad").with(bad);
            assert!(read_into(&mut board(vec![]), &file.0).is_err(), "{bad}");
            assert!(text(&board(vec![span(0, 7, false)]), &file.0).is_err(), "{bad}");
            assert_eq!(text(&board(vec![]), &file.0), Ok(None), "{bad}");
        }
    }

    #[test]
    fn spans_of_layers_that_are_gone_are_told_of_and_stay_in_the_file() {
        let spans = r#"[{"from": "In1.Cu", "to": "F.Cu"}, {"from": "F.Cu", "to": "In40.Cu"}, 7]"#;
        let file = File::new("gone").with(&format!(r#"{{"version": 1, "via_spans": {spans}}}"#));
        let mut read = board(vec![]);
        assert!(read_into(&mut read, &file.0).is_err());
        assert_eq!(**read.spans, [span(0, 7, false), span(0, 1, false)]);
        assert_eq!(text(&read, &file.0), Ok(None));
    }
}
