//! Shortcuts: which keys run which command, pairs of keys, and changing them.

use std::collections::{BTreeMap, HashMap};

use gpui::Keystroke;
use serde::{Deserialize, Serialize};

use crate::commands::{COMMANDS, Command, index};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KeySet {
    #[default]
    Altium,
    Orcad,
    Kicad,
}

impl KeySet {
    pub const ALL: [Self; 3] = [Self::Altium, Self::Orcad, Self::Kicad];

    pub fn title(self) -> &'static str {
        ["Altium Designer", "OrCAD", "KiCad"][self as usize]
    }

    /// The commands whose keys differ from Altium's.
    fn changes(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Altium => &[],
            // From the OrCAD Capture quick reference for the schematic, and Allegro's function
            // keys for the board.
            Self::Orcad => &[
                ("route", "F3"),
                ("fit", "F2"),
                ("props", "F4|Ctrl+E"),
                ("measure", "Shift+F4"),
                ("bare", ""),
                ("symbol", "P"),
                ("wire", "W"),
                ("bus", "B"),
                ("label", "N"),
                ("power", "F|G"),
                ("nc", "X"),
                ("mirror", "H"),
                ("mirrorup", "V"),
                ("rotate", "R|Ctrl+R"),
                ("find", "Ctrl+K|Ctrl+F"),
                ("flip", "V B"),
            ],
            // From the KiCad 10 manuals.
            Self::Kicad => &[
                ("route", "X"),
                ("pair", "6"),
                ("tune", "7"),
                ("via", "V|Ctrl+Shift+X"),
                ("part", "A"),
                ("zone", "Ctrl+Shift+Z"),
                ("rulearea", "Ctrl+Shift+K"),
                ("side", "F"),
                ("lock", "L"),
                ("copper", "U"),
                ("others", "H"),
                ("symbol", "A"),
                ("wire", "W"),
                ("bus", "B"),
                ("label", "L"),
                ("power", "P"),
                ("sheet", "S"),
                ("nc", "Q"),
                ("rotate", "R"),
                ("rotateback", "Shift+R"),
                ("props", "E"),
                ("measure", "Ctrl+Shift+M"),
                ("units", "Ctrl+U"),
                ("d3", "Alt+3|3"),
                ("fit", "Home|Ctrl+Home"),
                ("update", "F8"),
                ("find", "Ctrl+K|Ctrl+F"),
                ("redo", "Ctrl+Y"),
                ("flip", ""),
                ("viewopts", ""),
            ],
        }
    }
}

const MAC: bool = cfg!(target_os = "macos");
/// On a Mac these go with Command, as every Mac app has them. The rest keep Control, so they
/// cannot hide a system shortcut such as Command W.
const COMMAND_KEYS: [&str; 10] = ["K", "Z", "A", "Y", "X", "C", "V", "S", "O", "Q"];

/// The keys of every command, worked out from a set and the user's own changes.
pub struct Keys {
    set: KeySet,
    own: BTreeMap<String, String>,
    of: Vec<Vec<String>>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Press {
    Run(&'static str),
    /// The first of a pair: show what can follow.
    Wait(String),
    /// A pair that was started is given up.
    Cancel,
    Nothing,
}

/// What a change of shortcut did.
#[derive(Debug, PartialEq, Eq)]
pub enum Changed {
    Set,
    Cleared,
    /// Commands left with no keys at all.
    Lost(Vec<&'static str>),
    /// The first key already does something alone, so the pair cannot be typed.
    Blocked,
}

impl Keys {
    pub fn new(set: KeySet, own: BTreeMap<String, String>) -> Self {
        let mut keys = Self { set, own, of: vec![] };
        keys.work_out();
        keys
    }

    pub fn own(&self) -> &BTreeMap<String, String> {
        &self.own
    }

    fn asked(&self, c: &Command) -> impl Iterator<Item = String> + use<> {
        let set = self
            .set
            .changes()
            .iter()
            .find(|(id, _)| *id == c.id)
            .map_or(c.keys, |(_, k)| k);
        let text = self.own.get(c.id).cloned().unwrap_or_else(|| set.to_owned());
        text.split('|')
            .filter(|k| !k.is_empty())
            .map(str::to_owned)
            .collect::<Vec<_>>()
            .into_iter()
    }

    /// A pair such as R I cannot be typed when R alone already does something in the same place,
    /// so it is not offered.
    fn work_out(&mut self) {
        let asked: Vec<Vec<String>> = COMMANDS.iter().map(|c| self.asked(c).collect()).collect();
        let mut single: HashMap<&str, Vec<usize>> = HashMap::new();
        for (i, keys) in asked.iter().enumerate() {
            for k in keys.iter().filter(|k| !k.contains(' ')) {
                single.entry(k).or_default().push(i);
            }
        }
        let free = |i: usize, k: &String| {
            let Some((first, _)) = k.split_once(' ') else {
                return true;
            };
            let takers = single.get(first).into_iter().flatten();
            !takers.into_iter().any(|&j| j != i && COMMANDS[i].meets(&COMMANDS[j]))
        };
        self.of = asked
            .iter()
            .enumerate()
            .map(|(i, keys)| keys.iter().filter(|k| free(i, k)).cloned().collect())
            .collect();
    }

    pub fn of(&self, id: &str) -> &[String] {
        index(id).map_or(&[], |i| &self.of[i])
    }

    /// The first shortcut of a command as it is written on this system, or nothing.
    pub fn text(&self, id: &str) -> String {
        self.of(id).first().map(|k| show(k)).unwrap_or_default()
    }

    /// What a key does, given the one held before it and which commands apply here.
    pub fn press(&self, held: Option<&str>, chord: &str, here: impl Fn(&Command) -> bool) -> Press {
        if held.is_some() && chord == "Escape" {
            return Press::Cancel;
        }
        let find = |keys: &str| {
            let hit = |(c, of): &(&Command, &Vec<String>)| of.iter().any(|k| k == keys) && here(c);
            COMMANDS.iter().zip(&self.of).find(hit).map(|(c, _)| c.id)
        };
        if let Some(id) = held.and_then(|h| find(&format!("{h} {chord}"))) {
            return Press::Run(id);
        }
        if let Some(id) = find(chord) {
            return Press::Run(id);
        }
        if self.after(chord, here).is_empty() {
            return if held.is_some() { Press::Cancel } else { Press::Nothing };
        }
        Press::Wait(chord.to_owned())
    }

    /// Everything that can follow the first key of a pair.
    pub fn after(&self, first: &str, here: impl Fn(&Command) -> bool) -> Vec<(String, &'static Command)> {
        let rest = |k: &String| Some(k.strip_prefix(first)?.strip_prefix(' ')?.to_owned());
        COMMANDS
            .iter()
            .zip(&self.of)
            .filter(|(c, _)| here(c))
            .flat_map(|(c, of)| of.iter().filter_map(rest).map(move |k| (k, c)))
            .collect()
    }

    /// Gives a command new keys, taking them from any other that would be in the way.
    pub fn set(&mut self, id: &'static str, keys: &str) -> Changed {
        let Some(me) = index(id) else { return Changed::Set };
        let had: Vec<usize> = (0..COMMANDS.len())
            .filter(|&i| i != me && COMMANDS[i].ready && !self.of[i].is_empty())
            .collect();
        for (i, c) in COMMANDS.iter().enumerate() {
            if i == me || keys.is_empty() || !c.meets(&COMMANDS[me]) {
                continue;
            }
            let now: Vec<String> = self.asked(c).collect();
            if now.iter().any(|k| k == keys) {
                let left: Vec<String> = now.into_iter().filter(|k| k != keys).collect();
                self.own.insert(c.id.to_owned(), left.join("|"));
            }
        }
        self.own.insert(id.to_owned(), keys.to_owned());
        self.work_out();
        let lost: Vec<_> = had
            .into_iter()
            .filter(|&i| self.of[i].is_empty())
            .map(|i| COMMANDS[i].title)
            .collect();
        if keys.contains(' ') && self.of[me].is_empty() {
            Changed::Blocked
        } else if !lost.is_empty() {
            Changed::Lost(lost)
        } else if keys.is_empty() {
            Changed::Cleared
        } else {
            Changed::Set
        }
    }

    pub fn reset(&mut self, id: &str) {
        self.own.remove(id);
        self.work_out();
    }

    pub fn reset_all(&mut self) {
        self.own.clear();
        self.work_out();
    }

    /// The shortcuts of one key the system can handle itself, so its menus show them. A plain
    /// letter is left out, as it would be taken from someone typing.
    pub fn native(&self) -> Vec<(&'static str, String)> {
        let safe = |k: &&String| {
            !k.contains(' ')
                && (k.starts_with("Ctrl+")
                    || k.starts_with("Alt+")
                    || k.trim_start_matches("Shift+").len() > 1 && k.trim_start_matches("Shift+").starts_with('F'))
        };
        // The system shows the last one it was given, and the first is the one we want shown.
        let mut all = vec![];
        for (c, of) in COMMANDS.iter().zip(&self.of) {
            all.extend(of.iter().filter(safe).rev().map(|k| (c.id, stroke(k))));
        }
        all
    }
}

/// The name of a key as shortcuts are written here, such as `Ctrl+Shift+L`, or `None` for a
/// modifier on its own.
pub fn chord(k: &Keystroke) -> Option<String> {
    let m = &k.modifiers;
    let key = match k.key.as_str() {
        "" | "shift" | "control" | "alt" | "platform" | "function" | "cmd" | "fn" => return None,
        "space" | " " => "Space".into(),
        "pageup" => "PageUp".into(),
        "pagedown" => "PageDown".into(),
        k if k.chars().count() == 1 => k.to_uppercase(),
        k => {
            let mut c = k.chars();
            c.next()
                .map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
        }
    };
    let long = key.chars().count() > 1;
    let letter = key.chars().all(char::is_alphabetic);
    let mut s = String::new();
    if m.platform && MAC && !COMMAND_KEYS.contains(&key.as_str()) {
        s += "Cmd+";
    } else if m.control || (m.platform && MAC) {
        s += "Ctrl+";
    }
    if m.alt {
        s += "Alt+";
    }
    if m.shift && (long || letter) {
        s += "Shift+";
    }
    Some(s + &key)
}

/// A shortcut as people read it on this system.
pub fn show(keys: &str) -> String {
    keys.split(' ').map(show_one).collect::<Vec<_>>().join(" ")
}

fn show_one(k: &str) -> String {
    let (mods, key) = split(k);
    let mut s = String::new();
    for m in mods {
        s += &match (m, MAC) {
            ("Ctrl", true) if COMMAND_KEYS.contains(&key) => "⌘".to_owned(),
            ("Ctrl", true) => "⌃".to_owned(),
            ("Cmd", _) => "⌘".to_owned(),
            ("Alt", true) => "⌥".to_owned(),
            ("Shift", true) => "⇧".to_owned(),
            (m, _) => format!("{m} "),
        };
    }
    s + match key {
        "Delete" | "Backspace" if MAC => "⌫",
        "Delete" => "Del",
        "PageDown" => "PgDn",
        "PageUp" => "PgUp",
        "Escape" => "Esc",
        "-" => "−",
        k => k,
    }
}

fn split(k: &str) -> (Vec<&str>, &str) {
    // The last character may itself be a plus.
    let at = k[..k.len().saturating_sub(1)].rfind('+').map_or(0, |i| i + 1);
    (k[..at].split('+').filter(|m| !m.is_empty()).collect(), &k[at..])
}

/// The same shortcut in GPUI's spelling.
fn stroke(k: &str) -> String {
    let (mods, key) = split(k);
    let mut s = String::new();
    for m in mods {
        s += match m {
            "Ctrl" if MAC && COMMAND_KEYS.contains(&key) => "cmd-",
            "Ctrl" => "ctrl-",
            "Cmd" => "cmd-",
            "Alt" => "alt-",
            _ => "shift-",
        };
    }
    s + &key.to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::Place;

    fn keys(set: KeySet) -> Keys {
        Keys::new(set, BTreeMap::new())
    }
    fn board(c: &Command) -> bool {
        matches!(c.place, Place::Anywhere | Place::Board)
    }
    fn sheet(c: &Command) -> bool {
        matches!(c.place, Place::Anywhere | Place::Schematic)
    }

    #[test]
    fn pairs_wait_for_their_second_key() {
        let k = keys(KeySet::Altium);
        assert_eq!(k.press(None, "P", board), Press::Wait("P".into()));
        assert_eq!(k.press(Some("P"), "T", board), Press::Run("route"));
        assert_eq!(k.press(Some("P"), "Escape", board), Press::Cancel);
        assert_eq!(k.press(Some("P"), "J", board), Press::Wait("J".into()));
        assert_eq!(k.press(Some("P"), "Q", board), Press::Run("units"));
        assert_eq!(k.press(Some("P"), "F9", board), Press::Cancel);
        assert_eq!(k.press(None, "F9", board), Press::Nothing);
        let after: Vec<_> = k.after("P", board).into_iter().map(|(k, c)| (k, c.id)).collect();
        assert!(after.contains(&("V".into(), "via")) && !after.iter().any(|(_, id)| *id == "wire"));
        assert!(k.after("P", sheet).iter().any(|(_, c)| c.id == "wire"));
    }

    #[test]
    fn a_key_used_alone_hides_the_pairs_it_would_block() {
        // In OrCAD's set R rotates, so R I for the bill of materials cannot be typed.
        let k = keys(KeySet::Orcad);
        assert!(k.of("bom").is_empty() && !k.of("rotate").is_empty());
        // P places a part on a sheet, but on a board the P pairs still work.
        assert_eq!(k.press(None, "P", sheet), Press::Run("symbol"));
        assert_eq!(k.press(None, "P", board), Press::Wait("P".into()));
        assert_eq!(k.press(Some("P"), "V", board), Press::Run("via"));
    }

    #[test]
    fn the_sets_match_the_mockup() {
        assert_eq!(keys(KeySet::Altium).of("fit"), ["V F", "Ctrl+PageDown", "Home"]);
        assert_eq!(keys(KeySet::Orcad).of("route"), ["F3"]);
        assert_eq!(keys(KeySet::Kicad).of("route"), ["X"]);
        assert!(keys(KeySet::Kicad).of("flip").is_empty());
        for set in KeySet::ALL {
            for (id, _) in set.changes() {
                assert!(index(id).is_some(), "{id}");
            }
        }
    }

    #[test]
    fn no_set_gives_one_key_to_two_commands_in_the_same_place() {
        for set in KeySet::ALL {
            let k = keys(set);
            for (i, a) in COMMANDS.iter().enumerate() {
                for (j, b) in COMMANDS.iter().enumerate().skip(i + 1) {
                    if a.meets(b)
                        && let Some(both) = k.of[i].iter().find(|x| k.of[j].contains(x))
                    {
                        panic!("{set:?}: {both} runs {} and {}", a.id, b.id);
                    }
                }
            }
        }
    }

    #[test]
    fn changing_a_shortcut_says_what_it_costs() {
        let mut k = keys(KeySet::Altium);
        // Q was the only key for units.
        assert_eq!(k.set("route", "Q"), Changed::Lost(vec!["Switch units"]));
        assert_eq!(k.press(None, "Q", board), Press::Run("route"));
        // P alone would block every P pair. Those with another shortcut keep it.
        let Changed::Lost(lost) = k.set("measure", "P") else {
            panic!("P pairs should be lost")
        };
        assert!(lost.contains(&"Place a via") && !lost.contains(&"Route a track"));
        assert_eq!(k.set("via", "P V"), Changed::Blocked);
        assert_eq!(k.set("measure", ""), Changed::Cleared);
        assert_eq!(k.press(None, "P", board), Press::Wait("P".into()));
        k.reset("route");
        assert_eq!(k.of("route"), ["P T", "Ctrl+W"]);
        k.reset_all();
        assert_eq!(k.of("units"), ["Q"]);
        // Wire is for sheets only, so it can share a key with a board command.
        assert_eq!(k.set("wire", "+"), Changed::Set);
        assert_eq!(k.press(None, "+", board), Press::Run("down"));
        assert_eq!(k.press(None, "+", sheet), Press::Run("wire"));
    }

    #[test]
    fn keys_are_named_the_way_they_are_typed() {
        let name = |k| chord(&Keystroke::parse(k).expect("a good test key")).unwrap_or_default();
        assert_eq!(name("p"), "P");
        assert_eq!(name("shift-s"), "Shift+S");
        assert_eq!(name("shift-?"), "?");
        assert_eq!(name("ctrl-shift-l"), "Ctrl+Shift+L");
        assert_eq!(name("space"), "Space");
        assert_eq!(name("pagedown"), "PageDown");
        assert_eq!(name("f12"), "F12");
        assert_eq!(name("alt-1"), "Alt+1");
        assert_eq!(
            chord(&Keystroke {
                key: "shift".into(),
                ..Default::default()
            }),
            None
        );
        assert_eq!(
            chord(&Keystroke {
                key: "é".into(),
                ..Default::default()
            }),
            Some("É".into())
        );
        assert_eq!(split("Ctrl++"), (vec!["Ctrl"], "+"));
        assert_eq!(split("+"), (vec![], "+"));
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn a_mac_shows_command_only_where_mac_apps_use_it() {
        assert_eq!(show("Ctrl+K"), "⌘K");
        assert_eq!(show("Ctrl+Shift+Z"), "⌘⇧Z");
        assert_eq!(show("Ctrl+W"), "⌃W");
        assert_eq!(show("Ctrl+PageDown"), "⌃PgDn");
        assert_eq!(show("P T"), "P T");
        let name = |k| chord(&Keystroke::parse(k).expect("a good test key")).unwrap_or_default();
        assert_eq!((name("cmd-k"), name("ctrl-k")), ("Ctrl+K".into(), "Ctrl+K".into()));
        // The system's close, never "route a track".
        assert_eq!(name("cmd-w"), "Cmd+W");
        assert_eq!(stroke("Ctrl+Shift+Z"), "cmd-shift-z");
        assert_eq!(stroke("Ctrl+W"), "ctrl-w");
    }
}
