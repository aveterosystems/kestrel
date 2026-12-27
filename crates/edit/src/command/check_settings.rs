//! Accepting findings on a board, and how bad each kind is.

use std::sync::Arc;

use ecad_model::{Exclusion, LayerId, Point, Source, Whose};
use ecad_rules::ItemId;

use super::draft::Draft;
use crate::CheckEdit;
use crate::item::Item;

/// A finding to accept.
#[derive(Clone, Debug, PartialEq)]
pub struct Violation {
    /// What kind, in KiCad's words, such as `clearance`.
    pub kind: Arc<str>,
    pub at: Point,
    pub layer: Option<LayerId>,
    /// The first two of those it is about, as KiCad's files have room for no more.
    pub items: Vec<ItemId>,
}

pub(super) fn accept(draft: &mut Draft, found: &[Violation]) {
    let mut new = Vec::new();
    for violation in found {
        let items: Option<Vec<Whose>> = violation.items.iter().map(|&id| whose(draft, id)).collect();
        let Some(items) = items else { continue };
        new.push(Exclusion {
            kind: violation.kind.clone(),
            at: violation.at,
            layer: violation.layer,
            items,
            told: "".into(),
            comment: "".into(),
            written: None,
        });
    }
    change(draft, &CheckEdit::Accept(new));
}

pub(super) fn change(draft: &mut Draft, edit: &CheckEdit) {
    edit.change(Arc::make_mut(draft.board.check_settings.get_or_insert_default()));
}

/// What an accepted finding calls something. What is in a part that was made here may have no number yet, and gets one.
fn whose(draft: &mut Draft, id: ItemId) -> Option<Whose> {
    let (part, own) = match id {
        ItemId::Track(n) => (None, Item::Track(n)),
        ItemId::Via(n) => (None, Item::Via(n)),
        ItemId::Zone(n) => (None, Item::Zone(n)),
        ItemId::Shape(n) => (None, Item::Shape(n)),
        ItemId::Text(n) => (None, Item::Text(n)),
        ItemId::Footprint(f) => (None, Item::Footprint(f)),
        ItemId::Pad(f, _)
        | ItemId::FootprintZone(f, _)
        | ItemId::FootprintShape(f, _)
        | ItemId::FootprintText(f, _)
        | ItemId::PropertyText(f, _) => (Some(f), Item::Footprint(f)),
    };
    let known = id.find(&draft.board)?.source();
    let whole = Some(draft.named(own));
    let Some(f) = part else {
        return Some(Whose {
            src: whole,
            ..Whose::default()
        });
    };
    if known.is_some() {
        return Some(Whose {
            sheet: 0,
            part: whole,
            src: known,
        });
    }
    let number = Some(draft.number(None));
    *inside(draft, f, id)? = number;
    Some(Whose {
        sheet: 0,
        part: whole,
        src: number,
    })
}

/// The number of something in a part.
fn inside(draft: &mut Draft, part: u32, id: ItemId) -> Option<&mut Source> {
    let part = draft.part(part);
    Some(match id {
        ItemId::Pad(_, n) => &mut part.pads.get_mut(n as usize)?.src,
        ItemId::FootprintZone(_, n) => &mut Arc::make_mut(part.zones.get_mut(n as usize)?).src,
        ItemId::FootprintShape(_, n) => &mut part.shapes.get_mut(n as usize)?.src,
        ItemId::FootprintText(_, n) => &mut part.texts.get_mut(n as usize)?.src,
        ItemId::PropertyText(_, n) => &mut part.properties.get_mut(n as usize)?.text.as_mut()?.src,
        _ => return None,
    })
}
