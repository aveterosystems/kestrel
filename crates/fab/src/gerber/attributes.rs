//! What the files say about themselves, in the words of the Gerber X2 standard.

use std::time::{SystemTime, UNIX_EPOCH};

use ecad_model::{Board, LayerId, LayerKind, Point, Side};

use crate::options::Options;

/// A free text as one field of an attribute.
pub(crate) fn field(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c as u32 {
            // The characters that mean something in the file, and those it cannot hold.
            code @ (0..0x20 | 0x7f..=0xffff) => out.push_str(&format!("\\u{code:04X}")),
            code @ (0x25 | 0x2a | 0x2c | 0x5c) => out.push_str(&format!("\\u{code:04X}")),
            code @ 0x10000.. => out.push_str(&format!("\\U{code:08X}")),
            _ => out.push(c),
        }
    }
    out
}

/// The file attributes every file starts with. `positive` is `None` where it means nothing.
pub(crate) fn of_file(board: &Board, options: &Options, function: &str, positive: Option<bool>) -> Vec<String> {
    let program = &options.program;
    let made_by = [&program.vendor, &program.name, &program.version].map(|f| field(f));
    let mut out = vec![
        format!("TF.GenerationSoftware,{}", made_by.join(",")),
        format!("TF.CreationDate,{}", time(options.created)),
        format!("TF.ProjectId,{}", project(board, options).map(|f| field(&f)).join(",")),
        format!("TF.SameCoordinates,{}", coordinates(options.origin)),
        format!("TF.FileFunction,{function}"),
    ];
    if let Some(positive) = positive {
        out.push(format!(
            "TF.FilePolarity,{}",
            if positive { "Positive" } else { "Negative" }
        ));
    }
    out
}

/// Name, identity and revision of the project.
pub(crate) fn project(board: &Board, options: &Options) -> [String; 3] {
    let revision = &*board.title.revision;
    let revision = if revision.is_empty() { "rev?" } else { revision };
    [options.name.clone(), identity(&options.name), revision.to_owned()]
}

/// The same for all files whose coordinates have the same origin.
fn coordinates(origin: Point) -> String {
    if origin == Point::ZERO {
        "Original".to_owned()
    } else {
        format!("PX{:x}PY{:x}", origin.x as i32, origin.y as i32)
    }
}

/// A UUID made from the project's name, so it stays the same from one set of files to the next.
fn identity(name: &str) -> String {
    let mut bytes = [0u8; 16];
    for (i, byte) in name.bytes().enumerate() {
        let to = &mut bytes[i % 16];
        *to = to.rotate_left(3) ^ byte;
    }
    // The places that hold the version and the variant.
    bytes[6] = bytes[6] & 0x0f | 0x40;
    bytes[8] = bytes[8] & 0x3f | 0x80;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    [&hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..]].join("-")
}

/// What a layer is for, and whether its image is where the material is.
pub(crate) fn of_layer(board: &Board, id: LayerId) -> (String, Option<bool>) {
    let Some(layer) = board.layers.get(id.0 as usize) else {
        return (String::new(), None);
    };
    let side = match layer.side {
        Side::Top => "Top",
        Side::Inner => "Inr",
        Side::Bottom => "Bot",
    };
    let function = match layer.kind {
        LayerKind::Copper(_) => {
            let number = board.copper().take_while(|&l| l != id).count() + 1;
            format!("Copper,L{number},{side}")
        }
        LayerKind::Mask => format!("Soldermask,{side}"),
        LayerKind::Paste => format!("Paste,{side}"),
        LayerKind::Silk => format!("Legend,{side}"),
        LayerKind::Adhesive => format!("Glue,{side}"),
        LayerKind::Fab => format!("AssemblyDrawing,{side}"),
        LayerKind::Edge => "Profile,NP".to_owned(),
        LayerKind::Courtyard | LayerKind::Margin => format!("Other,{}", field(&layer.name)),
        LayerKind::User => format!("OtherDrawing,{}", field(&layer.name)),
    };
    let positive = match layer.kind {
        LayerKind::Mask => Some(false),
        LayerKind::Copper(_) | LayerKind::Paste | LayerKind::Silk | LayerKind::Adhesive => Some(true),
        _ => None,
    };
    (function, positive)
}

/// A time as ISO 8601 writes it, in UTC.
pub(crate) fn time(at: SystemTime) -> String {
    let seconds = at.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (days, rest) = (seconds / 86_400, seconds % 86_400);
    // Counting years from March puts the leap day last, in years of 400-year eras.
    let days = days + 719_468;
    let (era, day) = (days / 146_097, days % 146_097);
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let date = day - (153 * month + 2) / 5 + 1;
    let (month, next) = if month < 10 { (month + 3, 0) } else { (month - 9, 1) };
    let year = year + era * 400 + next;
    let (hour, minute, second) = (rest / 3600, rest / 60 % 60, rest % 60);
    format!("{year:04}-{month:02}-{date:02}T{hour:02}:{minute:02}:{second:02}+00:00")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn times_match_the_calendar() {
        // From `date -u -r`.
        for (seconds, text) in [
            (0, "1970-01-01T00:00:00+00:00"),
            (951_782_400, "2000-02-29T00:00:00+00:00"),
            (1_735_689_599, "2024-12-31T23:59:59+00:00"),
            (4_107_542_400, "2100-03-01T00:00:00+00:00"),
        ] {
            assert_eq!(time(UNIX_EPOCH + Duration::from_secs(seconds)), text);
        }
    }

    #[test]
    fn fields_hold_any_text() {
        assert_eq!(field("5%, *Ω\\😀"), "5\\u0025\\u002C \\u002A\\u03A9\\u005C\\U0001F600");
    }

    #[test]
    fn an_identity_is_a_version_4_uuid() {
        assert_eq!(identity("board"), "626f6172-6400-4000-8000-000000000000");
        assert_ne!(identity("controller-board-a"), identity("controller-board-b"));
    }
}
