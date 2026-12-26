//! Which classes a net is in, why, and the one class made of them.

use std::sync::Arc;

use super::patterns::{Pattern, bus_members};
use super::{ClassPattern, ClassSettings, NetSettings};
use crate::{NetClass, Nm};

/// What stands between the names of the classes that one is made of.
pub(super) const BETWEEN: &str = ", ";

/// Finds the class of any net by its name.
pub struct NetClasses {
    settings: Arc<NetSettings>,
    /// Those of the project, then those only a net names, and those made of several.
    classes: Vec<ClassSettings>,
    /// Each with the place of what it is from among the patterns of the project.
    patterns: Vec<(Pattern, usize)>,
}

/// A class that a net is in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub class: Arc<str>,
    pub why: Why,
}

/// What puts a net in a class.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    /// A label on the schematic.
    Label,
    /// The project names the net itself.
    Name,
    /// The project has a pattern that the net matches.
    Pattern(Arc<str>),
}

impl NetClasses {
    pub fn new(settings: Arc<NetSettings>) -> Self {
        let mut patterns = Vec::new();
        for (at, given) in settings.patterns.iter().enumerate() {
            let mut members = Vec::new();
            bus_members(&given.pattern, 0, &mut members);
            patterns.extend(members.into_iter().map(|m| (Pattern::new(m), at)));
        }
        let classes = settings.classes.clone();
        Self {
            settings,
            classes,
            patterns,
        }
    }

    /// The class of a net. One in several gets a class made of them, as on a board.
    pub fn of(&mut self, net: &str) -> NetClass {
        let at = self.place_of(net) as usize;
        self.classes[at].values.clone()
    }

    /// The same as a place in [`into_values`](Self::into_values).
    pub fn place_of(&mut self, net: &str) -> u32 {
        let mut found: Vec<usize> = Vec::new();
        for member in self.members_of(net) {
            let at = self.place(&member.class);
            if !found.contains(&at) {
                found.push(at);
            }
        }
        // The default class comes last whatever its number says.
        found.sort_by_key(|&c| (c == 0, self.classes[c].priority, self.classes[c].values.name.clone()));
        match found[..] {
            [] => 0,
            [one] => one as u32,
            _ => {
                let made = self.made_of(&found);
                let known = self.classes.iter().position(|c| c.values.name == made.name);
                known.unwrap_or_else(|| self.add(made)) as u32
            }
        }
    }

    /// Every class a net is given to, with what gives it. None for a net that is only in the default class.
    pub fn members_of(&self, net: &str) -> Vec<Member> {
        if net.is_empty() {
            return Vec::new();
        }
        let labels = self.settings.assigned.get(net).into_iter().flatten();
        let labels = labels.map(|class| Member {
            class: class.clone(),
            why: Why::Label,
        });
        let given = self.patterns.iter().filter(|(pattern, _)| pattern.matches(net));
        let given = given.map(|&(_, at)| {
            let ClassPattern { pattern, class } = &self.settings.patterns[at];
            Member {
                class: class.clone(),
                why: match **pattern == *net {
                    true => Why::Name,
                    false => Why::Pattern(pattern.clone()),
                },
            }
        });
        labels.chain(given).collect()
    }

    /// All classes that nets were found to be in, after those of the project.
    pub fn into_values(self) -> Vec<NetClass> {
        self.classes.into_iter().map(|class| class.values).collect()
    }

    /// Where a class is. One that the project does not have asks for nothing, but rules may name it.
    fn place(&mut self, name: &Arc<str>) -> usize {
        let known = self.classes.iter().position(|c| c.values.name == *name);
        known.unwrap_or_else(|| {
            self.add(NetClass {
                name: name.clone(),
                ..Default::default()
            })
        })
    }

    fn add(&mut self, values: NetClass) -> usize {
        self.classes.push(ClassSettings {
            values,
            priority: i64::from(i32::MAX) - 1,
            ..Default::default()
        });
        self.classes.len() - 1
    }

    /// The class made of several, where the first to have a value gives it.
    fn made_of(&self, places: &[usize]) -> NetClass {
        let parts: Vec<&NetClass> = places.iter().map(|&c| &self.classes[c].values).collect();
        let first = |value: fn(&NetClass) -> Option<Nm>| parts.iter().find_map(|c| value(c));
        NetClass {
            name: parts.iter().map(|c| &*c.name).collect::<Vec<_>>().join(BETWEEN).into(),
            clearance: first(|c| c.clearance),
            track_width: first(|c| c.track_width),
            via_size: first(|c| c.via_size),
            via_drill: first(|c| c.via_drill),
            pair_width: first(|c| c.pair_width),
            pair_gap: first(|c| c.pair_gap),
        }
    }
}
