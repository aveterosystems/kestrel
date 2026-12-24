//! 3D models that a board carries inside itself.

use std::{collections::HashMap, io::Read, sync::Arc};

use base64::{Engine, prelude::BASE64_STANDARD};

use crate::LoadedBoard;

/// No model is anywhere near this large, but a damaged one could claim to be.
const LARGEST: u64 = 1 << 30;

impl LoadedBoard {
    /// Every model inside the file by name, unpacked. What is damaged is left out. Slow with many models.
    pub fn models(&self) -> HashMap<Arc<str>, Arc<[u8]>> {
        let files = self.tree.root();
        let files = files.all("embedded_files").flat_map(|n| n.all("file"));
        let one = |n: crate::tree::Node| {
            if n.get("type")?.arg(0)?.raw() != b"model" {
                return None;
            }
            // Each line of it is a word of its own, and the first and last have a bar.
            let lines = n.get("data")?.args().flat_map(|l| l.raw());
            let data: Vec<u8> = lines.copied().filter(|c| *c != b'|').collect();
            let packed = BASE64_STANDARD.decode(data).ok()?;
            let mut out = vec![];
            let unpacked = ruzstd::decoding::StreamingDecoder::new(&packed[..]).ok()?;
            unpacked.take(LARGEST).read_to_end(&mut out).ok()?;
            Some((n.get("name")?.arg(0)?.text().into(), out.into()))
        };
        files.filter_map(one).collect()
    }
}
