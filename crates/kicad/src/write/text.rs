//! Texts: what they say, where they are and how they are drawn.

use ecad_model::*;

use super::fragment::Fragment;
use super::part::Moved;
use super::points::pts;
use super::{UNSAVED, Writer};
use crate::{Error, Node, number, quote};

impl Writer<'_> {
    /// `moved` is for a text in a part.
    pub fn text(
        &self,
        f: &mut Fragment,
        node: Node,
        old: &Text,
        new: &Text,
        moved: Option<&Moved>,
    ) -> Result<(), Error> {
        let at = node.get("at");
        if old.at != new.at {
            f.point(at.ok_or(UNSAVED)?, new.at)?;
        }
        if old.angle != new.angle {
            let free = moved.is_none() || new.src.is_some_and(|n| self.new.free_texts.contains(&n));
            // KiCad keeps the angle of a readable text from 0 to 180 and turns it round when it draws it.
            let angle = if free { new.angle } else { new.angle.rem_euclid(180.0) };
            f.angle(at.ok_or(UNSAVED)?, angle)?;
        }
        self.names.relayer(f, node, old.layer, new.layer)?;
        self.words(f, node, old, new, moved)
    }

    /// Everything about a text but its place: what it says and how it is drawn.
    pub fn words(
        &self,
        f: &mut Fragment,
        node: Node,
        old: &Text,
        new: &Text,
        moved: Option<&Moved>,
    ) -> Result<(), Error> {
        let known = Text {
            text: new.text.clone(),
            at: new.at,
            angle: new.angle,
            layer: new.layer,
            outlines: new.outlines.clone(),
            visible: new.visible,
            style: TextStyle {
                h: new.style.h,
                v: new.style.v,
                mirrored: new.style.mirrored,
                size: new.style.size,
                thickness: new.style.thickness,
                bold: new.style.bold,
                italic: new.style.italic,
                ..old.style.clone()
            },
            src: new.src,
            ..old.clone()
        };
        if known != *new {
            return Err(UNSAVED);
        }
        if old.text != new.text {
            // A property starts with its name and a text of a part with what it is for.
            let skipped = matches!(node.head(), b"property" | b"fp_text") as usize;
            let mut words = node.args().filter(|w| !w.is_list() && w.raw() != b"locked");
            f.replace(words.nth(skipped).ok_or(UNSAVED)?, &quote(&new.text))?;
        }
        if old.visible != new.visible {
            self.show(f, node, new.visible)?;
        }
        change_size(f, node, &old.style, &new.style)?;
        change_justify(f, node, &old.style, &new.style)?;
        change_font(f, node, &old.style, &new.style)?;
        change_outlines(f, node, old, new, moved)
    }

    /// Since KiCad 8 fields say it themselves, and before that their effects did.
    fn show(&self, f: &mut Fragment, node: Node, visible: bool) -> Result<(), Error> {
        let places = [Some(node), node.get("effects")].into_iter().flatten();
        for word in places.flat_map(Node::args).filter(|word| word.word() == b"hide") {
            f.remove(word)?;
        }
        if visible {
            return Ok(());
        }
        if node.head() == b"property" {
            return f.insert(node, &["at", "unlocked", "layer"], "(hide yes)");
        }
        let effects = node.get("effects").ok_or(UNSAVED)?;
        f.insert(effects, &["font", "justify"], self.names.flag_text("hide").as_str())
    }
}

/// The size of the letters and the width of their strokes.
fn change_size(f: &mut Fragment, node: Node, old: &TextStyle, new: &TextStyle) -> Result<(), Error> {
    if (old.size, old.thickness) == (new.size, new.thickness) {
        return Ok(());
    }
    let font = node.get("effects").and_then(|e| e.get("font")).ok_or(UNSAVED)?;
    if old.size != new.size {
        // Files give the height first.
        let size = font.get("size").ok_or(UNSAVED)?;
        f.length(size, 0, new.size.1)?;
        f.length(size, 1, new.size.0)?;
    }
    match (font.get("thickness"), new.thickness) {
        _ if old.thickness == new.thickness => Ok(()),
        (Some(list), None) => f.remove(list),
        (_, Some(width)) => f.setting(font, "thickness", &["face", "size"], width),
        (None, None) => Ok(()),
    }
}

/// How a text is aligned and mirrored, as a list. `None` when it is as usual.
pub(super) fn justify(style: &TextStyle) -> Option<String> {
    let h = match style.h {
        HAlign::Left => " left",
        HAlign::Centre => "",
        HAlign::Right => " right",
    };
    let v = match style.v {
        VAlign::Top => " top",
        VAlign::Middle => "",
        VAlign::Bottom => " bottom",
    };
    let words = format!("{h}{v}{}", if style.mirrored { " mirror" } else { "" });
    (!words.is_empty()).then(|| format!("(justify{words})"))
}

fn change_justify(f: &mut Fragment, node: Node, old: &TextStyle, new: &TextStyle) -> Result<(), Error> {
    if (old.h, old.v, old.mirrored) == (new.h, new.v, new.mirrored) {
        return Ok(());
    }
    let effects = node.get("effects");
    match (effects, effects.and_then(|e| e.get("justify")), justify(new)) {
        (_, Some(list), Some(text)) => f.replace(list, &text),
        (_, Some(list), None) => f.remove(list),
        (Some(effects), None, Some(text)) => f.insert(effects, &["font"], &text),
        (None, _, Some(text)) => f.insert(node, &["layer", "uuid", "tstamp"], &format!("(effects {text})")),
        _ => Ok(()),
    }
}

/// Bold and italic, each changed where it stands so the rest of the font stays.
fn change_font(f: &mut Fragment, node: Node, old: &TextStyle, new: &TextStyle) -> Result<(), Error> {
    let font = || node.get("effects").and_then(|e| e.get("font")).ok_or(UNSAVED);
    for (name, was, is) in [("bold", old.bold, new.bold), ("italic", old.italic, new.italic)] {
        if was == is {
            continue;
        }
        let font = font()?;
        // Older files say it with a bare word, newer ones with a list.
        for found in font.args().filter(|n| n.word() == name.as_bytes()) {
            f.remove(found)?;
        }
        if is {
            f.insert(font, &["face", "size", "thickness", "bold"], &format!("({name} yes)"))?;
        }
    }
    Ok(())
}

/// The outlines KiCad worked out for letters. A file has them where they are on the board, also in a part.
fn change_outlines(f: &mut Fragment, node: Node, old: &Text, new: &Text, moved: Option<&Moved>) -> Result<(), Error> {
    let Some(list) = node.get("render_cache") else {
        return Ok(());
    };
    let still = moved.is_none_or(|m| m.motion.is_none());
    if still && old.outlines == new.outlines && old.angle == new.angle {
        return Ok(());
    }
    // KiCad works them out again when they are missing.
    let Some(glyphs) = &new.outlines else {
        return f.remove(list);
    };
    let words = list.arg(0).map(|w| String::from_utf8_lossy(w.raw()).into_owned());
    f.replace(
        list,
        &outlines(&words.unwrap_or_default(), new.angle, glyphs, moved.map(|m| &m.place)),
    )
}

pub(super) fn outlines(words: &str, angle: f64, glyphs: &[Polygon], place: Option<&Placement>) -> String {
    let on_board = |p: &Point| place.map_or(*p, |place| place.apply(*p));
    let ring = |ring: &Vec<Point>| pts(&ring.iter().map(on_board).collect::<Vec<_>>());
    let glyph = |glyph: &Polygon| format!(" (polygon {})", glyph.iter().map(ring).collect::<Vec<_>>().join(" "));
    let glyphs: String = glyphs.iter().map(glyph).collect();
    format!("(render_cache {words} {}{glyphs})", number(angle))
}
