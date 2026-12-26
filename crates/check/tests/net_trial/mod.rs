//! A board with settings of nets, and what KiCad's own program and our checks find on it.

// Each test has its own need of this.
#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use ecad_check::drc::{Checked, Finding, Kind, Progress};
use ecad_kicad::{LoadedBoard, load_board, load_settings};
use ecad_model::*;
use ecad_rules::{NetRules, Rules};

use super::boards::draw;
use super::boards::names::{Key, Words, key, name_in_report, name_of, net_of, nets_in_report};

pub struct Trial {
    folder: PathBuf,
    path: PathBuf,
    pub loaded: LoadedBoard,
    settings: DesignSettings,
    plain: [BTreeSet<Key>; 2],
}

impl Drop for Trial {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

impl Trial {
    pub fn new(path: &Path) -> Self {
        let loaded = load_board(path).unwrap();
        let settings = load_settings(path, &loaded).unwrap();
        // Tests of one file run side by side.
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let folder = std::env::temp_dir().join(format!("ecad-net-rules-{}-{number}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let copy = folder.join("board.kicad_pcb");
        std::fs::copy(path, &copy).unwrap();
        std::fs::copy(path.with_extension("kicad_pro"), folder.join("board.kicad_pro")).unwrap();
        let mut trial = Self {
            folder,
            path: copy,
            loaded,
            settings,
            plain: Default::default(),
        };
        let plain = trial.found(None, &trial.loaded.board.net_routing.clone());
        trial.plain = plain;
        trial
    }

    pub fn rules(&self) -> Rules {
        Rules::new(&self.loaded.board, &self.settings, draw)
    }

    /// Everything that KiCad finds and that we find with this rule file.
    pub fn found(&self, text: Option<&str>, routing: &Arc<BTreeMap<Arc<str>, NetRouting>>) -> [BTreeSet<Key>; 2] {
        let text = text.unwrap_or("(version 1)\n");
        std::fs::write(self.path.with_extension("kicad_dru"), text).unwrap();
        let board = Board {
            custom_rules: Some(text.into()),
            net_routing: routing.clone(),
            ..self.loaded.board.clone()
        };
        let checked = Checked::new(Rules::new(&board, &self.settings, draw), &Progress::default()).unwrap();
        assert_eq!(checked.rules().problems(), []);
        let findings = checked.findings().into_iter();
        let ours = findings.filter(|f| f.severity != Severity::Ignore);
        [self.by_kicad(), ours.map(|f| self.key(&f)).collect()]
    }

    fn by_kicad(&self) -> BTreeSet<Key> {
        let report = self.path.with_extension("json");
        let run = Command::new("/Applications/KiCad/KiCad.app/Contents/MacOS/kicad-cli")
            .args(["pcb", "drc", "--format", "json", "--severity-all", "--all-track-errors"])
            .args(["--units", "mm", "-o"])
            .arg(&report)
            .arg(&self.path)
            .output()
            .unwrap();
        assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
        let json: serde_json::Value = serde_json::from_slice(&std::fs::read(report).unwrap()).unwrap();
        let text = String::from_utf8_lossy(&self.loaded.tree.to_bytes()).into_owned();
        let words = Words::of(&text);
        let of = |one: &serde_json::Value| {
            let kind = one["type"].as_str().unwrap();
            let items = one["items"].as_array().unwrap().iter();
            let names = match is_about_net(kind) {
                true => items.map(nets_in_report).collect(),
                false => items.map(|item| name_in_report(item, &words)).collect(),
            };
            key(kind, names)
        };
        json["violations"].as_array().unwrap().iter().map(of).collect()
    }

    fn key(&self, finding: &Finding) -> Key {
        let kind = finding.kind.key();
        let items = finding.items.iter();
        let names = match is_about_net(kind) {
            true => items.map(|&id| net_of(&self.loaded, id)).collect(),
            false => items.map(|&id| name_of(&self.loaded, id)).collect(),
        };
        key(kind, names)
    }

    /// What KiCad and we find of a kind that is not found without the settings.
    pub fn brought(&self, net: NetId, kind: Kind, change: impl FnOnce(&mut NetRules)) -> [BTreeSet<Key>; 2] {
        let rules = self.rules();
        let mut settings = rules.net_rules(net);
        change(&mut settings);
        let done = rules.change_nets(&[(net, settings)]).unwrap();
        let found = self.found(done.custom_rules.as_deref(), &done.net_routing);
        let mut new = found.into_iter().zip(&self.plain).map(|(found, plain)| {
            let new = found.difference(plain).filter(|(k, _)| k == kind.key());
            new.cloned().collect::<BTreeSet<Key>>()
        });
        [new.next().unwrap(), new.next().unwrap()]
    }

    /// How long KiCad says a net is, once a limit makes it say so.
    pub fn length_by_kicad(&self, net: NetId) -> Nm {
        self.brought(net, Kind::Length, |own| own.length.max = Some(1));
        let report = std::fs::read(self.path.with_extension("json")).unwrap();
        let json: serde_json::Value = serde_json::from_slice(&report).unwrap();
        let mut all = json["violations"].as_array().unwrap().iter();
        let one = all.find(|one| one["type"] == Kind::Length.key()).unwrap();
        let said = one["description"].as_str().unwrap();
        let figure = said.split("actual ").nth(1).and_then(|rest| rest.split(' ').next());
        mm(figure.unwrap_or_else(|| panic!("{said}")).parse().unwrap())
    }
}

fn is_about_net(kind: &str) -> bool {
    [Kind::Length, Kind::ViaCount].iter().any(|k| k.key() == kind)
}
