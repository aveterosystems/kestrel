use std::collections::BTreeMap;

use gpui::Keystroke;

use crate::{
    commands::{COMMANDS, Command, Place, index},
    keys::{names::split, *},
};

fn keys(set: KeySet) -> Keys {
    Keys::new(set, BTreeMap::new())
}

fn board(command: &Command) -> bool {
    matches!(command.place, Place::Anywhere | Place::Board)
}

fn sheet(command: &Command) -> bool {
    matches!(command.place, Place::Anywhere | Place::Schematic)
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
    assert_eq!(keys(KeySet::Altium).of("fit"), ["V F", "V D", "Ctrl+PageDown"]);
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
    // R alone would block every R pair. Those with another shortcut keep it.
    let Changed::Lost(lost) = k.set("theme", "R") else {
        panic!("R pairs should be lost")
    };
    assert!(lost.contains(&"Bill of materials") && !lost.contains(&"Measure"));
    assert_eq!(k.set("bom", "R I"), Changed::Blocked);
    assert_eq!(k.set("theme", ""), Changed::Cleared);
    assert_eq!(k.press(None, "R", board), Press::Wait("R".into()));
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
    // Full screen, never "find".
    assert_eq!((name("cmd-f"), name("ctrl-cmd-f")), ("Ctrl+F".into(), "Cmd+F".into()));
    // The system's close, never "route a track".
    assert_eq!(name("cmd-w"), "Cmd+W");
    use crate::keys::names::stroke;
    assert_eq!(stroke("Ctrl+Shift+Z"), "cmd-shift-z");
    assert_eq!(stroke("Ctrl+W"), "ctrl-w");
}

/// Keys as Altium's own documentation lists them for the board, the schematic and every document, for all that this
/// program can do: https://www.altium.com/documentation/altium-designer/shortcut-keys
#[test]
fn the_altium_set_is_what_altium_lists() {
    let k = keys(KeySet::Altium);
    let solid = |c: &Command| matches!(c.place, Place::Anywhere | Place::Board | Place::ThreeD);
    let typed = |keys: &str, here: &dyn Fn(&Command) -> bool| {
        let mut held: Option<String> = None;
        for key in keys.split(' ') {
            match k.press(held.as_deref(), key, here) {
                Press::Run(id) => return id,
                Press::Wait(so_far) => held = Some(so_far),
                Press::Cancel | Press::Nothing => return "nothing",
            }
        }
        "more"
    };
    let everywhere = "Ctrl+C copy, Ctrl+X cut, Ctrl+V paste, Delete delete, Ctrl+Z undo, Ctrl+Y redo, Shift+F similar, \
        Ctrl+Shift+L al-left, Ctrl+Shift+R al-right, Ctrl+Shift+T al-top, Ctrl+Shift+B al-bottom, \
        Ctrl+Shift+H al-across, Ctrl+Shift+V al-down, Space rotate, Shift+Space rotateback, Ctrl+PageDown fit, \
        V_D fit, V_F fit, Home centre, F11 props, Q units, R_I bom, Ctrl+O open, Ctrl+S save, F4 bare, \
        Shift+F12 panel-tables, Ctrl+Shift+F3 nextfound, Ctrl+Shift+F4 prevfound";
    let on_boards = "2 d2, 3 d3, Shift+S others, Ctrl+F flip, L viewopts, Ctrl+D viewopts, O_D viewopts, ] dimless, \
        [ dimmore, Shift+C none, X_A none, S_Y onlayer, Ctrl+A all, Ctrl+H copper, F12 filter, + down, - up, \
        * down, G grid, Ctrl+G grid, Ctrl+Shift+G gridsize, E_O_S gridorigin, E_O_R resetgrid, Ctrl+W route, P_T route, Ctrl+M measure, M_M move, D_R rules, \
        T_D_R drc, T_G_A refill";
    let on_sheets = "Ctrl+W wire, P_W wire, P_P symbol, Ctrl+F findsch, Ctrl+H replace, F3 findnext, Shift+F3 findprev";
    let in_3d = "0 see-top, 9 see-turned, 8 see-iso, Ctrl+1 see-bottom, Shift+Z bodies";
    type Here<'a> = &'a dyn Fn(&Command) -> bool;
    let lists: [(&str, Here); 5] = [
        (everywhere, &board),
        (everywhere, &sheet),
        (on_boards, &board),
        (on_sheets, &sheet),
        (in_3d, &solid),
    ];
    for (list, here) in lists {
        for line in list.split(", ") {
            let (keys, id) = line.trim().split_once(' ').unwrap();
            assert_eq!(typed(&keys.replace('_', " "), here), id, "{keys}");
        }
    }
}
