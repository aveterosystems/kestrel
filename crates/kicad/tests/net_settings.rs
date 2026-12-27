//! Net classes, colours and limits changed and written back to a project file, with nothing else in it touched.
//!
//! `scripts/corpus.sh` fetches the larger files. Run those with `cargo test --release -- --ignored`.

mod common;

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

use common::*;
use ecad_kicad::ProjectRules;
use ecad_model::*;

fn read_net_settings(path: &Path) -> NetSettings {
    (*ProjectRules::read(path).nets).clone()
}

fn write_net_settings(path: &Path, old: &NetSettings, new: &NetSettings) -> Result<(), ecad_kicad::Error> {
    let rules = |nets: &NetSettings| ProjectRules {
        nets: Arc::new(nets.clone()),
        ..ProjectRules::default()
    };
    rules(new).write(path, &rules(old))
}

/// As KiCad 10 writes it, but for a number with a zero it would leave out and a key it does not know.
const FILE: &str = r#"{
  "board": {
    "own": 1.500
  },
  "net_settings": {
    "classes": [
      {
        "clearance": 0.2,
        "name": "Default",
        "priority": 2147483647,
        "track_width": 0.2,
        "wire_width": 6
      },
      {
        "bus_width": 12,
        "clearance": 0.3,
        "name": "Power",
        "pcb_color": "rgba(0, 0, 0, 0.000)",
        "priority": 0,
        "schematic_color": "rgba(0, 0, 0, 0.000)",
        "wire_width": 9
      },
      {
        "name": "Gone",
        "priority": 1
      }
    ],
    "meta": {
      "version": 5
    },
    "net_colors": null,
    "netclass_assignments": null,
    "netclass_patterns": [
      {
        "netclass": "Power",
        "pattern": "+*"
      }
    ]
  },
  "text_variables": {}
}
"#;

fn class_mut<'a>(settings: &'a mut NetSettings, name: &str) -> &'a mut ClassSettings {
    let mut classes = settings.classes.iter_mut();
    classes.find(|class| &*class.values.name == name).unwrap()
}

/// Writes the settings of a project after a change to them, and gives them as they were and are, with the text.
fn changed(folder: &Folder, text: &str, change: impl FnOnce(&mut NetSettings)) -> (NetSettings, NetSettings, String) {
    let path = folder.0.join("one.kicad_pro");
    std::fs::write(&path, text).unwrap();
    let before = read_net_settings(&path);
    let mut after = before.clone();
    change(&mut after);
    write_net_settings(&path, &before, &after).unwrap();
    (before, after, std::fs::read_to_string(path).unwrap())
}

#[test]
fn only_what_is_different_is_written() {
    let folder = Folder::new("net settings");
    let same = changed(&folder, FILE, |_| {});
    assert_eq!(same.2, FILE);
    let (_, _, text) = changed(&folder, FILE, |nets| {
        let power = class_mut(nets, "Power");
        power.values.clearance = None;
        power.values.via_drill = Some(400_000);
        power.values.name = "Supply".into();
        power.board_colour = Some(0xff8000);
        nets.classes.retain(|class| &*class.values.name != "Gone");
        nets.patterns[0].class = "Supply".into();
        nets.colours.insert("GND".into(), 0x00ff00);
        nets.assigned.insert("/A".into(), vec!["Supply".into()]);
    });
    let want = FILE
        .replace(
            "        \"clearance\": 0.3,\n        \"name\": \"Power\"",
            "        \"name\": \"Supply\"",
        )
        .replace(
            "\"pcb_color\": \"rgba(0, 0, 0, 0.000)\"",
            "\"pcb_color\": \"rgb(255, 128, 0)\"",
        )
        .replace(
            "        \"wire_width\": 9",
            "        \"via_drill\": 0.4,\n        \"wire_width\": 9",
        )
        .replace(
            ",\n      {\n        \"name\": \"Gone\",\n        \"priority\": 1\n      }",
            "",
        )
        .replace(
            "\"net_colors\": null",
            "\"net_colors\": {\n      \"GND\": \"rgb(0, 255, 0)\"\n    }",
        )
        .replace(
            "\"netclass_assignments\": null",
            "\"netclass_assignments\": {\n      \"/A\": [\n        \"Supply\"\n      ]\n    }",
        )
        .replace("\"netclass\": \"Power\"", "\"netclass\": \"Supply\"");
    assert_eq!(text, want);
}

#[test]
fn a_new_class_stands_before_the_others_and_a_missing_file_is_made() {
    let folder = Folder::new("net settings");
    let class = || {
        let values = NetClass {
            name: "New".into(),
            track_width: Some(500_000),
            ..Default::default()
        };
        ClassSettings::new(values, -1)
    };
    let (_, _, text) = changed(&folder, FILE, |nets| nets.classes.push(class()));
    let new = "      {\n        \"name\": \"New\",\n        \"pcb_color\": \"rgba(0, 0, 0, 0.000)\",\n        \
               \"priority\": -1,\n        \"schematic_color\": \"rgba(0, 0, 0, 0.000)\",\n        \"track_width\": \
               0.5,\n        \"tuning_profile\": \"\"\n      },\n      {\n        \"bus_width\"";
    assert_eq!(text, FILE.replace("      {\n        \"bus_width\"", new));

    let path = folder.0.join("other.kicad_pro");
    let mut wanted = NetSettings::default();
    wanted.classes[0].values.clearance = Some(150_000);
    wanted.classes.push(class());
    // The board had these itself, so nothing has changed, but there is nowhere else to keep them now.
    write_net_settings(&path, &NetSettings::default(), &wanted).unwrap();
    let read = read_net_settings(&path);
    assert_eq!(read.classes.len(), 2);
    assert_eq!(read.classes[0].values.clearance, Some(150_000));
    assert_eq!(read.classes[0].values.via_drill, Some(300_000));
    assert_eq!(read.classes[1].values, wanted.classes[1].values);
}

#[test]
fn only_the_limits_that_are_different_are_written() {
    const RULES: &str = r#"{
  "board": {
    "design_settings": {
      "rules": {
        "min_clearance": 0.1,
        "min_hole_clearance": 0.250,
        "min_via_diameter": 0.4,
        "own": 1
      }
    }
  }
}
"#;
    let folder = Folder::new("limits");
    let path = folder.0.join("one.kicad_pro");
    std::fs::write(&path, RULES).unwrap();
    let before = ProjectRules::read(&path);
    let mut after = before.clone();
    let limits = Arc::make_mut(&mut after.limits);
    limits.clearance = Some(127_000);
    limits.hole = Some(200_000);
    limits.via_size = None;
    // It is in the board's file.
    limits.mask_margin = 1;
    after.write(&path, &before).unwrap();
    let want = RULES
        .replace("\"min_clearance\": 0.1", "\"min_clearance\": 0.127")
        .replace("\"min_via_diameter\": 0.4", "\"min_through_hole_diameter\": 0.2");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), want);
    let read = ProjectRules::read(&path).limits;
    assert_eq!((read.hole, read.via_size), (Some(200_000), None));

    let other = folder.0.join("other.kicad_pro");
    after.write(&other, &ProjectRules::default()).unwrap();
    assert_eq!(ProjectRules::read(&other).limits, read);
}

#[test]
fn a_file_that_is_no_project_is_left_alone() {
    let folder = Folder::new("net settings");
    let path = folder.0.join("one.kicad_pro");
    let mut wanted = NetSettings::default();
    wanted.colours.insert("GND".into(), 1);
    for text in ["{\"net_settings\": ", "[]"] {
        std::fs::write(&path, text).unwrap();
        assert!(write_net_settings(&path, &NetSettings::default(), &wanted).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
    }
}

/// Everything a user can do, done to every project there is. What is read again is what was asked for, and all lines
/// that are not of the net settings are there as they were.
#[test]
#[ignore = "needs the corpus"]
fn every_project_keeps_all_but_what_is_changed() {
    let all = files(&[corpus()], |name| name.ends_with(".kicad_pro"));
    let folder = Folder::new("net settings");
    let mut done = 0;
    for path in &all {
        let Ok(text) = std::fs::read_to_string(path) else {
            continue;
        };
        if serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&text).is_err() {
            continue;
        }
        let (before, wanted, written) = changed(&folder, &text, change_everything);
        let read = read_net_settings(&folder.0.join("one.kicad_pro"));
        assert_same(&read, &wanted, path);
        if text.contains("\"net_settings\": {\n") {
            assert_eq!(rest_of(&text), rest_of(&written), "{}", shown(path));
        }
        assert_kept(&text, &written, &before, &wanted, path);
        done += 1;
    }
    println!("{done} projects");
    assert!(done > 200);
}

fn change_everything(nets: &mut NetSettings) {
    nets.classes[0].values.clearance = Some(123_000);
    let last = nets.classes.len() - 1;
    if last > 0 {
        let class = &mut nets.classes[last];
        let old = std::mem::replace(&mut class.values.name, "Renamed".into());
        class.values.track_width = Some(234_000);
        class.board_colour = Some(0x102030);
        class.sheet_colour = None;
        nets.patterns
            .iter_mut()
            .filter(|p| p.class == old)
            .for_each(|p| p.class = "Renamed".into());
        let given = nets.assigned.values_mut().flatten();
        given
            .filter(|class| **class == old)
            .for_each(|class| *class = "Renamed".into());
    }
    if last > 1 {
        let gone = nets.classes.remove(1).values.name;
        nets.patterns.retain(|p| p.class != gone);
        nets.assigned
            .values_mut()
            .for_each(|classes| classes.retain(|class| *class != gone));
        nets.assigned.retain(|_, classes| !classes.is_empty());
    }
    let first = nets.classes.iter().map(|class| class.priority).min().unwrap();
    let values = NetClass {
        name: "New \"one\"".into(),
        via_size: Some(700_000),
        ..Default::default()
    };
    nets.classes.push(ClassSettings::new(values, first - 1));
    nets.patterns.push(ClassPattern {
        pattern: "/New (net)".into(),
        class: "New \"one\"".into(),
    });
    nets.colours.pop_first();
    nets.colours.insert("/New (net)".into(), 0xffffff);
}

fn assert_same(read: &NetSettings, wanted: &NetSettings, path: &Path) {
    let by_name = |nets: &NetSettings| {
        let mut classes = nets.classes.clone();
        classes.sort_by_key(|c| c.priority);
        let all = classes.into_iter().map(|c| (c.values, c.board_colour, c.sheet_colour));
        let (default, others): (Vec<_>, Vec<_>) = all.partition(|c| &*c.0.name == DEFAULT_CLASS);
        (default[0].0.clearance, others)
    };
    let path = shown(path);
    assert_eq!(by_name(read), by_name(wanted), "{path}");
    assert_eq!(read.patterns, wanted.patterns, "{path}");
    assert_eq!(read.colours, wanted.colours, "{path}");
    let given = |nets: &NetSettings| {
        let mut given = nets.assigned.clone();
        given.retain(|_, classes| !classes.is_empty());
        given
    };
    assert_eq!(given(read), given(wanted), "{path}");
    let mut classes = [read, wanted].map(|nets| NetClasses::new(Arc::new(nets.clone())));
    for net in wanted.assigned.keys().chain(wanted.colours.keys()) {
        let [read, wanted] = classes.each_mut().map(|classes| classes.of(net).name);
        assert_eq!(read, wanted, "{path} {net}");
    }
}

/// The lines before and after the net settings.
fn rest_of(text: &str) -> (Vec<&str>, Vec<&str>) {
    let at = |line: &str| line.trim_start().starts_with("\"net_settings\"");
    let before = text.split_inclusive('\n').take_while(|line| !at(line)).collect();
    let inside = text.split_inclusive('\n').skip_while(|line| !at(line)).skip(1);
    let after = inside
        .skip_while(|line| !line.starts_with("  }") && !line.starts_with('}'))
        .collect();
    (before, after)
}

/// Whatever the model does not know of a class that stays is still there.
fn assert_kept(before: &str, after: &str, old: &NetSettings, new: &NetSettings, path: &Path) {
    let read = |text: &str| -> serde_json::Value { serde_json::from_str(text).unwrap() };
    let (before, after) = (read(before), read(after));
    let class = |file: &serde_json::Value, name: &str| {
        let all = file["net_settings"]["classes"].as_array().cloned().unwrap_or_default();
        all.into_iter().rfind(|class| class["name"] == name)
    };
    const KNOWN: [&str; 11] = [
        "name",
        "priority",
        "clearance",
        "track_width",
        "via_diameter",
        "via_drill",
        "diff_pair_width",
        "diff_pair_gap",
        "pcb_color",
        "schematic_color",
        "nets",
    ];
    for kept in &new.classes {
        let was = old.classes.iter().find(|class| class.id == kept.id);
        let Some(was) = was.and_then(|was| class(&before, &was.values.name)) else {
            continue;
        };
        let now = class(&after, &kept.values.name).unwrap();
        let known: BTreeSet<&str> = KNOWN.into();
        for (key, value) in was
            .as_object()
            .unwrap()
            .iter()
            .filter(|(key, _)| !known.contains(&***key))
        {
            assert_eq!(now[key], *value, "{} {key}", shown(path));
        }
    }
}
