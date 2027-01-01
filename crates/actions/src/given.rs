//! Reading what an action was given by name. What can't be used gets an answer that says what can.

use std::{ops::RangeInclusive, sync::Arc};

use ecad_edit::outline::{Bend, Drawing};
use ecad_model::{Board, DesignSettings, LayerId, NetId, Nm, Point, Schematic, mm};
use ecad_parts::Libraries;
use serde_json::Value;

use crate::{Kind, names, words::listed};

/// What the assistant gave, and the design it means.
pub(crate) struct Given<'a> {
    pub board: &'a Board,
    pub schematic: &'a Schematic,
    pub libraries: &'a Arc<Libraries>,
    pub settings: &'a DesignSettings,
    pub given: &'a Value,
}

impl Given<'_> {
    /// Refuses what the action doesn't take, as leaving it out unsaid would do something else than was asked.
    pub fn check(&self, kind: &Kind) -> Result<(), String> {
        let takes = (kind.takes)();
        let mut known: Vec<&String> = takes.as_object().into_iter().flat_map(|all| all.keys()).collect();
        known.sort();
        let given = self.given.as_object();
        if let Some(name) = given
            .into_iter()
            .flat_map(|all| all.keys())
            .find(|name| !known.contains(name))
        {
            let takes = match known.is_empty() {
                true => "takes nothing".to_owned(),
                false => format!("takes {}", listed(known, 20)),
            };
            return Err(format!("{} has no {name}. It {takes}.", kind.name));
        }
        match kind.needs.iter().find(|need| self.given[**need].is_null()) {
            Some(need) => Err(format!("{} needs {need}.", kind.name)),
            None => Ok(()),
        }
    }

    /// A list of names, which may also have been given as one name.
    pub fn names(&self, key: &str) -> Result<Vec<&str>, String> {
        let text = |value| Value::as_str(value).ok_or_else(|| format!("{key} has to be a list of names."));
        match &self.given[key] {
            Value::Null => Ok(Vec::new()),
            Value::Array(all) => all.iter().map(text).collect(),
            one => Ok(vec![text(one)?]),
        }
    }

    pub fn nets(&self, key: &str) -> Result<Vec<NetId>, String> {
        let mut nets = Vec::new();
        for name in self.names(key)? {
            nets.extend(names::nets(self.board, name)?);
        }
        Ok(nets)
    }

    /// The one net of a name, if one was given.
    pub fn net(&self, key: &str) -> Result<Option<NetId>, String> {
        let name = self.names(key)?.first().copied();
        name.map(|name| names::net(self.board, name)).transpose()
    }

    pub fn layers(&self, key: &str) -> Result<Vec<LayerId>, String> {
        let names = self.names(key)?;
        names.into_iter().map(|name| names::copper(self.board, name)).collect()
    }

    /// A length in millimetres.
    pub fn length(&self, key: &str, usual: Nm, bounds: RangeInclusive<f64>) -> Result<Nm, String> {
        match &self.given[key] {
            Value::Null => Ok(usual),
            _ => self.number(key, 0.0, bounds).map(mm),
        }
    }

    pub fn number(&self, key: &str, usual: f64, bounds: RangeInclusive<f64>) -> Result<f64, String> {
        match &self.given[key] {
            Value::Null => Ok(usual),
            value => match value.as_f64().filter(|figure| bounds.contains(figure)) {
                Some(figure) => Ok(figure),
                None => Err(format!(
                    "{key} has to be a number from {} to {}, and is {value}.",
                    bounds.start(),
                    bounds.end()
                )),
            },
        }
    }

    /// The corners of a closed outline, as pairs of millimetres.
    pub fn corners(&self, key: &str) -> Result<Option<Vec<Point>>, String> {
        match &self.given[key] {
            Value::Null => Ok(None),
            value => corners(key, value).map(Some),
        }
    }

    /// Places as pairs of millimetres.
    pub fn places(&self, key: &str) -> Result<Vec<Point>, String> {
        let all: Option<Vec<Point>> = self.given[key]
            .as_array()
            .and_then(|all| all.iter().map(place).collect());
        all.filter(|all| !all.is_empty())
            .ok_or_else(|| format!("{key} takes places as [x, y] in mm, such as [[1, 2], [3, 2]]."))
    }

    /// Several closed outlines.
    pub fn outlines(&self, key: &str) -> Result<Vec<Vec<Point>>, String> {
        match &self.given[key] {
            Value::Null => Ok(Vec::new()),
            Value::Array(all) => all.iter().map(|one| corners(key, one)).collect(),
            _ => Err(format!("{key} has to be a list of outlines, each a list of corners.")),
        }
    }

    pub fn is_on(&self, key: &str, usual: bool) -> Result<bool, String> {
        match &self.given[key] {
            Value::Null => Ok(usual),
            Value::Bool(is_on) => Ok(*is_on),
            value => Err(format!("{key} has to be true or false, and is {value}.")),
        }
    }
}

/// Corners such as `[[1, 2], [3, 2], [3, 4]]`, in order round an outline that doesn't cross itself.
fn corners(key: &str, given: &Value) -> Result<Vec<Point>, String> {
    let all: Option<Vec<Point>> = given.as_array().and_then(|all| all.iter().map(place).collect());
    let all = all.ok_or_else(|| format!("{key} takes corners as [x, y] in mm, such as [[1, 2], [3, 2], [3, 4]]."))?;
    let mut places = all.into_iter();
    let start = places.next().ok_or_else(|| format!("{key} has no corners."))?;
    let mut drawing = Drawing::new(start, Bend::Free);
    places.for_each(|at| drawing.add(at));
    drawing.ring().map_err(|why| format!("{key}: {why}"))
}

fn place(value: &Value) -> Option<Point> {
    match &value.as_array()?[..] {
        [x, y] => Some(Point::mm(figure(x)?, figure(y)?)),
        _ => None,
    }
}

fn figure(value: &Value) -> Option<f64> {
    value.as_f64().filter(|figure| figure.abs() < 2000.)
}
