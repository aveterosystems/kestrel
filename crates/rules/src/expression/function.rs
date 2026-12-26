//! What `A.insideArea('x')`, `A.isPlated()` and the like answer.

use std::sync::OnceLock;

use ecad_model::{Footprint, LayerSet, NetId, PadKind, Side, ViaKind};

use super::places::{is_enclosed, meets_area, whole_shape};
use super::{Node, Question, Value, matches_wildcard};
use crate::facts::{self, AreaFacts, Facts};
use crate::{Constraint, Item};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FunctionKind {
    ExistsOnLayer,
    IsPlated,
    IntersectsCourtyard,
    IntersectsFrontCourtyard,
    IntersectsBackCourtyard,
    IntersectsArea,
    IntersectsKeepout,
    EnclosedByArea,
    IsMicroVia,
    IsBlindVia,
    IsBuriedVia,
    IsBlindBuriedVia,
    MemberOfGroup,
    MemberOfFootprint,
    MemberOfSheet,
    MemberOfSheetOrChildren,
    FromTo,
    IsCoupledDiffPair,
    InDiffPair,
    GetField,
    HasNetclass,
    HasExactNetclass,
    HasComponentClass,
}

use FunctionKind::*;

/// Names in small letters, as they are the same to KiCad. The first few are what older rules use.
const NAMES: [(&str, FunctionKind); 28] = [
    ("insidecourtyard", IntersectsCourtyard),
    ("insidefrontcourtyard", IntersectsFrontCourtyard),
    ("insidebackcourtyard", IntersectsBackCourtyard),
    ("insidearea", IntersectsKeepout),
    ("memberof", MemberOfGroup),
    ("existsonlayer", ExistsOnLayer),
    ("isplated", IsPlated),
    ("intersectscourtyard", IntersectsCourtyard),
    ("intersectsfrontcourtyard", IntersectsFrontCourtyard),
    ("intersectsbackcourtyard", IntersectsBackCourtyard),
    ("intersectsarea", IntersectsArea),
    ("intersectskeepout", IntersectsKeepout),
    ("enclosedbyarea", EnclosedByArea),
    ("ismicrovia", IsMicroVia),
    ("isblindvia", IsBlindVia),
    ("isburiedvia", IsBuriedVia),
    ("isblindburiedvia", IsBlindBuriedVia),
    ("memberofgroup", MemberOfGroup),
    ("memberoffootprint", MemberOfFootprint),
    ("memberofsheet", MemberOfSheet),
    ("memberofsheetorchildren", MemberOfSheetOrChildren),
    ("fromto", FromTo),
    ("iscoupleddiffpair", IsCoupledDiffPair),
    ("indiffpair", InDiffPair),
    ("getfield", GetField),
    ("hasnetclass", HasNetclass),
    ("hasexactnetclass", HasExactNetclass),
    ("hascomponentclass", HasComponentClass),
];

/// A function in one place of one rule, with the footprints or areas its argument means, which do
/// not change as long as the board does not.
#[derive(Debug)]
pub(super) struct Function {
    kind: FunctionKind,
    found: OnceLock<Vec<usize>>,
}

impl Function {
    pub fn named(written: &str) -> Option<Self> {
        let name = written.to_lowercase();
        let (_, kind) = NAMES.iter().find(|(known, _)| *known == name)?;
        Some(Self {
            kind: *kind,
            found: OnceLock::new(),
        })
    }

    /// How many values it takes.
    pub fn arguments(&self) -> usize {
        match self.kind {
            IsPlated | IsMicroVia | IsBlindVia | IsBuriedVia | IsBlindBuriedVia | IsCoupledDiffPair => 0,
            FromTo => 2,
            _ => 1,
        }
    }

    /// Whether it looks at what is in the courtyard of this footprint or in this zone.
    pub fn looks_into(&self, place: Item, arguments: &[Node], facts: &Facts) -> bool {
        let is_meant = |fits: &dyn Fn(&str) -> bool| match arguments.first() {
            Some(Node::Value(Value::Text(name) | Value::Wildcard(name))) => fits(name),
            _ => true,
        };
        match (self.kind, place) {
            (IntersectsCourtyard | IntersectsFrontCourtyard | IntersectsBackCourtyard, Item::Footprint(f)) => {
                is_meant(&|name| facts.is_meant(f, name))
            }
            (IntersectsArea | IntersectsKeepout | EnclosedByArea, Item::Zone(zone, _)) => {
                is_meant(&|name| zone.name.as_deref().is_some_and(|own| matches_wildcard(name, own)))
            }
            _ => false,
        }
    }

    /// Whether it asks for what is in an area or a courtyard.
    pub fn is_about_places(&self) -> bool {
        let of_parts = [IntersectsCourtyard, IntersectsFrontCourtyard, IntersectsBackCourtyard];
        of_parts.contains(&self.kind) || matches!(self.kind, IntersectsArea | IntersectsKeepout | EnclosedByArea)
    }

    /// Whether it looks at the way that a net takes.
    pub fn is_about_ways(&self) -> bool {
        self.kind == FromTo
    }

    /// Whether anything on the board has the name it is given.
    pub fn knows(&self, name: &str, facts: &Facts) -> bool {
        let mut footprints = facts.board.footprints.iter();
        let mut nets = (0..facts.board.nets.len() as u32).map(NetId);
        let is_side = matches!(name, "A" | "B");
        match self.kind {
            IntersectsCourtyard | IntersectsFrontCourtyard | IntersectsBackCourtyard => {
                is_side || footprints.any(|f| facts.is_meant(f, name))
            }
            IntersectsArea | IntersectsKeepout | EnclosedByArea => is_side || !facts.areas_named(name).is_empty(),
            MemberOfFootprint => footprints.any(|f| facts.is_meant(f, name)),
            MemberOfSheet => footprints.any(|f| is_on_sheet(f, name, false)),
            MemberOfSheetOrChildren => footprints.any(|f| is_on_sheet(f, name, true)),
            MemberOfGroup => {
                let mut groups = facts.settings.groups.values().flat_map(|names| names.iter());
                groups.any(|group| matches_wildcard(name, group))
            }
            ExistsOnLayer => facts.layers_named(name) != LayerSet::default(),
            HasNetclass | HasExactNetclass => facts.has_class(|class| class == name),
            HasComponentClass => footprints.any(|f| facts.component_classes(f).iter().any(|c| **c == *name)),
            InDiffPair => nets.any(|net| is_in_pair(net, name, facts)),
            FromTo => footprints.any(|f| f.pads.iter().any(|pad| facts::is_pad_meant(f, pad, name))),
            IsPlated | IsMicroVia | IsBlindVia | IsBuriedVia | IsBlindBuriedVia | IsCoupledDiffPair | GetField => true,
        }
    }

    pub fn call(&self, item: Item, arguments: &[Node], question: &Question) -> Value {
        let text = |n: usize| match arguments.get(n).map(|a| a.value(question)) {
            Some(Value::Text(text) | Value::Wildcard(text)) => text,
            Some(Value::Number(n)) => n.to_string().into(),
            _ => "".into(),
        };
        let argument = text(0);
        if argument.is_empty() && self.arguments() > 0 {
            return Value::from(false);
        }
        if self.kind == FromTo {
            return Value::from(question.any_way || question.facts.is_between(item, &argument, &text(1)));
        }
        if self.kind == GetField {
            return match item {
                Item::Footprint(f) => Value::text(f.property(&argument).unwrap_or("")),
                _ => Value::text(""),
            };
        }
        Value::from(self.holds(item, &argument, question))
    }

    fn holds(&self, item: Item, argument: &str, question: &Question) -> bool {
        let facts = question.facts;
        let net = || item.net(&facts.board);
        let is_via = |wanted: &[ViaKind]| matches!(item.whole(), Item::Via(v) if wanted.contains(&v.kind));
        match self.kind {
            ExistsOnLayer => item.layers(&facts.board).0 & facts.layers_named(argument).0 != 0,
            IsPlated => match item.whole() {
                Item::Pad(_, p) => p.kind == PadKind::Through,
                other => matches!(other, Item::Via(_)),
            },
            IntersectsCourtyard | IntersectsFrontCourtyard | IntersectsBackCourtyard => {
                self.meets_courtyard(item, argument, question)
            }
            IntersectsArea | IntersectsKeepout => {
                self.any_area(item, argument, question, |area| meets_area(item, area, question))
            }
            EnclosedByArea => self.any_area(item, argument, question, |area| is_enclosed(item, area, question)),
            IsMicroVia => is_via(&[ViaKind::Micro]),
            IsBlindVia => is_via(&[ViaKind::Blind]),
            IsBuriedVia => is_via(&[ViaKind::Buried]),
            IsBlindBuriedVia => is_via(&[ViaKind::Blind, ViaKind::Buried]),
            MemberOfGroup => facts.groups(item).iter().any(|name| matches_wildcard(argument, name)),
            MemberOfFootprint => item.footprint().is_some_and(|f| facts.is_meant(f, argument)),
            MemberOfSheet => footprint_of(item).is_some_and(|f| is_on_sheet(f, argument, false)),
            MemberOfSheetOrChildren => footprint_of(item).is_some_and(|f| is_on_sheet(f, argument, true)),
            IsCoupledDiffPair => is_coupled(question),
            InDiffPair => net().is_some_and(|net| is_in_pair(net, argument, facts)),
            HasNetclass => net().is_some_and(|n| {
                let parts = facts.class_parts(facts.class_of(n));
                parts.iter().any(|name| **name == *argument)
            }),
            HasExactNetclass => net().is_some_and(|n| facts.class_name(facts.class_of(n)) == argument),
            HasComponentClass => {
                footprint_of(item).is_some_and(|f| facts.component_classes(f).iter().any(|c| **c == *argument))
            }
            GetField | FromTo => false,
        }
    }

    fn meets_courtyard(&self, item: Item, argument: &str, question: &Question) -> bool {
        let facts = question.facts;
        let shape = std::cell::LazyCell::new(|| whole_shape(item, question));
        let meets = |f: &Footprint| {
            let courtyards = facts.courtyards(f);
            let own_side = match self.kind {
                IntersectsFrontCourtyard => Some(true),
                IntersectsBackCourtyard => Some(false),
                _ => None,
            };
            // Front and back are as the footprint sees them, which turns over with it.
            let turned = f.side == Side::Bottom;
            let sides = [(&courtyards.top, !turned), (&courtyards.bottom, turned)];
            let wanted = sides
                .into_iter()
                .filter(|(_, front)| own_side.is_none_or(|own| own == *front));
            wanted.into_iter().any(|(courtyard, _)| {
                let courtyard = courtyard.as_ref();
                courtyard.is_some_and(|c| c.bounds.intersects(&shape.bounds) && c.touches(&shape))
            })
        };
        match argument {
            "A" => matches!(question.a, Item::Footprint(f) if meets(f)),
            "B" => matches!(question.b, Some(Item::Footprint(f)) if meets(f)),
            _ => {
                let found = self.found.get_or_init(|| facts.footprints_meant(argument));
                found
                    .iter()
                    .any(|&n| facts.board.footprints.get(n).is_some_and(|f| meets(f)))
            }
        }
    }

    fn any_area(&self, item: Item, argument: &str, question: &Question, holds: impl Fn(&AreaFacts) -> bool) -> bool {
        let facts = question.facts;
        let other = |area: &AreaFacts| {
            let is_itself = matches!(item, Item::Zone(z, _) if std::ptr::eq(z, &*area.zone));
            let is_part = match (item, area.id.footprint()) {
                (Item::Footprint(f), Some(n)) => facts.footprint_index(f) == Some(n as usize),
                _ => false,
            };
            !is_itself && !is_part
        };
        let named = match argument {
            "A" => Some(question.a),
            "B" => question.b,
            _ => {
                let found = self.found.get_or_init(|| facts.areas_named(argument));
                return found.iter().any(|&n| other(&facts.areas[n]) && holds(&facts.areas[n]));
            }
        };
        let Some(Item::Zone(zone, _)) = named else {
            return false;
        };
        let area = facts.areas.iter().find(|a| std::ptr::eq(&*a.zone, zone));
        area.is_some_and(|area| other(area) && holds(area))
    }
}

fn is_in_pair(net: NetId, wanted: &str, facts: &Facts) -> bool {
    facts.pair(net).is_some_and(|pair| {
        let without_line = pair.name.strip_suffix('_');
        matches_wildcard(wanted, &pair.name) || without_line.is_some_and(|name| matches_wildcard(wanted, name))
    })
}

fn footprint_of<'a>(item: Item<'a>) -> Option<&'a Footprint> {
    match item {
        Item::Footprint(f) => Some(f),
        other => other.footprint(),
    }
}

/// Whether the two items are the two halves of a pair. Where a rule asks about a pair as a whole
/// there is only one item, and then having a partner is enough.
fn is_coupled(question: &Question) -> bool {
    let facts = question.facts;
    let Some(pair) = question.a.net(&facts.board).and_then(|n| facts.pair(n)) else {
        return false;
    };
    let whole = [Constraint::PairGap, Constraint::Length, Constraint::Skew];
    whole.contains(&question.constraint)
        || question
            .b
            .and_then(|b| b.net(&facts.board))
            .is_some_and(|net| net == pair.other)
}

fn is_on_sheet(f: &Footprint, wanted: &str, or_below: bool) -> bool {
    let trim = |name: &str| name.strip_suffix('/').unwrap_or(name).to_owned();
    let (sheet, wanted) = (trim(f.property("Sheetname").unwrap_or("")), trim(wanted));
    if sheet.is_empty() && wanted.is_empty() {
        return true;
    }
    if !or_below {
        return matches_wildcard(&wanted, &sheet);
    }
    let (path, wanted): (Vec<&str>, Vec<&str>) = (sheet.split('/').collect(), wanted.split('/').collect());
    wanted.len() <= path.len()
        && wanted
            .iter()
            .zip(path)
            .all(|(wanted, name)| matches_wildcard(wanted, name))
}
