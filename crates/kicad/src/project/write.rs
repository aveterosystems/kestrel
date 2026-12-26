//! What a project file says about nets, written back. Only what is different is written, and all else in the file
//! stays as it is, so a wire width or a style that a class has in KiCad is not lost.
//!
//! The words, and what becomes of older files, are those of KiCad's `common/project/net_settings.cpp`, and the
//! values of a new default class those of its `common/netclass.cpp`.
//! Copyright (C) 2009-2020 Jean-Pierre Charras, CERN. Copyright The KiCad Developers, see AUTHORS.txt for
//! contributors. GPL-3.0-or-later.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

use ecad_model::{ClassPattern, ClassSettings, DEFAULT_CLASS, NetClass, NetSettings, Nm};
use serde_json::{Map, Value, json};

use super::net_settings::{PATTERNS, PRIORITIES, read, version_of};
use super::open_project;
use crate::Error;
use crate::colours::text_of_colour;
use crate::json_text::Step::{At, Key};
use crate::json_text::{JsonText, Step};
use crate::save::write_over;
use crate::write::project_settings;

const NETS: Step = Key("net_settings");
const CLASSES: Step = Key("classes");

/// The lengths of a class with their names in the file.
type Length = (&'static str, fn(&NetClass) -> Option<Nm>);
const LENGTHS: [Length; 6] = [
    ("clearance", |c| c.clearance),
    ("diff_pair_gap", |c| c.pair_gap),
    ("diff_pair_width", |c| c.pair_width),
    ("track_width", |c| c.track_width),
    ("via_diameter", |c| c.via_size),
    ("via_drill", |c| c.via_drill),
];

/// Writes what is different between `old` and `new` into the project file. `old` is what the file held when it was last
/// read or written. Where there is no file, one is made that holds all of `new`.
pub fn write_net_settings(path: &Path, old: &NetSettings, new: &NetSettings) -> Result<(), Error> {
    match net_settings_text(path, old, new)? {
        Some(text) => write_over(path, text.as_bytes()),
        None => Ok(()),
    }
}

/// The text that the project file gets by that. `None` when nothing is different.
pub fn net_settings_text(path: &Path, old: &NetSettings, new: &NetSettings) -> Result<Option<String>, Error> {
    if old == new {
        return Ok(None);
    }
    let usual = NetSettings::default();
    let (text, old) = match open_project(path)? {
        Some(text) => (text, old),
        None => {
            let name = path.file_stem().unwrap_or_default().to_string_lossy();
            let text = JsonText::new(project_settings(&name));
            (text.map_err(|e| Error::file(path, e.into()))?, &usual)
        }
    };
    let mut file = NetFile::new(text);
    file.classes(old, new);
    if old.patterns != new.patterns {
        file.patterns(&new.patterns);
    }
    file.assigned(old, new);
    file.colours(old, new);
    Ok(Some(file.text.into_text()))
}

/// The project file on its way to hold other settings.
struct NetFile {
    text: JsonText,
    version: i64,
}

impl NetFile {
    /// A file from before there were patterns gets them, as KiCad would do on opening it.
    fn new(text: JsonText) -> Self {
        let nets = nets_in(&text);
        let mut file = Self {
            text,
            version: version_of(&nets),
        };
        if file.version < PATTERNS {
            file.patterns(&read(&nets).patterns);
            for at in 0..file.names().len() {
                file.text.remove(&[NETS, CLASSES, At(at), Key("nets")]);
            }
            file.text
                .set(&[NETS, Key("meta"), Key("version")], &Value::from(PATTERNS));
            file.version = PATTERNS;
        }
        file
    }

    /// The names of the classes in the order they stand in the file.
    fn names(&self) -> Vec<String> {
        let nets = nets_in(&self.text);
        let name = |class: &Value| class["name"].as_str().unwrap_or_default().to_owned();
        let classes = nets["classes"].as_array();
        classes.into_iter().flatten().map(name).collect()
    }

    fn classes(&mut self, old: &NetSettings, new: &NetSettings) {
        let names = self.names();
        let place = |class: &ClassSettings| names.iter().position(|name| **name == *class.values.name);
        let in_file = |id: u32| {
            let was = old.classes.iter().find(|class| class.id == id)?;
            Some((place(was)?, was))
        };
        let mut added = Vec::new();
        for class in &new.classes {
            match in_file(class.id) {
                Some((at, was)) => self.class(at, was, class),
                None => added.push(class),
            }
        }
        let is_gone = |class: &&ClassSettings| new.classes.iter().all(|kept| kept.id != class.id);
        let mut gone: Vec<usize> = old.classes.iter().filter(is_gone).filter_map(place).collect();
        gone.sort_unstable();
        for at in gone.into_iter().rev() {
            self.text.remove(&[NETS, CLASSES, At(at)]);
        }
        // Without numbers for it the first in the file counts most, so each goes before those that are there.
        added.sort_by_key(|class| std::cmp::Reverse(class.priority));
        for class in added {
            let at = match class.id {
                0 => 0,
                _ => usize::from(self.names().first().is_some_and(|name| name == DEFAULT_CLASS)),
            };
            let whole = self.whole(class);
            self.text.insert_at(&[NETS, CLASSES], at, &whole);
        }
    }

    /// What is different in one class.
    fn class(&mut self, at: usize, was: &ClassSettings, class: &ClassSettings) {
        for (key, length) in LENGTHS {
            let now = length(&class.values);
            if now != length(&was.values) {
                self.put(at, key, now.map(millimetres));
            }
        }
        if was.values.name != class.values.name {
            self.put(at, "name", Some(Value::from(&*class.values.name)));
        }
        if was.priority != class.priority && self.version >= PRIORITIES {
            self.put(at, "priority", Some(class.priority.into()));
        }
        for (key, was, now) in [
            ("pcb_color", was.board_colour, class.board_colour),
            ("schematic_color", was.sheet_colour, class.sheet_colour),
        ] {
            if was != now {
                self.put(at, key, Some(text_of_colour(now).into()));
            }
        }
    }

    fn put(&mut self, at: usize, key: &str, value: Option<Value>) {
        let path = [NETS, CLASSES, At(at), Key(key)];
        match value {
            Some(value) => self.text.set(&path, &value),
            None => self.text.remove(&path),
        }
    }

    /// A class that is not in the file yet.
    fn whole(&self, class: &ClassSettings) -> Value {
        let mut all = vec![
            ("name", Value::from(&*class.values.name)),
            ("pcb_color", text_of_colour(class.board_colour).into()),
            ("schematic_color", text_of_colour(class.sheet_colour).into()),
            // KiCad 10 leaves out every class of a file in which one is without it.
            ("tuning_profile", "".into()),
        ];
        if self.version >= PRIORITIES {
            all.push(("priority", class.priority.into()));
        }
        let lengths = LENGTHS.iter().map(|(key, length)| (*key, length(&class.values)));
        all.extend(lengths.filter_map(|(key, length)| Some((key, millimetres(length?)))));
        if class.id == 0 {
            // Every other class falls back on this one, so KiCad needs all of its values.
            let missing = USUAL.iter().filter(|usual| all.iter().all(|has| has.0 != usual.0));
            let missing: Vec<_> = missing.map(|&(key, value)| (key, Value::from(value))).collect();
            all.extend(missing);
        }
        all.sort_by_key(|entry| entry.0);
        let all: Map<String, Value> = all.into_iter().map(|(key, value)| (key.to_owned(), value)).collect();
        Value::Object(all)
    }

    fn patterns(&mut self, to: &[ClassPattern]) {
        let one = |given: &ClassPattern| json!({ "netclass": &*given.class, "pattern": &*given.pattern });
        let all = Value::Array(to.iter().map(one).collect());
        self.text.set(&[NETS, Key("netclass_patterns")], &all);
    }

    fn assigned(&mut self, old: &NetSettings, new: &NetSettings) {
        let nets: BTreeSet<&Arc<str>> = old.assigned.keys().chain(new.assigned.keys()).collect();
        for net in nets
            .into_iter()
            .filter(|net| old.assigned.get(*net) != new.assigned.get(*net))
        {
            let path = [NETS, Key("netclass_assignments"), Key(net)];
            let Some(classes) = new.assigned.get(net) else {
                self.text.remove(&path);
                continue;
            };
            let value = match self.version >= PRIORITIES {
                true => classes.iter().map(|class| Value::from(&**class)).collect(),
                false => Value::from(classes.first().map_or("", |class| class)),
            };
            self.text.set(&path, &value);
        }
    }

    fn colours(&mut self, old: &NetSettings, new: &NetSettings) {
        let nets: BTreeSet<&Arc<str>> = old.colours.keys().chain(new.colours.keys()).collect();
        for net in nets
            .into_iter()
            .filter(|net| old.colours.get(*net) != new.colours.get(*net))
        {
            let path = [NETS, Key("net_colors"), Key(net)];
            match new.colours.get(net) {
                Some(&colour) => self.text.set(&path, &text_of_colour(Some(colour)).into()),
                None => self.text.remove(&path),
            }
        }
    }
}

/// What KiCad gives the default class of a new project, lengths on the board in millimetres.
const USUAL: [(&str, f64); 11] = [
    ("bus_width", 12.0),
    ("clearance", 0.2),
    ("diff_pair_gap", 0.25),
    ("diff_pair_via_gap", 0.25),
    ("diff_pair_width", 0.2),
    ("microvia_diameter", 0.3),
    ("microvia_drill", 0.1),
    ("track_width", 0.2),
    ("via_diameter", 0.6),
    ("via_drill", 0.3),
    ("wire_width", 6.0),
];

fn nets_in(text: &JsonText) -> Value {
    let whole: Value = serde_json::from_str(text.as_text()).unwrap_or_default();
    whole["net_settings"].clone()
}

fn millimetres(length: Nm) -> Value {
    Value::from(length as f64 / 1e6)
}
