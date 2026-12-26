//! Reading what a tool was given. What can't be used gets an answer that says what can.

use ecad_model::NetId;
use serde_json::Value;

use super::{Known, writing::listed};
use crate::design::names::by_name;

/// A list of names, which may also have been given as one name.
pub(super) fn names(given: &Value, key: &str) -> Vec<String> {
    let one = |value: &Value| value.as_str().map(|name| name.trim().to_owned());
    let all = match &given[key] {
        Value::Array(all) => all.iter().filter_map(one).collect(),
        value => one(value).into_iter().collect::<Vec<_>>(),
    };
    all.into_iter().filter(|name| !name.is_empty()).collect()
}

/// A figure above zero.
pub(super) fn figure(given: &Value, key: &str) -> Result<Option<f64>, String> {
    match &given[key] {
        Value::Null => Ok(None),
        value => value
            .as_f64()
            .filter(|figure| *figure > 0. && figure.is_finite())
            .map(Some)
            .ok_or_else(|| format!("{key} has to be a number above zero, and is {value}.")),
    }
}

impl Known {
    /// A part by its reference.
    pub(super) fn part(&self, name: &str) -> Result<usize, String> {
        let facts = &self.design.facts;
        if let Some(part) = facts.part_of.get(name) {
            return Ok(*part);
        }
        let mut near: Vec<&str> = facts.part_of.keys().map(|k| &**k).collect();
        let letters = name.trim_end_matches(|c: char| c.is_ascii_digit()).to_uppercase();
        near.retain(|n| {
            n.eq_ignore_ascii_case(name) || n.trim_end_matches(|c: char| c.is_ascii_digit()) == letters.as_str()
        });
        near.sort_by(|a, b| by_name(a, b));
        Err(match near.len() {
            0 => format!("There is no part {name}. Use find to look for it."),
            _ => format!("There is no part {name}. There are {}.", listed(near, 30)),
        })
    }

    /// A net by its short name or its whole one. Sheets can each have one of the same short name.
    pub(super) fn nets(&self, name: &str) -> Result<Vec<NetId>, String> {
        let nets = &self.design.board.nets;
        let is_whole = |net: &NetId| *nets[net.0 as usize].name == *name;
        let all = &self.design.facts.net_list;
        if let Some(net) = all.iter().find(|net| is_whole(net)) {
            return Ok(vec![*net]);
        }
        let short = |net: &&NetId| self.design.net_name(**net).eq_ignore_ascii_case(name);
        let found: Vec<NetId> = all.iter().filter(short).copied().collect();
        match found.is_empty() {
            true => Err(format!("There is no net {name}. Use find to look for it.")),
            false => Ok(found),
        }
    }

    /// The one net of a name.
    pub(super) fn net(&self, name: &str) -> Result<NetId, String> {
        match self.nets(name)?[..] {
            [net] => Ok(net),
            ref several => {
                let whole = several.iter().map(|net| self.whole_name(*net));
                Err(format!("Several nets are called {name}: {}.", listed(whole, 20)))
            }
        }
    }
}
