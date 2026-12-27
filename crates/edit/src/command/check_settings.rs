//! What the project makes of the findings on its board: which it accepts, and how bad each kind is.

use std::sync::Arc;

use ecad_model::{CheckSettings, Exclusion, LayerId, Point, Severity, Source, Whose};
use ecad_rules::ItemId;

use super::draft::Draft;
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

/// A change to that.
#[derive(Clone, Debug, PartialEq)]
pub enum CheckEdit {
    Accept(Vec<Violation>),
    /// They count again.
    Reopen(Vec<Exclusion>),
    /// Why one is accepted.
    Explain(Exclusion, Arc<str>),
    /// By the kind of finding, in KiCad's words. `None` for the usual one.
    Severity(Arc<str>, Option<Severity>),
}

impl CheckEdit {
    pub(super) fn name(&self) -> &'static str {
        match self {
            Self::Accept(list) if list.len() == 1 => "Accept violation",
            Self::Accept(_) => "Accept violations",
            Self::Reopen(list) if list.len() == 1 => "Reopen violation",
            Self::Reopen(_) => "Reopen violations",
            Self::Explain(..) => "Change reason",
            Self::Severity(..) => "Change check severity",
        }
    }
}

pub(super) fn change(draft: &mut Draft, edit: &CheckEdit) {
    match edit {
        CheckEdit::Accept(found) => {
            for violation in found {
                let items: Option<Vec<Whose>> = violation.items.iter().map(|&id| whose(draft, id)).collect();
                let Some(items) = items else { continue };
                let exclusion = Exclusion {
                    kind: violation.kind.clone(),
                    at: violation.at,
                    layer: violation.layer,
                    items,
                    comment: "".into(),
                    written: None,
                };
                let all = &mut settings(draft).exclusions;
                if !all.iter().any(|e| e.accepts_same(&exclusion)) {
                    all.push(exclusion);
                }
            }
        }
        CheckEdit::Reopen(gone) => {
            let is_gone = |exclusion: &Exclusion| gone.iter().any(|e| e.accepts_same(exclusion));
            settings(draft).exclusions.retain(|exclusion| !is_gone(exclusion));
        }
        CheckEdit::Explain(of, why) => {
            let mut all = settings(draft).exclusions.iter_mut();
            if let Some(exclusion) = all.find(|exclusion| exclusion.accepts_same(of)) {
                exclusion.comment = why.clone();
            }
        }
        CheckEdit::Severity(kind, severity) => {
            let all = &mut settings(draft).severities;
            match severity {
                Some(severity) => all.insert(kind.clone(), *severity),
                None => all.remove(kind),
            };
        }
    }
}

fn settings(draft: &mut Draft) -> &mut CheckSettings {
    Arc::make_mut(draft.board.check_settings.get_or_insert_default())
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
        return Some(Whose { part: None, src: whole });
    };
    if known.is_some() {
        return Some(Whose {
            part: whole,
            src: known,
        });
    }
    let number = Some(draft.number(None));
    *inside(draft, f, id)? = number;
    Some(Whose {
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
