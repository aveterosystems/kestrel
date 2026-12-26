//! The fields of symbols, labels and child sheets.

use std::sync::Arc;

use ecad_model::*;

use super::super::fragment::Fragment;
use super::UNSAVED;
use super::looks::put;
use super::words::Words;
use crate::schematic::words_of;
use crate::{Error, Node, length, number, quote};

/// A field as files have it: turned with its symbol.
fn stored(field: &SchProperty, symbol: Option<&Symbol>) -> SchText {
    let mut text = field.text.clone();
    if let Some(symbol) = symbol {
        let look = symbol.field_in_symbol((text.angle, text.style.h, text.style.v));
        (text.angle, text.style.h, text.style.v) = look;
    }
    text
}

impl Words {
    /// `number` is the place of the field, which older files say.
    pub fn field(self, field: &SchProperty, symbol: Option<&Symbol>, number_in_list: usize) -> String {
        let text = stored(field, symbol);
        let hidden = !text.visible;
        let id = if self.version < 20220929 {
            format!(" (id {number_in_list})")
        } else {
            String::new()
        };
        let place = format!(
            "(at {} {} {})",
            length(text.at.x),
            length(text.at.y),
            number(text.angle)
        );
        let hide = if hidden && self.hides_in_field() {
            " (hide yes)"
        } else {
            ""
        };
        let usual = self.flag("show_name", false) + &self.flag("do_not_autoplace", false);
        let effects = self.effects(&text.style, hidden && !self.hides_in_field());
        let (name, value) = (quote(&field.name), quote(&self.value(&text.text)));
        format!("(property {name} {value}{id} {place}{usual}{hide} {effects})")
    }

    fn change_field(
        self,
        f: &mut Fragment,
        node: Node,
        (old, new): (&SchProperty, &SchProperty),
        (before, after): (Option<&Symbol>, Option<&Symbol>),
    ) -> Result<(), Error> {
        let (was, is) = (stored(old, before), stored(new, after));
        let mut said = words_of(node);
        let (name, value) = (said.next().ok_or(UNSAVED)?, said.next().ok_or(UNSAVED)?);
        if old.name != new.name {
            f.replace(name, &quote(&new.name))?;
        }
        if was.text != is.text {
            f.replace(value, &quote(&self.value(&is.text)))?;
        }
        match node.get("at") {
            Some(at) => {
                f.point(at, is.at)?;
                if (was.angle, was.style.h, was.style.v) != (is.angle, is.style.h, is.style.v) {
                    f.angle(at, is.angle)?;
                }
            }
            None => f.insert(node, &[], &format!("(at {} {} 0)", length(is.at.x), length(is.at.y)))?,
        }
        self.restyle(f, node, &was.style, &is.style)?;
        if was.visible != is.visible {
            self.show(f, node, is.visible)?;
        }
        Ok(())
    }

    fn show(self, f: &mut Fragment, node: Node, visible: bool) -> Result<(), Error> {
        let effects = node.get("effects");
        for place in [Some(node), effects].into_iter().flatten() {
            put(f, place, "hide", &[], None)?;
        }
        match effects.filter(|_| !self.hides_in_field()) {
            _ if visible => Ok(()),
            Some(effects) => f.insert(effects, &["font", "justify"], self.hide()),
            None => f.insert(node, &["at"], "(hide yes)"),
        }
    }

    /// Changes the fields in the list `node`, after which new ones go behind the last one there. `symbols` is
    /// what they turn with, before and after.
    pub fn change_fields(
        self,
        f: &mut Fragment,
        node: Node,
        (old, new): (&[SchProperty], &[SchProperty]),
        symbols: (Option<&Symbol>, Option<&Symbol>),
    ) -> Result<(), Error> {
        let nodes: Vec<Node> = node.all("property").collect();
        if nodes.len() != old.len() {
            return Err(UNSAVED);
        }
        let find = |field: &SchProperty| {
            new.iter()
                .find(|n| n.text.src.is_some() && n.text.src == field.text.src)
        };
        for (&node, field) in nodes.iter().zip(old) {
            match find(field) {
                Some(now) => self.change_field(f, node, (field, now), symbols)?,
                None => f.remove(node)?,
            }
        }
        let is_old = |field: &&SchProperty| old.iter().any(|o| o.text.src.is_some() && o.text.src == field.text.src);
        let place = ["property", "uuid", "effects", "at"]
            .into_iter()
            .find(|name| node.get(name).is_some());
        for (n, field) in new.iter().enumerate().filter(|(_, field)| !is_old(field)) {
            f.insert(node, place.as_slice(), &self.field(field, symbols.1, n))?;
        }
        Ok(())
    }
}

/// The text of a field.
pub(super) fn value_of(fields: &[SchProperty], name: &str) -> Arc<str> {
    let field = fields.iter().find(|p| &*p.name == name);
    field.map(|p| p.text.text.clone()).unwrap_or_default()
}
