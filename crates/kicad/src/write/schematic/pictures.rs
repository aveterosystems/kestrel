//! Pictures.

use base64::{Engine, prelude::BASE64_STANDARD};
use ecad_model::{Picture, PictureFile};

use super::super::fragment::Fragment;
use super::super::points::at;
use super::UNSAVED;
use super::looks::put;
use super::words::Words;
use crate::schematic::LAST_AT_300;
use crate::{Error, Node, number};

/// How many letters KiCad puts in a line.
const LINE: usize = 76;

/// The file as text. Each line of it is in quotes, which older versions read too.
fn data(file: &PictureFile) -> String {
    let all = BASE64_STANDARD.encode(&file.bytes);
    let lines = all.as_bytes().chunks(LINE);
    let lines = lines.map(|line| format!(" \"{}\"", String::from_utf8_lossy(line)));
    format!("(data{})", lines.collect::<String>())
}

impl Words {
    /// `None` for a scale of 1, which files leave out.
    fn scale(self, picture: &Picture) -> Option<String> {
        let scale = match self.version <= LAST_AT_300 {
            true => picture.scale * 300.0 / f64::from(picture.file.dots_per_inch),
            false => picture.scale,
        };
        let scale = number(scale);
        (scale != "1").then(|| format!("(scale {scale})"))
    }

    pub fn picture(self, picture: &Picture, uuid: &str) -> String {
        let scale = self.scale(picture).map(|scale| format!(" {scale}")).unwrap_or_default();
        let (place, data) = (at("at", picture.at), data(&picture.file));
        format!("(image {place}{scale} {} {data})", self.uuid(uuid))
    }

    pub fn change_picture(self, f: &mut Fragment, node: Node, old: &Picture, new: &Picture) -> Result<(), Error> {
        f.point(node.get("at").ok_or(UNSAVED)?, new.at)?;
        if self.scale(old) != self.scale(new) {
            put(f, node, "scale", &["at"], self.scale(new).as_deref())?;
        }
        if old.file != new.file {
            put(f, node, "data", &["uuid"], Some(&data(&new.file)))?;
        }
        Ok(())
    }
}
