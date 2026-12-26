//! The project's own file, which stands beside KiCad's and has what they have no place for: which layers vias may run
//! between, the via rules, the choices of output sets that a KiCad job set cannot hold, and what the checks of return
//! paths and crosstalk look at.
//!
//! It is JSON with a version number. What this version does not know in it is kept, and a file that it cannot read, or
//! that is from a newer version, is never written over.

use std::{
    fs,
    io::{self, ErrorKind},
    path::{Path, PathBuf},
};

use ecad_edit::signal_checks_fit;
use ecad_model::{Board, LayerId, Nm, SignalChecks, ViaRules, ViaSpan};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::via_rules_file;
use crate::PROJECT_ENDING;

/// The newest version that is known here.
const VERSION: u64 = 1;

const SPANS: &str = "via_spans";
const CHECKS: &str = "signal_checks";

/// A span as the file has it, with KiCad's names of the layers.
#[derive(Serialize, Deserialize)]
struct Span {
    from: String,
    to: String,
    #[serde(default)]
    microvia: bool,
}

/// The checks of return paths and crosstalk as the file has them, in units people type.
#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Checks {
    gaps: bool,
    changes: bool,
    crosstalk: bool,
    classes: Vec<String>,
    return_distance_mm: f64,
    crosstalk_limit_percent: f64,
    rise_time_ps: f64,
}

impl Default for Checks {
    fn default() -> Self {
        Self::from(&SignalChecks::default())
    }
}

impl From<&SignalChecks> for Checks {
    fn from(checks: &SignalChecks) -> Self {
        Self {
            gaps: checks.gaps,
            changes: checks.changes,
            crosstalk: checks.crosstalk,
            classes: checks.classes.iter().map(|c| c.to_string()).collect(),
            return_distance_mm: checks.return_distance as f64 / 1e6,
            crosstalk_limit_percent: checks.crosstalk_limit * 100.0,
            rise_time_ps: checks.rise_time * 1e12,
        }
    }
}

impl Checks {
    fn to_model(&self) -> SignalChecks {
        SignalChecks {
            gaps: self.gaps,
            changes: self.changes,
            crosstalk: self.crosstalk,
            classes: self.classes.iter().map(|c| c.as_str().into()).collect(),
            return_distance: (self.return_distance_mm * 1e6).round() as Nm,
            crosstalk_limit: self.crosstalk_limit_percent / 100.0,
            rise_time: self.rise_time_ps * 1e-12,
        }
    }
}

/// Where the file belongs, for any file of a project.
pub(crate) fn beside(path: &Path) -> PathBuf {
    path.with_extension(PROJECT_ENDING)
}

/// Puts what the file says of a board into the board. `Err` has what to tell the user, and then what can be read is in.
pub(super) fn read_into(board: &mut Board, file: &Path) -> Result<(), String> {
    let all = read(file)?;
    board.via_rules = via_rules_file::read(all.get(via_rules_file::KEY)).into();
    let (spans, is_whole) = spans_in(&all, board);
    board.spans = spans.into();
    let checks = checks_in(&all);
    board.signal_checks = checks.clone().unwrap_or_default().into();
    if !is_whole {
        return Err(
            "Some via spans of the project are between layers that this board does not have. They are left out.".into(),
        );
    }
    checks.map(|_| ())
}

/// What the file has to say for a board. `None` when it says that already.
///
/// shortcut: what another program wrote there since the project was opened counts for less than the board that is open,
/// ask as for the board's own file once more than via spans, via rules and checks are kept in it.
pub(crate) fn text(board: &Board, file: &Path) -> Result<Option<Vec<u8>>, String> {
    let has_own = !board.spans.is_empty()
        || *board.signal_checks != SignalChecks::default()
        || *board.via_rules != ViaRules::default();
    let mut all = match read(file) {
        Ok(all) => all,
        // Nothing was read from it, and there is nothing to put into it.
        Err(_) if !has_own => return Ok(None),
        Err(why) => return Err(why),
    };
    let same_spans = spans_in(&all, board).0 == **board.spans;
    // Checks the file has wrong stay there until other ones are set.
    let same_checks = checks_in(&all).unwrap_or_default() == *board.signal_checks;
    let same_rules = via_rules_file::read(all.get(via_rules_file::KEY)) == *board.via_rules;
    if same_spans && same_checks && same_rules {
        return Ok(None);
    }
    all.insert("version".into(), VERSION.into());
    if !same_spans {
        put_spans(board, &mut all)?;
    }
    if *board.signal_checks == SignalChecks::default() {
        all.remove(CHECKS);
    } else {
        let checks = serde_json::to_value(Checks::from(&*board.signal_checks)).map_err(|e| e.to_string())?;
        all.insert(CHECKS.into(), checks);
    }
    match via_rules_file::value(&board.via_rules)? {
        Some(rules) => all.insert(via_rules_file::KEY.into(), rules),
        None => all.remove(via_rules_file::KEY),
    };
    let mut text = serde_json::to_vec_pretty(&all).map_err(|e| e.to_string())?;
    text.push(b'\n');
    Ok(Some(text))
}

fn put_spans(board: &Board, all: &mut Map<String, Value>) -> Result<(), String> {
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
    if board.spans.is_empty() {
        all.remove(SPANS);
    } else {
        let spans = serde_json::to_value(spans.collect::<Vec<_>>()).map_err(|e| e.to_string())?;
        all.insert(SPANS.into(), spans);
    }
    Ok(())
}

/// The checks the file asks for. Usual ones where it says nothing, and `Err` with what to tell the user when what it
/// says cannot be.
fn checks_in(all: &Map<String, Value>) -> Result<SignalChecks, String> {
    let Some(value) = all.get(CHECKS) else {
        return Ok(SignalChecks::default());
    };
    let wrong = |why: &str| format!("The signal checks of the project cannot be read, so they are off: {why}");
    let checks = Checks::deserialize(value)
        .map_err(|e| wrong(&e.to_string()))?
        .to_model();
    signal_checks_fit(&checks).map_err(wrong)?;
    Ok(checks)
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
    fn signal_checks_come_back_in_units_people_type_and_the_rest_stays() {
        let file = File::new("checks").with(r#"{"version": 1, "review": {"by": "sam"}}"#);
        let mut with = board(vec![]);
        with.signal_checks = Arc::new(SignalChecks {
            crosstalk: true,
            classes: vec!["HighSpeed".into()],
            return_distance: 2_540_000,
            ..SignalChecks::default()
        });
        let written = text(&with, &file.0).unwrap().unwrap();
        let words = String::from_utf8(written.clone()).unwrap();
        assert!(
            words.contains("\"return_distance_mm\": 2.54") && words.contains("sam"),
            "{words}"
        );
        write_whole(&written, &file.0).unwrap();
        let mut read = board(vec![]);
        assert_eq!(read_into(&mut read, &file.0), Ok(()));
        assert_eq!(read.signal_checks, with.signal_checks);
        assert_eq!(text(&read, &file.0), Ok(None), "nothing is new");
        read.signal_checks = Arc::default();
        let without = String::from_utf8(text(&read, &file.0).unwrap().unwrap()).unwrap();
        assert!(!without.contains(CHECKS) && without.contains("sam"), "{without}");
    }

    #[test]
    fn signal_checks_that_cannot_be_are_told_of_left_off_and_kept_in_the_file() {
        let wrong = r#"{"version": 1, "signal_checks": {"crosstalk": true, "crosstalk_limit_percent": 90}}"#;
        let file = File::new("wrong checks").with(wrong);
        let mut read = board(vec![]);
        assert!(read_into(&mut read, &file.0).unwrap_err().contains("50 %"));
        assert_eq!(*read.signal_checks, SignalChecks::default());
        assert_eq!(text(&read, &file.0), Ok(None));
    }

    #[test]
    fn via_rules_come_back_and_go_when_they_are_kicads() {
        let file = File::new("rules");
        let mut with = board(vec![]);
        Arc::make_mut(&mut with.via_rules).in_pad = ecad_model::ViaInPad::Refused;
        write_whole(&text(&with, &file.0).unwrap().unwrap(), &file.0).unwrap();
        let mut read = board(vec![]);
        assert_eq!(read_into(&mut read, &file.0), Ok(()));
        assert_eq!(read.via_rules, with.via_rules);
        let without = String::from_utf8(text(&board(vec![]), &file.0).unwrap().unwrap()).unwrap();
        assert!(!without.contains(via_rules_file::KEY), "{without}");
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
