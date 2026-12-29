//! What two net classes, or two kinds of copper, keep from each other. It can be set for the two alone, which is then a
//! rule in the project's file that KiCad reads as well.

use ecad_model::{Nm, to_mm};

use crate::net::{File, in_quotes, name};
use crate::{ClassPart, Constraint, NetChange, NetRange, Reason, Rules, custom::CustomRule};

/// The two sides of a gap. It doesn't matter which is first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Sides {
    /// Net classes, by their places in the board's list.
    Classes(u32, u32),
    Kinds(CopperKind, CopperKind),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CopperKind {
    Track,
    Pad,
    Via,
    Area,
}

impl CopperKind {
    pub const ALL: [Self; 4] = [Self::Track, Self::Pad, Self::Via, Self::Area];

    /// KiCad's word for it in conditions.
    fn word(self) -> &'static str {
        match self {
            Self::Track => "Track",
            Self::Pad => "Pad",
            Self::Via => "Via",
            Self::Area => "Zone",
        }
    }
}

/// What two sides keep from each other, and who says so.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Between {
    pub least: Nm,
    pub from: Reason,
    /// Whether it was set for these two alone.
    pub is_own: bool,
}

/// The parts of a condition that must all hold.
type Named = Vec<String>;

impl Rules {
    /// The clearance between two classes, or between two kinds of copper of the usual class. Rules about single nets,
    /// parts, areas or layers can ask for something else in their places.
    pub fn clearance_between(&self, sides: Sides) -> Between {
        let own = conditions(sides, self);
        let wider = self.wider_conditions(sides);
        let rules = self.custom.iter().enumerate().rev();
        let mut fitting = rules.filter_map(|(n, rule)| {
            let least = whole_clearance(rule)?;
            let is_own = match rule.condition.as_ref().map(|condition| named(&condition.source)) {
                None => false,
                Some(Some(named)) if own.iter().any(|own| is_same(own, &named)) => true,
                Some(Some(named)) if wider.iter().any(|wider| is_same(wider, &named)) => false,
                Some(_) => return None,
            };
            let from = Reason::Rule(n as u32);
            Some(Between { least, from, is_own })
        });
        fitting.next().unwrap_or_else(|| self.clearance_of_classes(sides))
    }

    /// Sets the clearance between two sides, or gives it back to their classes.
    pub fn set_clearance_between(&self, sides: Sides, to: Option<Nm>) -> Result<NetChange, String> {
        let limit = self.facts.limits.clearance;
        if to.is_some_and(|to| to < limit) {
            return Err(format!("The board's least clearance is {} mm.", to_mm(limit)));
        }
        let names = side_names(sides, self);
        if let Some(name) = names.iter().find(|name| !name::can_be_written(name)) {
            return Err(format!("KiCad's rules can't name the class {name}. Rename it first."));
        }
        let own = conditions(sides, self);
        let is_own = |rule: &CustomRule| {
            let named = rule.condition.as_ref().and_then(|condition| named(&condition.source));
            whole_clearance(rule).is_some() && named.is_some_and(|named| own.iter().any(|own| is_same(own, &named)))
        };
        let blocks = self.own_blocks().zip(&self.custom);
        let old: Vec<_> = blocks
            .filter(|(_, rule)| is_own(rule))
            .map(|(block, _)| block.at.clone())
            .collect();
        let written = to.map(|to| {
            let title = in_quotes(&format!("{} to {}", names[0], names[1]));
            let condition = in_quotes(&own[0].join(" && "));
            format!(
                "(rule {title}\n  (condition {condition})\n  (constraint clearance (min {}mm)))",
                to_mm(to)
            )
        });
        let mut file = File::new(self.source(), &self.facts);
        file.replace(old, written.as_deref());
        let change = self.changed_to(file.text, self.board().net_routing.clone(), vec![])?;
        let after = self.with(change.custom_rules.as_deref().unwrap_or(""), &change.net_routing);
        match (to, after.clearance_between(sides)) {
            (Some(_), found) if !found.is_own => Err(format!(
                "The {} decides this. Change that one, or put it lower in the list.",
                after.explain(found.from)
            )),
            _ => Ok(change),
        }
    }

    /// The larger of what the two classes ask for, and no less than the board does.
    fn clearance_of_classes(&self, sides: Sides) -> Between {
        let (a, b) = match sides {
            Sides::Classes(a, b) => (a, b),
            Sides::Kinds(..) => (0, 0),
        };
        let given = [a, b].map(|class| self.facts.class(class).clearance);
        let larger = if given[1].value > given[0].value {
            given[1]
        } else {
            given[0]
        };
        let limit = self.facts.limits.clearance;
        let (least, from) = match larger.value < limit {
            true => (limit, Reason::Board),
            false => (larger.value, Reason::Class(larger.by, ClassPart::Usual)),
        };
        Between {
            least,
            from,
            is_own: false,
        }
    }

    /// The conditions about more than these two sides that hold for them as well: those about one side alone, and for
    /// two kinds of copper those about their class.
    fn wider_conditions(&self, sides: Sides) -> Vec<Named> {
        let (either, mut wider) = match sides {
            Sides::Classes(a, b) => ([class_is(a, self), class_is(b, self)].concat(), vec![]),
            Sides::Kinds(a, b) => (
                [vec![kind_is(a), kind_is(b)], class_is(0, self)].concat(),
                [
                    both_ways(&[kind_is(a)], &[kind_is(b)]),
                    conditions(Sides::Classes(0, 0), self),
                ]
                .concat(),
            ),
        };
        let one = |side: String| ["A", "B"].map(|item| vec![format!("{item}.{side}")]);
        wider.extend(either.into_iter().flat_map(one));
        wider
    }
}

/// The clearance of a rule that asks for nothing else and holds on every layer.
fn whole_clearance(rule: &CustomRule) -> Option<Nm> {
    let [demand] = &rule.demands[..] else { return None };
    let range = NetRange {
        min: None,
        usual: demand.opt,
        max: demand.max,
    };
    let is_whole = rule.layers.is_none() && range.is_empty() && demand.constraint == Constraint::Clearance;
    demand.min.filter(|_| is_whole)
}

fn side_names(sides: Sides, rules: &Rules) -> [String; 2] {
    let class = |class: u32| {
        rules
            .board()
            .classes
            .get(class as usize)
            .map_or("Default", |c| &c.name)
            .to_owned()
    };
    match sides {
        Sides::Classes(a, b) => [class(a), class(b)],
        Sides::Kinds(a, b) => [a.word().to_owned(), b.word().to_owned()],
    }
}

/// Every way to say that the two sides are these, the one that is written first.
fn conditions(sides: Sides, rules: &Rules) -> Vec<Named> {
    match sides {
        Sides::Classes(a, b) => both_ways(&class_is(a, rules), &class_is(b, rules)),
        // A rule goes before what the classes ask for, so without the class it would cut down the larger ones.
        Sides::Kinds(a, b) => {
            let usual = conditions(Sides::Classes(0, 0), rules);
            let with_class = |kinds: Named| usual.iter().map(move |class| [&kinds[..], class].concat());
            both_ways(&[kind_is(a)], &[kind_is(b)])
                .into_iter()
                .flat_map(with_class)
                .collect()
        }
    }
}

fn both_ways(a: &[String], b: &[String]) -> Vec<Named> {
    let pair = |a: &String, b: &String| vec![format!("A.{a}"), format!("B.{b}")];
    let mut all = vec![];
    for one in a {
        all.extend(b.iter().map(|other| pair(one, other)));
    }
    for one in a {
        all.extend(b.iter().map(|other| pair(other, one)));
    }
    all
}

/// How a condition says that something is in a class. Every class that leaves something open is made of the usual one as
/// well, so for that one only the exact word means what people do.
fn class_is(class: u32, rules: &Rules) -> Vec<String> {
    let name = rules.board().classes.get(class as usize).map_or("Default", |c| &c.name);
    let name = name.replace('\'', "\\'");
    match class {
        0 => vec![format!("hasExactNetclass('{name}')")],
        _ => vec![format!("NetClass == '{name}'"), format!("hasNetclass('{name}')")],
    }
}

fn kind_is(kind: CopperKind) -> String {
    format!("Type == '{}'", kind.word())
}

/// The parts of a condition that must all hold, each spelt as here. `None` when it isn't made of such.
fn named(condition: &str) -> Option<Named> {
    let spelt = |part: &str| {
        let (item, rest) = part.trim().split_once('.')?;
        let rest = match rest.split_once("==") {
            Some((property, value)) => format!("{} == {}", property.trim(), value.trim()),
            None => rest.trim().to_owned(),
        };
        Some(format!("{}.{rest}", item.trim().to_uppercase()))
    };
    condition.split("&&").map(spelt).collect()
}

/// Whether two conditions say the same, in whichever order.
fn is_same(a: &Named, b: &Named) -> bool {
    a.len() == b.len() && a.iter().all(|part| b.contains(part))
}
