//! What the files are called.

use ecad_model::Layer;

/// A layer's name as part of a file name, such as `F_Silkscreen`. It is the same whatever the user
/// calls the layer, so board makers know it.
pub(super) fn layer(layer: &Layer) -> String {
    let (start, rest) = layer.name.split_once('.').unwrap_or((&layer.name, ""));
    match (start, rest) {
        (side, "SilkS") => format!("{side}_Silkscreen"),
        (side, "CrtYd") => format!("{side}_Courtyard"),
        (side, "Adhes") => format!("{side}_Adhesive"),
        ("Dwgs", _) => "User_Drawings".to_owned(),
        ("Cmts", _) => "User_Comments".to_owned(),
        ("Eco1", _) => "User_Eco1".to_owned(),
        ("Eco2", _) => "User_Eco2".to_owned(),
        _ => safe(&layer.name.replace('.', "_")),
    }
}

/// A name every file system can hold.
pub(super) fn safe(name: &str) -> String {
    let allowed = |c: char| !c.is_control() && !r#"/\:*?"<>|"#.contains(c);
    let name: String = name.chars().map(|c| if allowed(c) { c } else { '_' }).collect();
    let name = name.trim_matches([' ', '.']);
    let short: String = name.chars().take(100).collect();
    if short.is_empty() { "board".to_owned() } else { short }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_never_leave_the_folder() {
        for (name, safe_name) in [
            ("../../etc/x", "_.._etc_x"),
            ("..", "board"),
            ("Амп 2", "Амп 2"),
            ("a\nb", "a_b"),
        ] {
            assert_eq!(safe(name), safe_name);
        }
    }
}
