//! Net classes and the colours of nets, which the project keeps for the board and the schematic alike.
//!
//! How a class comes and goes is that of KiCad's `common/dialogs/panel_setup_netclasses.cpp`, and how a net is given to
//! one that of `common/dialogs/dialog_assign_netclass.cpp`.
//! Copyright (C) 2004-2020 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::sync::Arc;

use ecad_model::{Board, ClassPattern, ClassSettings, DEFAULT_CLASS, MM, NetClass, NetClasses, NetSettings, Nm};

use super::Error;

/// A change to what the project says about nets. Nets go by their names, as the project has them.
#[derive(Clone, Debug, PartialEq)]
pub enum NetEdit {
    /// Adds a class, which counts before the others where a net is in several. It keeps its number, so that the steps
    /// after this one find it wherever they are taken again.
    AddClass(Box<ClassSettings>),
    /// Removes a class. Its nets go to the default class, unless something else gives them another.
    RemoveClass(Arc<str>),
    /// Gives a class, known by its number, another name, other values or other colours.
    Class(Box<ClassSettings>),
    /// Puts nets in a class by name. A pattern or a label may put them in others as well, and stays.
    Move { nets: Vec<Arc<str>>, class: Arc<str> },
    /// Gives nets a colour of their own, as `0xRRGGBB`, or takes it away.
    Colour { nets: Vec<Arc<str>>, colour: Option<u32> },
}

impl NetEdit {
    pub(super) fn name(&self) -> &'static str {
        match self {
            Self::AddClass(_) => "Add net class",
            Self::RemoveClass(_) => "Remove net class",
            Self::Class(_) => "Change net class",
            Self::Move { .. } => "Move to net class",
            Self::Colour { .. } => "Change net colour",
        }
    }
}

pub(super) fn change(board: &mut Board, edit: &NetEdit) -> Result<(), Error> {
    let mut settings = (*board.net_settings).clone();
    match edit {
        NetEdit::AddClass(class) => add(&mut settings, class)?,
        NetEdit::RemoveClass(name) => remove(&mut settings, name)?,
        NetEdit::Class(to) => {
            let renamed = set(&mut settings, to)?;
            if let Some(old) = renamed {
                follow_name(board, &old, Some(&to.values.name.trim().into()));
            }
        }
        NetEdit::Move { nets, class } => move_to(&mut settings, nets, class)?,
        NetEdit::Colour { nets, colour } => {
            for net in nets {
                match colour {
                    Some(colour) => settings.colours.insert(net.clone(), *colour),
                    None => settings.colours.remove(net),
                };
            }
        }
    }
    if let NetEdit::RemoveClass(name) = edit {
        follow_name(board, name, None);
    }
    if settings == *board.net_settings {
        return Ok(());
    }
    let same_classes = has_same_classes(&settings, &board.net_settings);
    board.net_settings = Arc::new(settings);
    // Colours are no rule, so nothing has to be checked or filled again for them.
    if !same_classes {
        board.settle_classes();
    }
    Ok(())
}

/// Whether two settings differ in no more than colours.
pub(crate) fn has_same_classes(a: &NetSettings, b: &NetSettings) -> bool {
    let rules = |class: &ClassSettings| (class.values.clone(), class.priority);
    a.patterns == b.patterns && a.assigned == b.assigned && a.classes.iter().map(rules).eq(b.classes.iter().map(rules))
}

fn add(settings: &mut NetSettings, class: &ClassSettings) -> Result<(), Error> {
    let values = &class.values;
    fits_name(settings, &values.name, None)?;
    let usual = settings.classes.first().map(|class| class.values.clone());
    class_fits(values, &usual.unwrap_or_default()).map_err(Error::Unfit)?;
    let values = NetClass {
        name: values.name.trim().into(),
        ..values.clone()
    };
    let first = settings.classes.iter().skip(1).map(|class| class.priority).min();
    let priority = first.map_or(0, |first| first.saturating_sub(1));
    settings.classes.push(ClassSettings {
        values,
        priority,
        ..class.clone()
    });
    Ok(())
}

fn remove(settings: &mut NetSettings, name: &Arc<str>) -> Result<(), Error> {
    let at = settings.classes.iter().position(|class| class.values.name == *name);
    match at {
        None => return Err(NO_CLASS),
        Some(0) => return Err(Error::Unfit("The default class can't be removed.")),
        Some(at) => settings.classes.remove(at),
    };
    settings.patterns.retain(|given| given.class != *name);
    Ok(())
}

/// Gives the old name of a class that got another.
fn set(settings: &mut NetSettings, to: &ClassSettings) -> Result<Option<Arc<str>>, Error> {
    let at = settings.classes.iter().position(|class| class.id == to.id);
    let at = at.ok_or(NO_CLASS)?;
    let mut to = to.clone();
    to.values.name = to.values.name.trim().into();
    let old = settings.classes[at].values.name.clone();
    if old != to.values.name {
        if at == 0 {
            return Err(Error::Unfit("The default class can't be renamed."));
        }
        fits_name(settings, &to.values.name, Some(to.id))?;
    }
    if at == 0
        && LENGTHS
            .iter()
            .any(|length| length.is_lost(&settings.classes[0].values, &to.values))
    {
        return Err(Error::Unfit("The default class needs a value here."));
    }
    let usual = if at == 0 {
        &to.values
    } else {
        &settings.classes[0].values
    };
    class_fits(&to.values, usual).map_err(Error::Unfit)?;
    let name = to.values.name.clone();
    settings.classes[at] = to;
    if old == name {
        return Ok(None);
    }
    for given in settings.patterns.iter_mut().filter(|given| given.class == old) {
        given.class = name.clone();
    }
    Ok(Some(old))
}

fn move_to(settings: &mut NetSettings, nets: &[Arc<str>], class: &Arc<str>) -> Result<(), Error> {
    if settings.class(class).is_none() {
        return Err(NO_CLASS);
    }
    settings.patterns.retain(|given| !nets.contains(&given.pattern));
    if **class == *DEFAULT_CLASS {
        return Ok(());
    }
    let known = NetClasses::new(Arc::new(settings.clone()));
    let is_in = |net: &Arc<str>| known.members_of(net).iter().any(|member| member.class == *class);
    let new = nets.iter().filter(|net| !net.is_empty() && !is_in(net));
    settings.patterns.extend(new.map(|net| ClassPattern {
        pattern: net.clone(),
        class: class.clone(),
    }));
    Ok(())
}

/// The checks of return paths and crosstalk name classes as well.
fn follow_name(board: &mut Board, old: &Arc<str>, new: Option<&Arc<str>>) {
    if !board.signal_checks.classes.contains(old) {
        return;
    }
    let classes = &mut Arc::make_mut(&mut board.signal_checks).classes;
    match new {
        Some(new) => classes
            .iter_mut()
            .filter(|class| *class == old)
            .for_each(|class| *class = new.clone()),
        None => classes.retain(|class| class != old),
    }
}

const NO_CLASS: Error = Error::Unfit("That net class is gone.");

/// Whether a class can have a name. `own` is the number of the one that is to get it.
fn fits_name(settings: &NetSettings, name: &str, own: Option<u32>) -> Result<(), Error> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Error::Unfit("Enter a name for the net class."));
    }
    if name.contains(',') {
        return Err(Error::Unfit("A net class name can't have a comma."));
    }
    // KiCad takes names that differ only in their capitals for the same.
    let is_it = |class: &ClassSettings| class.values.name.to_lowercase() == name.to_lowercase();
    let mut others = settings.classes.iter().filter(|class| Some(class.id) != own);
    if others.any(is_it) {
        return Err(Error::Unfit("There's a net class with that name. Choose another."));
    }
    Ok(())
}

/// A length of a class with what it may be.
struct Length {
    of: fn(&NetClass) -> Option<Nm>,
    least: Nm,
    why: &'static str,
}

impl Length {
    fn is_lost(&self, was: &NetClass, now: &NetClass) -> bool {
        (self.of)(was).is_some() && (self.of)(now).is_none()
    }
}

/// Wider than any copper or gap on a board that can be made.
const MOST: Nm = 50 * MM;

const LENGTHS: [Length; 6] = [
    Length {
        of: |c| c.clearance,
        least: 0,
        why: "The clearance must be 0 to 50 mm.",
    },
    Length {
        of: |c| c.track_width,
        least: MM / 100,
        why: "The track width must be 0.01 to 50 mm.",
    },
    Length {
        of: |c| c.via_size,
        least: MM / 20,
        why: "The via size must be 0.05 to 50 mm.",
    },
    Length {
        of: |c| c.via_drill,
        least: MM / 50,
        why: "The via drill must be 0.02 to 50 mm.",
    },
    Length {
        of: |c| c.pair_width,
        least: MM / 100,
        why: "The pair track width must be 0.01 to 50 mm.",
    },
    Length {
        of: |c| c.pair_gap,
        least: MM / 100,
        why: "The pair gap must be 0.01 to 50 mm.",
    },
];

/// Whether a class can be kept to, and if not, why. What it leaves open is as in the default class, `usual`.
pub fn class_fits(class: &NetClass, usual: &NetClass) -> Result<(), &'static str> {
    for length in &LENGTHS {
        if (length.of)(class).is_some_and(|value| !(length.least..=MOST).contains(&value)) {
            return Err(length.why);
        }
    }
    let size = class.via_size.or(usual.via_size);
    let drill = class.via_drill.or(usual.via_drill);
    if matches!((size, drill), (Some(size), Some(drill)) if drill >= size) {
        return Err("The via drill must be smaller than the via.");
    }
    Ok(())
}
