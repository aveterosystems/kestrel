//! Pictures.

use std::sync::Arc;

use base64::{Engine, prelude::BASE64_STANDARD};
use ecad_model::Picture;

use super::reader::Reader;
use crate::Node;
use crate::values::point;

/// Until this version KiCad wrote a scale as if every picture had 300 pixels for an inch.
pub(crate) const LAST_AT_300: u32 = 20230121;

impl<'a> Reader<'a> {
    pub fn picture(&mut self, node: Node<'a>) -> Option<Picture> {
        let at = node.get("at").and_then(point);
        let lines = node.get("data").into_iter().flat_map(Node::args);
        // Newer files have each line in quotes.
        let data: Vec<u8> = lines.flat_map(|line| line.text().into_owned().into_bytes()).collect();
        let file = BASE64_STANDARD.decode(data).ok().and_then(ecad_picture::read);
        let (Some(at), Some(file)) = (at, file) else {
            self.notes.problem("a picture that can't be read", node);
            return None;
        };
        let written = node.get("scale").and_then(|s| s.arg(0)?.number());
        let scale = written.filter(|s| s.is_normal()).unwrap_or(1.0).abs();
        Some(Picture {
            at,
            scale: match self.version <= LAST_AT_300 {
                true => scale * f64::from(file.dots_per_inch) / 300.0,
                false => scale,
            },
            file: Arc::new(file),
            src: Some(node.id()),
        })
    }
}
