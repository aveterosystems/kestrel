//! The project's own file, which stands beside KiCad's and has what they have no place for: which layers vias may run
//! between, the via rules, the roughness of copper, the checks of test points, the choices of output sets that a KiCad job set cannot hold, and what the checks of return
//! paths and crosstalk look at.
//!
//! - `via_rules`: the via rules as the file has them; `test_points`: the checks of test points; `net_routing`: how the
//!   tracks of single nets are to run; `needs`: what documents and the user say of the needs of the circuit;
//!   `roughness`: the roughness of each face of copper
//!
//! It is JSON with a version number. What this version does not know in it is kept, and a file that it cannot read, or
//! that is from a newer version, is never written over.

mod needs;
mod net_routing;
mod roughness;
mod test_points;
mod via_rules;

use std::{
    fs,
    io::{self, ErrorKind},
    path::{Path, PathBuf},
    sync::Arc,
};

use ecad_edit::signal_checks_fit;
use ecad_model::{Board, LayerId, Nm, Roughness, SignalChecks, TestPointChecks, ViaRules, ViaSpan};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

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
    board.via_rules = via_rules::read(all.get(via_rules::KEY)).into();
    let (spans, is_whole) = spans_in(&all, board);
    board.spans = spans.into();
    let checks = checks_in(&all);
    board.signal_checks = checks.clone().unwrap_or_default().into();
    let test_points = test_points::read(all.get(test_points::KEY));
    board.test_points = test_points.clone().unwrap_or_default().into();
    let (nets, all_nets) = net_routing::read(all.get(net_routing::KEY));
    board.net_routing = nets.into();
    let (layout_needs, all_needs) = needs::read(all.get(needs::KEY));
    board.layout_needs = layout_needs;
    let rough = roughness::read_into(
        Arc::make_mut(&mut board.stackup).as_mut_slice(),
        all.get(roughness::KEY),
    );
    if !is_whole {
        return Err("Skipped via spans that use layers this board doesn't have.".into());
    }
    checks.and(test_points).and(all_nets).and(all_needs).and(rough)
}

/// What the file has to say for a board. `None` when it says that already.
///
/// shortcut: what another program wrote there since the project was opened counts for less than the board that is open,
/// ask as for the board's own file once more than via spans, via rules, checks, settings of nets and roughness are kept
/// in it.
pub(crate) fn text(board: &Board, file: &Path) -> Result<Option<Vec<u8>>, String> {
    let has_own = !board.spans.is_empty()
        || *board.signal_checks != SignalChecks::default()
        || *board.via_rules != ViaRules::default()
        || *board.test_points != TestPointChecks::default()
        || !board.net_routing.is_empty()
        || board.layout_needs.is_some()
        || board.stackup.iter().any(|s| s.roughness != Roughness::default());
    let mut all = match read(file) {
        Ok(all) => all,
        // Nothing was read from it, and there is nothing to put into it.
        Err(_) if !has_own => return Ok(None),
        Err(why) => return Err(why),
    };
    let same_spans = spans_in(&all, board).0 == **board.spans;
    // Checks the file has wrong stay there until other ones are set.
    let same_checks = checks_in(&all).unwrap_or_default() == *board.signal_checks;
    let same_rules = via_rules::read(all.get(via_rules::KEY)) == *board.via_rules;
    let same_test_points = test_points::read(all.get(test_points::KEY)).unwrap_or_default() == *board.test_points;
    let same_nets = net_routing::read(all.get(net_routing::KEY)).0 == *board.net_routing;
    let same_needs = needs::read(all.get(needs::KEY)).0 == board.layout_needs;
    let rough = roughness::value(&board.stackup)?;
    let same_rough = rough.as_ref() == all.get(roughness::KEY);
    if same_spans && same_checks && same_rules && same_test_points && same_nets && same_needs && same_rough {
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
    match via_rules::value(&board.via_rules)? {
        Some(rules) => all.insert(via_rules::KEY.into(), rules),
        None => all.remove(via_rules::KEY),
    };
    match test_points::value(&board.test_points)? {
        Some(checks) => all.insert(test_points::KEY.into(), checks),
        None => all.remove(test_points::KEY),
    };
    match rough {
        Some(rough) => all.insert(roughness::KEY.into(), rough),
        None => all.remove(roughness::KEY),
    };
    net_routing::put(&board.net_routing, &mut all)?;
    if !same_needs {
        needs::put(board.layout_needs.as_deref(), &mut all)?;
    }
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
    let wrong = |why: &str| format!("Signal checks are off, their settings couldn't be read: {why}");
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
    write_whole(&text, file).map_err(|e| format!("Couldn't write the project file: {e}."))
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
        Err(e) => return Err(format!("Couldn't read {name}: {e}.")),
    };
    let all: Map<String, Value> =
        serde_json::from_slice(&text).map_err(|e| format!("{name} is damaged and wasn't changed: {e}."))?;
    match all.get("version").and_then(Value::as_u64) {
        Some(1..=VERSION) => Ok(all),
        Some(_) => Err(format!("{name} is from a newer version and wasn't changed.")),
        None => Err(format!("{name} has no version number and wasn't changed.")),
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
mod tests;
