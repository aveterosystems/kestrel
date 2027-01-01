//! KiCad's simulator workbook, the `.wbk` file beside a project: one tab for each analysis, with
//! its command and the signals it plots. Both programs read and write it, so what is set up in
//! one is there in the other.
//!
//! The format is KiCad's: eeschema/sim/simulator_frame_ui.cpp, loadJsonWorkbook and
//! SaveWorkbook. What this program doesn't use in it is kept as it was.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::run::Analysis;

/// The workbook, as JSON.
#[derive(Clone, Debug, PartialEq)]
pub struct Workbook {
    json: Value,
}

/// One analysis and the signals it plots, such as `V(/out)`.
#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub analysis: Analysis,
    pub signals: Vec<String>,
}

/// The version KiCad 9 and 10 write.
const VERSION: u64 = 7;

/// KiCad's colours for the first traces of a plot, in order.
const COLOURS: [&str; 6] = [
    "rgb(228, 26, 28)",
    "rgb(55, 126, 184)",
    "rgb(77, 175, 74)",
    "rgb(152, 78, 163)",
    "rgb(255, 127, 0)",
    "rgb(166, 86, 40)",
];

impl Default for Workbook {
    fn default() -> Self {
        let json = json!({"version": VERSION, "tabs": [], "user_defined_signals": [], "last_sch_text_sim_command": ""});
        Self { json }
    }
}

impl Workbook {
    /// Where the project keeps its workbook: as its `.kicad_pro` names it, or beside it.
    pub fn path(project: &Path) -> PathBuf {
        let named = std::fs::read_to_string(project).ok().and_then(|text| {
            let json: Value = serde_json::from_str(&text).ok()?;
            let name = json.pointer("/schematic/ngspice/workbook_filename")?.as_str()?;
            (!name.is_empty()).then(|| name.to_owned())
        });
        match named {
            Some(name) => project.parent().unwrap_or(Path::new("")).join(name),
            None => project.with_extension("wbk"),
        }
    }

    /// The workbook in a file. One that isn't there is empty.
    pub fn read(path: &Path) -> Result<Self, String> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(format!("Couldn't read {}: {e}", path.display())),
        };
        match serde_json::from_str::<Value>(&text) {
            Ok(json) if json.is_object() => Ok(Self { json }),
            _ => Err(format!("{} isn't a simulator workbook.", path.display())),
        }
    }

    /// Writes it as KiCad does, with two spaces of indent.
    pub fn write(&self, path: &Path) -> std::io::Result<()> {
        let text = serde_json::to_string_pretty(&self.json).map_err(std::io::Error::other)?;
        std::fs::write(path, text + "\n")
    }

    /// The tabs of the five analyses, in order. Others, such as pole-zero, are left out.
    pub fn tabs(&self) -> Vec<Tab> {
        let tabs = self.json.get("tabs").and_then(Value::as_array);
        tabs.into_iter().flatten().filter_map(tab).collect()
    }

    /// Puts the tab in front, in place of the one of the same analysis. The traces of signals it
    /// still plots keep their colours and cursors.
    pub fn put(&mut self, tab: &Tab) {
        let Some(command) = tab.analysis.command().ok() else {
            return;
        };
        let Some(all) = self.tabs_mut() else {
            return;
        };
        let same = |t: &Value| t.get("analysis").and_then(Value::as_str) == Some(kind(&tab.analysis));
        let mut entry = match all.iter().position(same) {
            Some(at) => all.remove(at),
            None => json!({"analysis": kind(&tab.analysis), "dottedSecondary": true, "showGrid": true}),
        };
        let Some(object) = entry.as_object_mut() else {
            return;
        };
        // Options written under the old analysis, and every other command, stay.
        let old = commands(object);
        let mut command = command;
        for under in old
            .iter()
            .filter(|c| Analysis::read(c).is_some())
            .flat_map(|c| c.lines().skip(1))
        {
            command = format!("{command}\n{under}");
        }
        let kept: Vec<String> = old.iter().filter(|c| Analysis::read(c).is_none()).cloned().collect();
        let kept = if kept.is_empty() {
            vec![".kicad adjustpaths".into(), ".save all".into()]
        } else {
            kept
        };
        let commands: Vec<Value> = std::iter::once(command).chain(kept).map(Value::from).collect();
        object.insert("commands".into(), commands.into());
        object.insert("traces".into(), traces(object, &tab.signals).into());
        all.insert(0, entry);
    }

    fn tabs_mut(&mut self) -> Option<&mut Vec<Value>> {
        let object = self.json.as_object_mut()?;
        object.entry("version").or_insert(VERSION.into());
        object.entry("tabs").or_insert(json!([])).as_array_mut()
    }
}

/// KiCad's name of the kind of an analysis.
fn kind(analysis: &Analysis) -> &'static str {
    match analysis {
        Analysis::OperatingPoint => "OP",
        Analysis::DcSweep { .. } => "DC",
        Analysis::Ac { .. } => "AC",
        Analysis::Transient { .. } => "TRAN",
        Analysis::Noise { .. } => "NOISE",
    }
}

fn tab(entry: &Value) -> Option<Tab> {
    let object = entry.as_object()?;
    let analysis = commands(object).iter().find_map(|c| Analysis::read(c))?;
    let traces = object.get("traces").and_then(Value::as_array);
    let signals = traces
        .into_iter()
        .flatten()
        .filter_map(|t| t.get("signal")?.as_str().map(str::to_owned));
    Some(Tab {
        analysis,
        signals: signals.collect(),
    })
}

fn commands(object: &Map<String, Value>) -> Vec<String> {
    let all = object.get("commands").and_then(Value::as_array);
    all.into_iter()
        .flatten()
        .filter_map(|c| c.as_str().map(str::to_owned))
        .collect()
}

/// The traces of the signals, keeping what the tab says of those it had already.
fn traces(object: &Map<String, Value>, signals: &[String]) -> Vec<Value> {
    let had = object
        .get("traces")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let analysis = object.get("analysis").and_then(Value::as_str).unwrap_or_default();
    let numbered = signals.iter().enumerate();
    numbered
        .map(|(at, signal)| {
            let old = had.iter().find(|t| t.get("signal").and_then(Value::as_str) == Some(signal));
            old.cloned().unwrap_or_else(|| {
                json!({"signal": signal, "trace_type": trace_type(analysis, signal), "color": COLOURS[at % COLOURS.len()]})
            })
        })
        .collect()
}

/// KiCad's flags of what is plotted against what: eeschema/sim/sim_types.h, SIM_TRACE_TYPE. Noise
/// is a voltage, as KiCad takes it unless its source is a current.
fn trace_type(analysis: &str, signal: &str) -> u32 {
    let quantity = if signal.starts_with(['I', 'i']) { 0x2 } else { 0x1 };
    match analysis {
        "TRAN" => 0x100 | quantity,
        "AC" => 0x400 | 0x8,
        "DC" => 0x800 | quantity,
        "NOISE" => 0x200 | 0x1,
        _ => quantity,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_are_read_and_put_back_keeping_the_rest() {
        let text = r#"{"version": 6, "user_defined_signals": [], "tabs": [
            {"analysis": "TRAN", "commands": [".tran 10n 3m", ".kicad adjustpaths", ".save all"], "showGrid": true,
             "traces": [{"signal": "V(/out)", "trace_type": 257, "color": "rgb(1, 2, 3)"}]},
            {"analysis": "PZ", "commands": [".pz 1 0 3 0 cur pol"]}]}"#;
        let mut book = Workbook {
            json: serde_json::from_str(text).unwrap(),
        };
        let tran = Analysis::Transient {
            step: "10n".into(),
            stop: "3m".into(),
            start: "0".into(),
        };
        assert_eq!(
            book.tabs(),
            [Tab {
                analysis: tran,
                signals: vec!["V(/out)".into()]
            }]
        );
        let ac = Analysis::new(2);
        book.put(&Tab {
            analysis: ac.clone(),
            signals: vec!["V(/out)".into()],
        });
        let later = Analysis::Transient {
            step: "1u".into(),
            stop: "5m".into(),
            start: "0".into(),
        };
        book.put(&Tab {
            analysis: later.clone(),
            signals: vec!["V(/out)".into(), "I(R1)".into()],
        });
        let tabs = book.tabs();
        assert_eq!(tabs.iter().map(|t| &t.analysis).collect::<Vec<_>>(), [&later, &ac]);
        let front = &book.json["tabs"][0];
        assert_eq!(
            front["commands"],
            json!([".tran 1u 5m", ".kicad adjustpaths", ".save all"])
        );
        assert_eq!(front["traces"][0]["color"], "rgb(1, 2, 3)");
        assert_eq!(front["traces"][1]["trace_type"], 258);
        assert_eq!(front["showGrid"], true);
        assert_eq!(book.json["tabs"][2]["analysis"], "PZ");
        assert_eq!(book.json["version"], 6);
    }

    #[test]
    fn a_missing_workbook_is_empty_and_a_damaged_one_is_refused() {
        let folder = std::env::temp_dir().join(format!("ecad-spice-workbook-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("p.wbk");
        assert_eq!(Workbook::read(&path).unwrap().tabs(), []);
        std::fs::write(&path, "{ not json").unwrap();
        assert!(Workbook::read(&path).is_err());
        let mut book = Workbook::default();
        book.put(&Tab {
            analysis: Analysis::new(0),
            signals: vec![],
        });
        book.write(&path).unwrap();
        assert_eq!(
            Workbook::read(&path).unwrap().tabs()[0].analysis,
            Analysis::OperatingPoint
        );
        let project = folder.join("p.kicad_pro");
        std::fs::write(
            &project,
            r#"{"schematic": {"ngspice": {"workbook_filename": "sims/a.wbk"}}}"#,
        )
        .unwrap();
        assert_eq!(Workbook::path(&project), folder.join("sims/a.wbk"));
        std::fs::write(&project, "{}").unwrap();
        assert_eq!(Workbook::path(&project), path);
    }

    #[test]
    fn options_under_an_analysis_stay_when_it_changes() {
        let text = r#"{"tabs": [{"analysis": "TRAN", "commands": [".tran 200n 120m\n.option reltol=0.01", ".kicad adjustpaths", ".options gmin=1e-12"]}]}"#;
        let mut book = Workbook {
            json: serde_json::from_str(text).unwrap(),
        };
        let tran = book.tabs().remove(0).analysis;
        assert_eq!(tran.settings()[1].1, "120m");
        let longer = Analysis::Transient {
            step: "200n".into(),
            stop: "1".into(),
            start: "0".into(),
        };
        book.put(&Tab {
            analysis: longer,
            signals: vec![],
        });
        let commands = book.json.pointer("/tabs/0/commands").unwrap();
        assert_eq!(
            commands,
            &json!([
                ".tran 200n 1\n.option reltol=0.01",
                ".kicad adjustpaths",
                ".options gmin=1e-12"
            ])
        );
    }
}
