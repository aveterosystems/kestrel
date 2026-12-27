//! How a key is written: in our own lists, on screen, and for the system's menus.

use gpui::Keystroke;

const MAC: bool = cfg!(target_os = "macos");

/// On a Mac these go with Command, as every Mac app has them. The rest keep Control, so they
/// cannot hide a system shortcut such as Command W.
const COMMAND_KEYS: [&str; 12] = ["F", "K", "Z", "A", "Y", "X", "C", "V", "S", "O", "Q", "P"];

/// The name of a key as shortcuts are written here, such as `Ctrl+Shift+L`, or `None` for a
/// modifier on its own.
pub(crate) fn chord(keystroke: &Keystroke) -> Option<String> {
    let m = &keystroke.modifiers;
    let key = match keystroke.key.as_str() {
        "" | "shift" | "control" | "alt" | "platform" | "function" | "cmd" | "fn" => return None,
        "space" | " " => "Space".into(),
        "pageup" => "PageUp".into(),
        "pagedown" => "PageDown".into(),
        keystroke if keystroke.chars().count() == 1 => keystroke.to_uppercase(),
        keystroke => {
            let mut c = keystroke.chars();
            c.next()
                .map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
        }
    };
    let long = key.chars().count() > 1;
    let letter = key.chars().all(char::is_alphabetic);
    let mut s = String::new();
    // With Control held as well it is the system's, such as the one for full screen.
    if m.platform && MAC && (m.control || !COMMAND_KEYS.contains(&key.as_str())) {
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
pub(crate) fn show(keys: &str) -> String {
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

pub(crate) fn split(k: &str) -> (Vec<&str>, &str) {
    // The last character may itself be a plus.
    let at = k[..k.len().saturating_sub(1)].rfind('+').map_or(0, |i| i + 1);
    (k[..at].split('+').filter(|m| !m.is_empty()).collect(), &k[at..])
}

/// The same shortcut in GPUI's spelling.
pub(crate) fn stroke(k: &str) -> String {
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
