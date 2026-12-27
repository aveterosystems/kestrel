//! Bringing the parts, values and connections of the schematic to the board.

use std::sync::Arc;

use ecad_check::parity::{Difference, Match, compare};
use ecad_edit::Command;
use ecad_model::{Footprint, LibraryFootprints, NetClasses};
use ecad_nets::Nets;
use ecad_parts::Libraries;
use ecad_update::{Kind as Of, Proposal};
use serde_json::json;

use crate::{
    Action, Done, Kind, Run,
    given::Given,
    names::by_name,
    own_faults::own_faults,
    words::{counted, listed},
};

/// What to bring over, and with which footprints.
#[derive(Clone)]
pub struct Updating {
    /// Takes away parts that the schematic doesn't have.
    pub removes: bool,
    pub libraries: Arc<Libraries>,
}

impl std::fmt::Debug for Updating {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.debug_struct("Updating")
            .field("removes", &self.removes)
            .finish_non_exhaustive()
    }
}

pub(crate) const KIND: Kind = Kind {
    name: "update_board",
    about: "Brings the board up to the schematic: new parts, footprints, values and connections. New parts stand to \
            the right of the board until they are placed. Parts that are on the board already keep their places.",
    takes: || {
        json!({
            "remove_extra": {
                "type": "boolean",
                "description": "Also removes parts that the schematic doesn't have. Default false.",
            },
        })
    },
    needs: &[],
    verbs: ("Updating", "Updated", "Couldn't update"),
    object: "the board from the schematic",
    needs_board: false,
    read,
};

fn read(given: &Given) -> Result<Action, String> {
    Ok(Action::UpdateBoard(Updating {
        removes: given.is_on("remove_extra", false)?,
        libraries: given.libraries.clone(),
    }))
}

pub(crate) fn run(updating: &Updating, run: &Run) -> Result<Done, String> {
    let (board, schematic) = (run.world.board(), run.schematic);
    if board.layers.is_empty() {
        return Err("The project has no board file. The user has to add one first.".into());
    }
    let differences = compare(schematic, &Nets::build(schematic), board, Match::Links);
    let footprints = updating
        .libraries
        .footprints(&board.layers, &ecad_update::new_footprints(&differences));
    let all = Proposal::list(differences, board, &footprints);
    let is_taken = |of: &Proposal| of.is_usual() || (updating.removes && of.obstacle.is_none());
    let (taken, left): (Vec<Proposal>, Vec<Proposal>) = all.into_iter().partition(is_taken);
    let mut done = match taken.is_empty() {
        true => Done::default(),
        false => Done::new([plan(&taken, &footprints, run)], String::new()),
    };
    done.said = said(&taken);
    done.left = left.iter().map(why_left).collect();
    done.left.extend(faults_of_new(&done, run)?);
    Ok(done)
}

/// What the footprints that come to the board, or take the place of others, break by themselves.
fn faults_of_new(done: &Done, run: &Run) -> Result<Vec<String>, String> {
    let Some(command) = done.commands.first() else {
        return Ok(Vec::new());
    };
    let before = run.world.board();
    let board = command.on(before).map_err(|why| why.to_string())?.board;
    let had = |part: &Footprint| {
        let mut same = before.footprints.iter().filter(|one| one.library == part.library);
        same.any(|one| one.reference() == part.reference())
    };
    let new: Vec<_> = board.footprints.iter().filter(|part| !had(part)).collect();
    let new = new.into_iter().map(|part| (part.reference(), part.clone()));
    Ok(own_faults(run.world.rules(), &board, new))
}

fn plan(taken: &[Proposal], footprints: &LibraryFootprints, run: &Run) -> Command {
    let board = run.world.board();
    let accepted: Vec<Difference> = taken.iter().map(|of| of.difference.clone()).collect();
    let mut classes = NetClasses::new(board.net_settings.clone());
    let update = ecad_update::plan(board, &accepted, footprints, &mut |net| classes.of(net));
    Command::Update(Arc::new(update))
}

fn said(taken: &[Proposal]) -> String {
    let named = |kind: Of| {
        let of_kind = taken.iter().filter(|of| of.kind == kind);
        let mut named: Vec<&str> = of_kind.map(|of| of.subject.as_str()).collect();
        named.sort_by(|a, b| by_name(a, b));
        named
    };
    let (added, removed) = (named(Of::Add), named(Of::Remove));
    let others = taken.len() - added.len() - removed.len();
    let mut said = Vec::new();
    if !added.is_empty() {
        said.push(format!("Added {}, to the right of the board.", listed(added, 12)));
    }
    if !removed.is_empty() {
        said.push(format!("Removed {}.", listed(removed, 12)));
    }
    if others > 0 {
        said.push(format!("Made {}.", counted(others, "other change")));
    }
    match said.is_empty() {
        true => "The board has nothing to take from the schematic.".to_owned(),
        false => said.join(" "),
    }
}

fn why_left(of: &Proposal) -> String {
    let why = match &of.obstacle {
        Some(why) => why,
        None => "It isn't in the schematic. It stays unless remove_extra is true.",
    };
    format!("{}: {why}", of.subject)
}
