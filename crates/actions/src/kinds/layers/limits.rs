//! The limits of the board that go with its layers: those a board maker publishes, or stricter ones. Looser ones are for
//! the user alone, so that no error goes away because its limit did.

use ecad_edit::{MAKER_LIMITS, MAKER_LIMITS_READ, MakerLimits};
use ecad_model::{Board, Limit, Limits, Nm};
use ecad_rules::limits_in_force;
use serde_json::{Value, json};

use crate::{
    given::Given,
    words::{listed, mm},
};

/// What was asked for.
#[derive(Clone, Debug, Default)]
pub struct Wanted {
    /// The name of [`MakerLimits`].
    pub maker: Option<&'static str>,
    pub stricter: Vec<(Limit, Nm)>,
}

/// What a board gets, and what to say of it.
pub(super) struct Chosen {
    pub limits: Limits,
    pub said: String,
    pub left: Vec<String>,
}

pub(super) fn takes() -> [(&'static str, Value); 2] {
    let maker = json!({ "enum": names(), "description": "Whose limits. By default the stackup's maker" });
    let stricter = json!({ "type": "object", "description": "Stricter ones, such as clearance or hole_to_copper" });
    [("maker", maker), ("limits_mm", stricter)]
}

fn names() -> Vec<&'static str> {
    let mut names = Vec::new();
    for one in &MAKER_LIMITS {
        if !names.contains(&one.name) {
            names.push(one.name);
        }
    }
    names
}

/// Such as "hole_to_copper".
fn key(limit: Limit) -> String {
    limit.title().to_lowercase().replace(' ', "_")
}

pub(super) fn read(given: &Given) -> Result<Wanted, String> {
    let maker = match &given.given["maker"] {
        Value::Null => None,
        name => {
            let known = names().into_iter().find(|one| name.as_str() == Some(one));
            Some(known.ok_or_else(|| format!("maker can be: {}.", names().join(", ")))?)
        }
    };
    let mut stricter = Vec::new();
    for (name, length) in given.given["limits_mm"].as_object().into_iter().flatten() {
        let limit = Limit::ALL.into_iter().find(|limit| key(*limit) == *name);
        let limit = limit.ok_or_else(|| format!("limits_mm can have: {}.", Limit::ALL.map(key).join(", ")))?;
        let length = length.as_f64().filter(|length| (0.0..=10.0).contains(length));
        let length = length.ok_or_else(|| format!("{name} has to be 0 to 10 mm."))?;
        stricter.push((limit, ecad_model::mm(length)));
    }
    Ok(Wanted { maker, stricter })
}

impl Wanted {
    pub(super) fn is_empty(&self) -> bool {
        self.maker.is_none() && self.stricter.is_empty()
    }

    /// The limits for a board whose copper `suited` are for. `stackup` is who makes its stackup, whose limits it gets
    /// where nobody has chosen any yet.
    pub(super) fn on(
        &self,
        board: &Board,
        suited: &[&'static MakerLimits],
        stackup: Option<&str>,
    ) -> Result<Option<Chosen>, String> {
        let maker = match self.maker {
            Some(name) => Some(named(name, suited)?),
            None if is_unchosen(board) => suited.iter().find(|one| Some(one.maker) == stackup).copied(),
            None => None,
        };
        let mut limits = maker.map_or_else(|| (*board.limits).clone(), |maker| board.limits.with(&maker.limits()));
        let base = limits_in_force(&limits);
        for &(limit, length) in &self.stricter {
            let least = limit.of(&base).unwrap_or(0);
            if length < least {
                let whose = maker.map_or("The board's", |maker| maker.name);
                return Err(format!(
                    "{whose} limit is {} for {}. Only the user can go below it, in Board setup under Board limits.",
                    mm(least),
                    limit.title().to_lowercase()
                ));
            }
            limit.set(&mut limits, Some(length));
        }
        if limits == *board.limits {
            return Ok(None);
        }
        let mut said = whose(maker, &limits);
        let looser = looser(board, &limits);
        if !looser.is_empty() {
            said += &format!(" Less than before: {}.", listed(looser, 8));
        }
        let left = maker.into_iter().flat_map(|maker| {
            let source = format!("Source: {}, read {MAKER_LIMITS_READ}", maker.pages.join(", "));
            [maker.note.to_owned(), source]
                .into_iter()
                .filter(|line| !line.is_empty())
        });
        let left = left.collect();
        Ok(Some(Chosen { limits, said, left }))
    }
}

fn named(name: &str, suited: &[&'static MakerLimits]) -> Result<&'static MakerLimits, String> {
    let found = suited.iter().find(|one| one.name == name).copied();
    found.ok_or_else(|| {
        let others = listed(suited.iter().map(|one| one.name), 8);
        format!("{name} gives no limits for these layers and copper. There are: {others}.")
    })
}

/// Whether nobody has set limits of their own: they are KiCad's, or just as a maker publishes them.
fn is_unchosen(board: &Board) -> bool {
    let is_kicads = limits_in_force(&board.limits) == limits_in_force(&board.limits.with(&Limits::default()));
    is_kicads || MakerLimits::on(board).is_some_and(|(_, others)| others.is_empty())
}

/// Such as "Limits of JLCPCB, usual service: clearance 0.1 mm, hole 0.2 mm."
fn whose(maker: Option<&MakerLimits>, limits: &Limits) -> String {
    let all = Limit::ALL.into_iter().filter_map(|limit| {
        let length = limit.of(limits)?;
        Some(format!("{} {}", limit.title().to_lowercase(), mm(length)))
    });
    let head = maker.map_or("Limits".to_owned(), |maker| {
        format!("Limits of {}, usual service", maker.name)
    });
    format!("{head}: {}.", listed(all, 8))
}

/// What the user has set, or taken from a maker, that is less now.
fn looser(board: &Board, limits: &Limits) -> Vec<String> {
    let now = limits_in_force(limits);
    let less = Limit::ALL.into_iter().filter_map(|limit| {
        let was = limit.of(&board.limits)?;
        let is = limit.of(&now)?;
        (is < was).then(|| format!("{} was {}", limit.title().to_lowercase(), mm(was)))
    });
    less.collect()
}
