//! Arranging a sheet that is drawn already, or some of its parts. Only places change: nets keep their names, and
//! everything that somebody put on the sheet is there afterwards.
//!
//! The assistant asks for it with `draw_circuit`, as its list of tools has to stay short.

use std::{
    collections::BTreeSet,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use ecad_arrange::{Error, Progress, rearrange};
use ecad_model::{Schematic, Symbol};

use crate::{
    Done, Run,
    words::{counted, listed},
};

/// What to arrange.
#[derive(Clone, Debug)]
pub struct Arranging {
    /// Its place among the sheets of the schematic.
    pub sheet: u32,
    /// The uuids of the symbols to arrange, or none for the whole sheet.
    pub only: Vec<Arc<str>>,
}

impl Arranging {
    pub(crate) fn doing(&self) -> &'static str {
        match self.only.is_empty() {
            true => "Arranging the sheet",
            false => "Arranging the selected parts",
        }
    }
}

pub(crate) fn run(what: &Arranging, run: &Run) -> Result<Done, String> {
    // It may begin again when a first drawing has no room, which is no way back to whoever waits.
    let furthest = AtomicUsize::new(0);
    let shown = run.watch;
    let tell = |progress: Progress| {
        let now = progress.done * 100 / progress.of.max(1);
        if furthest.fetch_max(now, Ordering::Relaxed) < now {
            shown.tell(format!("{now} %"));
        }
    };
    let watch = ecad_arrange::Watch {
        stop: run.watch.stop,
        progress: Some(&tell),
    };
    let drawing = rearrange(run.schematic, what.sheet, &what.only, watch).map_err(|why| match why {
        Error::Stopped => "Stopped. Nothing was arranged.".to_owned(),
        why => why.to_string(),
    })?;
    let said = said(what, run.schematic, &drawing.schematic);
    Ok(Done::on_sheets(drawing.commands, said))
}

/// Such as "Arranged 12 parts. R5 is locked and stayed."
fn said(what: &Arranging, before: &Schematic, after: &Schematic) -> String {
    let [was, now] = [before, after].map(|schematic| &schematic.sheets[what.sheet as usize]);
    let is_part = |symbol: &&Symbol| symbol.instances.iter().any(|one| !one.reference.starts_with('#'));
    let is_locked = |symbol: &&Symbol| symbol.src.is_some_and(|src| was.locked.contains(&src));
    let name = |symbol: &Symbol| symbol.instances.first().map(|one| one.reference.to_string());
    let moved = now.symbols.iter().filter(is_part).filter(|symbol| {
        let old = was.symbols.iter().find(|old| old.uuid == symbol.uuid);
        old.is_some_and(|old| (old.place, old.mirror) != (symbol.place, symbol.mirror))
    });
    let moved: BTreeSet<String> = moved.filter_map(name).collect();
    let wanted = was
        .symbols
        .iter()
        .filter(|symbol| what.only.is_empty() || what.only.contains(&symbol.uuid));
    let locked: BTreeSet<String> = wanted.filter(is_part).filter(is_locked).filter_map(name).collect();
    let stayed = match locked.len() {
        0 => String::new(),
        1 => format!(" {} is locked and stayed.", listed(&locked, 1)),
        many => format!(" {many} locked parts stayed."),
    };
    match moved.len() {
        0 => format!("Everything stands where it would go.{stayed}"),
        many => format!("Arranged {}.{stayed}", counted(many, "part")),
    }
}
