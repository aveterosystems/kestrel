//! SPICE libraries: the `.model` and `.subckt` definitions in the files that `Sim.Library` names.
//!
//! Ported from KiCad: eeschema/sim/spice_library_parser.cpp, sim_library_spice.cpp and
//! spice_model_parser.cpp, which find the models of a file and what kind each is.
//! Copyright (C) 2022 Mikolaj Wielgus
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//!
//! `paths` finds the file a field names, as KiCad does.

mod paths;

use std::path::{Path, PathBuf};

pub use paths::Project;

/// What one file holds, with the files it includes.
#[derive(Clone, Debug, Default)]
pub struct Library {
    pub definitions: Vec<Definition>,
}

/// A `.model` or `.subckt` of a library.
#[derive(Clone, Debug, PartialEq)]
pub struct Definition {
    pub name: String,
    pub kind: DefinitionKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DefinitionKind {
    /// A `.model`: its type, such as `NPN` or `VDMOS Pchan`, and its parameters in order.
    Model {
        kind: String,
        params: Vec<(String, String)>,
    },
    /// A `.model` that is a kind of another, `.model NAME ako:OTHER`.
    Like {
        other: String,
        params: Vec<(String, String)>,
    },
    /// A `.subckt`: its pins in order, and the parameters it takes with their defaults.
    Subcircuit {
        pins: Vec<String>,
        params: Vec<(String, String)>,
    },
}

/// What kind of model a `.model` line is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModelKind {
    /// Such as `NPN` or `VDMOS pchan`.
    pub kind: String,
    pub level: String,
    pub version: String,
}

impl Library {
    /// Reads a library file and those it includes. A file that cannot be read is an error; one it
    /// includes that cannot be read is left out.
    pub fn read(path: &Path) -> std::io::Result<Self> {
        let mut library = Self::default();
        library.read_file(path, 0)?;
        Ok(library)
    }

    /// The definition by its name, which SPICE reads without regard to case.
    pub fn find(&self, name: &str) -> Option<&Definition> {
        self.definitions.iter().find(|d| d.name.eq_ignore_ascii_case(name))
    }

    /// The type of a model, following `ako` to the model it is a kind of, with its level and
    /// version.
    pub fn model_kind(&self, definition: &Definition) -> Option<ModelKind> {
        let mut at = definition;
        for _ in 0..8 {
            match &at.kind {
                DefinitionKind::Model { kind, params } => {
                    let word = |name: &str| {
                        let found = params.iter().find(|p| p.0.eq_ignore_ascii_case(name));
                        found.map_or(String::new(), |p| p.1.clone())
                    };
                    return Some(ModelKind {
                        kind: kind.clone(),
                        level: word("level"),
                        version: word("version"),
                    });
                }
                DefinitionKind::Like { other, .. } => at = self.find(other)?,
                DefinitionKind::Subcircuit { .. } => return None,
            }
        }
        None
    }

    fn read_file(&mut self, path: &Path, depth: u32) -> std::io::Result<()> {
        let bytes = std::fs::read(path)?;
        let text = String::from_utf8_lossy(&bytes);
        let lines = statements(&text);
        let mut at = 0;
        while at < lines.len() {
            let line = &lines[at];
            let words: Vec<&str> = line.split_whitespace().collect();
            let first = words.first().map_or(String::new(), |w| w.to_lowercase());
            match first.as_str() {
                ".model" if words.len() >= 3 => self.definitions.extend(model(line)),
                ".subckt" if words.len() >= 2 => {
                    self.definitions.extend(subcircuit(line));
                    at += lines[at..].iter().position(|l| is_end(l)).unwrap_or(lines.len() - at);
                }
                ".include" | ".inc" | ".lib" if depth < 8 && words.len() == 2 => {
                    let included = included(path, words[1]);
                    // shortcut: a missing file that a library includes is left out without a word,
                    // report it once someone has such a library.
                    let _ = self.read_file(&included, depth + 1);
                }
                _ => {}
            }
            at += 1;
        }
        Ok(())
    }
}

/// The lines of a file as SPICE reads them: comments out, `+` lines joined to the one before.
pub(crate) fn statements(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = vec![];
    for raw in text.lines() {
        let line = raw.split(';').next().unwrap_or("");
        let line = line.split(" $ ").next().unwrap_or("").trim();
        if line.is_empty() || line.starts_with('*') {
            continue;
        }
        match (line.strip_prefix('+'), lines.last_mut()) {
            (Some(more), Some(last)) => {
                last.push(' ');
                last.push_str(more.trim());
            }
            _ => lines.push(line.to_owned()),
        }
    }
    lines
}

fn is_end(line: &str) -> bool {
    line.split_whitespace()
        .next()
        .is_some_and(|w| w.eq_ignore_ascii_case(".ends"))
}

fn included(from: &Path, name: &str) -> PathBuf {
    let name = name.trim_matches(['"', '\'']);
    let path = Path::new(name);
    if path.is_absolute() {
        return path.to_owned();
    }
    from.parent().unwrap_or(Path::new("")).join(path)
}

/// `.model NAME TYPE(a=1 b=2)`, `.model NAME TYPE a=1 b=2` or `.model NAME ako:OTHER a=1`.
fn model(line: &str) -> Option<Definition> {
    let flat = line.replace(['(', ')', ','], " ");
    let mut words = flat.split_whitespace().skip(1);
    let name = words.next()?.to_owned();
    let rest: Vec<&str> = words.collect();
    let first = rest.first()?;
    if let Some(other) = first.to_lowercase().strip_prefix("ako:") {
        let other = if other.is_empty() {
            rest.get(1)?.to_string()
        } else {
            first[4..].to_owned()
        };
        let params = assignments(&rest[if first.len() > 4 { 1 } else { 2 }..]);
        return Some(Definition {
            name,
            kind: DefinitionKind::Like { other, params },
        });
    }
    // VDMOS names its channel in a second word.
    let channel = rest.get(1).filter(|w| ["nchan", "pchan"].contains(&&*w.to_lowercase()));
    let kind = match channel {
        Some(channel) => format!("{first} {channel}"),
        None => first.to_string(),
    };
    let params = assignments(&rest[1 + usize::from(channel.is_some())..]);
    Some(Definition {
        name,
        kind: DefinitionKind::Model { kind, params },
    })
}

/// `.subckt NAME pin pin ... [params:] a=1 b=2`.
fn subcircuit(line: &str) -> Option<Definition> {
    let flat = line.replace(" = ", "=").replace("= ", "=").replace(" =", "=");
    let mut words = flat.split_whitespace().skip(1);
    let name = words.next()?.to_owned();
    let (mut pins, mut rest) = (vec![], vec![]);
    for word in words {
        if word.contains('=') || word.eq_ignore_ascii_case("params:") || !rest.is_empty() {
            rest.push(word);
        } else {
            pins.push(word.to_owned());
        }
    }
    let params = assignments(&rest);
    Some(Definition {
        name,
        kind: DefinitionKind::Subcircuit { pins, params },
    })
}

/// The `name=value` words, `a = 1` being read as `a=1` too.
fn assignments(words: &[&str]) -> Vec<(String, String)> {
    let joined = words
        .join(" ")
        .replace(" = ", "=")
        .replace("= ", "=")
        .replace(" =", "=");
    let pairs = joined.split_whitespace().filter_map(|w| w.split_once('='));
    pairs.map(|(name, value)| (name.to_owned(), value.to_owned())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn models_and_subcircuits_are_found() {
        let text = "* A library\n.model Q2N2222 NPN (bf=200\n+ is=1e-14)\n.model D1 D is=1n ; diode\n\
                    .SUBCKT opamp in+ in- out params: gain=100k\nR1 in+ in- 1Meg\n.ENDS\n\
                    .model P1 VDMOS pchan (vto=-2)\n.model Q2 ako:Q2N2222 bf=100\n";
        let folder = std::env::temp_dir().join("ecad-spice-library-test");
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("parts.lib");
        std::fs::write(&path, text).unwrap();
        let library = Library::read(&path).unwrap();
        let names: Vec<&str> = library.definitions.iter().map(|d| &*d.name).collect();
        assert_eq!(names, ["Q2N2222", "D1", "opamp", "P1", "Q2"]);
        let q = library.find("q2n2222").unwrap();
        let expected = vec![("bf".to_string(), "200".to_string()), ("is".into(), "1e-14".into())];
        assert_eq!(
            q.kind,
            DefinitionKind::Model {
                kind: "NPN".into(),
                params: expected
            }
        );
        let DefinitionKind::Subcircuit { pins, params } = &library.find("opamp").unwrap().kind else {
            panic!("not a subcircuit")
        };
        assert_eq!(pins, &["in+", "in-", "out"]);
        assert_eq!(params, &[("gain".to_string(), "100k".to_string())]);
        assert_eq!(
            library.model_kind(library.find("P1").unwrap()).unwrap().kind,
            "VDMOS pchan"
        );
        assert_eq!(library.model_kind(library.find("Q2").unwrap()).unwrap().kind, "NPN");
    }
}
