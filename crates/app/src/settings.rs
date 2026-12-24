//! What is kept between runs. Every value is read on its own, so one bad value costs only itself.

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;

use crate::{NAME, drawings::shows::Others, keys::KeySet, layout::Layout, theme::Looks};

/// Puts the value saved under `key` in `to`, if there is one and it is the right kind.
pub fn take<T: DeserializeOwned>(v: &Value, key: &str, to: &mut T) {
    if let Some(v) = v.get(key).and_then(|v| T::deserialize(v).ok()) {
        *to = v;
    }
}

/// Adds each entry of a saved list that still means something.
pub fn take_list<T: DeserializeOwned>(v: &Value, to: &mut Vec<T>) {
    to.extend(
        v.as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| T::deserialize(v).ok()),
    );
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Unit {
    #[default]
    Mm,
    Mil,
}

impl Unit {
    pub fn name(self) -> &'static str {
        if self == Self::Mm { "mm" } else { "mil" }
    }
    /// A length in nanometres as text, without its unit.
    pub fn show(self, nm: f64, digits: usize) -> String {
        match self {
            Self::Mm => format!("{:.digits$}", nm / 1e6),
            Self::Mil => format!("{:.*}", usize::from(digits > 2), nm / 25_400.),
        }
    }
    pub fn full(self, nm: f64, digits: usize) -> String {
        format!("{} {}", self.show(nm, digits), self.name())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Settings {
    pub layout: Layout,
    /// Layouts the user named.
    pub layouts: BTreeMap<String, Layout>,
    /// Views of the board the user named.
    pub views: BTreeMap<String, BoardView>,
    pub looks: Looks,
    pub key_set: KeySet,
    /// Shortcuts the user changed, by command. Several are split by `|`.
    pub keys: BTreeMap<String, String>,
    pub unit: Unit,
    pub recent: Vec<PathBuf>,
    /// Left, top, width and height of the window.
    pub window: Option<[f32; 4]>,
}

/// What the board shows, saved under a name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoardView {
    pub layer: usize,
    pub seen: Vec<bool>,
    pub others: Others,
    pub extras: Vec<String>,
    pub strength: [f32; 5],
    pub flipped: bool,
}

const RECENT: usize = 10;

impl Settings {
    pub fn read(v: &Value) -> Self {
        let mut s = Self::default();
        if let Some(l) = v.get("layout") {
            s.layout = Layout::read(l);
        }
        if let Some(all) = v.get("layouts").and_then(Value::as_object) {
            s.layouts = all.iter().map(|(k, l)| (k.clone(), Layout::read(l))).collect();
        }
        if let Some(all) = v.get("views").and_then(Value::as_object) {
            let good = |(k, v): (&String, &Value)| Some((k.clone(), BoardView::deserialize(v).ok()?));
            s.views = all.iter().filter_map(good).collect();
        }
        if let Some(l) = v.get("looks") {
            s.looks = Looks::read(l);
        }
        take(v, "key_set", &mut s.key_set);
        take(v, "keys", &mut s.keys);
        take(v, "unit", &mut s.unit);
        take(v, "window", &mut s.window);
        if let Some(l) = v.get("recent") {
            take_list(l, &mut s.recent);
            s.recent.truncate(RECENT);
        }
        s
    }

    /// Never fails: a file that cannot be read is set aside, and the reason returned with the
    /// standard settings.
    pub fn load(path: &Path) -> (Self, Option<String>) {
        let text = match fs::read(path) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return (Self::default(), None),
            Err(e) => return (Self::default(), Some(format!("Could not read your settings: {e}"))),
        };
        match serde_json::from_slice::<Value>(&text) {
            Ok(v) if v.is_object() => (Self::read(&v), None),
            _ => {
                let aside = path.with_extension("damaged.json");
                let kept = fs::rename(path, &aside).is_ok();
                let mut note = "Your settings file was damaged, so this is a fresh start.".to_owned();
                if kept {
                    note += " The old file was kept beside it.";
                }
                (Self::default(), Some(note))
            }
        }
    }

    /// Writes beside the old file first, so a crash cannot leave half a file.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let part = path.with_extension("part");
        fs::write(&part, serde_json::to_vec_pretty(self)?)?;
        fs::rename(part, path)
    }

    pub fn opened(&mut self, path: &Path) {
        self.recent.retain(|p| p != path);
        self.recent.insert(0, path.to_owned());
        self.recent.truncate(RECENT);
    }
}

/// Where the settings live. `None` when the system gives no home folder, and then nothing is kept.
pub fn path() -> Option<PathBuf> {
    let var = |k| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(p) = var("ECAD_SETTINGS") {
        return Some(p);
    }
    let base = if cfg!(target_os = "macos") {
        var("HOME")?.join("Library/Application Support")
    } else if cfg!(windows) {
        var("APPDATA")?
    } else {
        var("XDG_CONFIG_HOME").or_else(|| Some(var("HOME")?.join(".config")))?
    };
    Some(base.join(NAME).join("settings.json"))
}

/// A folder for what can be made again, which the system or the user may empty.
pub fn cache() -> Option<PathBuf> {
    let var = |k| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let base = if cfg!(target_os = "macos") {
        var("HOME")?.join("Library/Caches")
    } else if cfg!(windows) {
        var("LOCALAPPDATA")?
    } else {
        var("XDG_CACHE_HOME").or_else(|| Some(var("HOME")?.join(".cache")))?
    };
    Some(base.join(NAME).join("models"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Panel;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ecad-app-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn settings_come_back_as_they_were_saved() {
        let file = folder("round").join("deep/settings.json");
        let mut s = Settings {
            unit: Unit::Mil,
            key_set: KeySet::Orcad,
            ..Default::default()
        };
        s.layout.move_to(Panel::Browse, crate::layout::Side::Right, 0);
        s.layouts.insert("Mine é".into(), s.layout.clone());
        s.keys.insert("route".into(), "X|P T".into());
        s.looks.dark_layers.insert(2, 0x123456);
        s.window = Some([1., 2., 900., 700.]);
        let view = BoardView {
            layer: 3,
            seen: vec![true, false],
            others: Others::Hide,
            extras: vec!["silk".into()],
            strength: [0.5; 5],
            flipped: true,
        };
        s.views.insert("Power".into(), view);
        s.opened(Path::new("/a b/board.kicad_pcb"));
        s.save(&file).expect("a temporary folder can be written");
        assert_eq!(Settings::load(&file), (s, None));
    }

    #[test]
    fn a_damaged_file_is_kept_and_the_app_still_starts() {
        let dir = folder("bad");
        fs::create_dir_all(&dir).expect("a temporary folder");
        for bad in [&b"{\"layout\": {"[..], b"", b"\xff\xfe\0", b"[1,2]", b"null"] {
            let file = dir.join("settings.json");
            fs::write(&file, bad).expect("a temporary file");
            let (s, note) = Settings::load(&file);
            assert_eq!(s, Settings::default());
            assert!(note.is_some());
            assert_eq!(fs::read(dir.join("settings.damaged.json")).ok().as_deref(), Some(bad));
        }
        assert_eq!(Settings::load(&dir.join("none.json")), (Settings::default(), None));
    }

    #[test]
    fn one_bad_value_costs_only_itself() {
        let s = Settings::read(&serde_json::json!({
            "unit": "furlong", "key_set": "kicad", "keys": 4, "recent": ["/x", 9], "from_the_future": {}
        }));
        assert_eq!((s.unit, s.key_set), (Unit::Mm, KeySet::Kicad));
        assert_eq!(s.recent, [PathBuf::from("/x")]);
    }

    #[test]
    fn recent_files_are_newest_first_without_repeats() {
        let mut s = Settings::default();
        for i in 0..14 {
            s.opened(Path::new(&format!("/{}", i % 12)));
        }
        assert_eq!(s.recent.len(), RECENT);
        assert_eq!(s.recent[0], Path::new("/1"));
        assert_eq!(s.recent.iter().filter(|p| **p == *Path::new("/1")).count(), 1);
    }

    #[test]
    fn lengths_read_in_both_units() {
        assert_eq!(Unit::Mm.full(250_000., 3), "0.250 mm");
        assert_eq!(Unit::Mil.show(254_000., 3), "10.0");
        assert_eq!(Unit::Mil.show(23_350_000., 2), "919");
    }
}
