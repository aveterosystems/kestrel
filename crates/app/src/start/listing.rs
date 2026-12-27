//! Reading how the projects opened lately are now, away from the interface.

use std::{
    path::{Path, PathBuf},
    time::SystemTime,
};

use ecad_compare::versions::revisions;
use gpui::{AppContext, Context, Window};

use crate::{
    editing::ago,
    settings::home::from_home,
    start::{Glance, Start, glance::Standing, portrait::sweep},
    workspace::Workspace,
};

/// A project as the opening screen shows it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Listed {
    pub path: PathBuf,
    pub name: String,
    pub folder: String,
    /// How long ago it was opened.
    pub opened: Option<String>,
    pub is_there: bool,
    pub has_board: bool,
    pub picture: Option<PathBuf>,
    /// Only while it is about the files as they are.
    pub standing: Option<Standing>,
    /// What the last version is called, and its day.
    pub version: Option<(String, String)>,
}

impl Listed {
    /// What can be said without looking at any of its files.
    pub(super) fn new(path: &Path, glance: Option<&Glance>, portraits: Option<&Path>) -> Self {
        let since = glance.and_then(|glance| SystemTime::now().duration_since(glance.opened?).ok());
        let picture = glance.and_then(|glance| Some(portraits?.join(glance.picture.as_ref()?)));
        Self {
            path: path.to_owned(),
            name: path.file_stem().unwrap_or_default().to_string_lossy().into_owned(),
            folder: from_home(path.parent().unwrap_or(Path::new(""))),
            opened: since.map(|since| match since.as_secs() {
                ..60 => "Just now".to_owned(),
                _ => ago(since),
            }),
            is_there: true,
            has_board: true,
            // One that fails to load once is not tried again, so it has to be there.
            picture: picture.filter(|picture| picture.exists()),
            standing: None,
            version: None,
        }
    }

    /// Looks at its files.
    fn look(&mut self, glance: Option<&Glance>, is_first: bool) {
        self.is_there = self.path.exists();
        self.has_board = self.path.with_extension("kicad_pcb").exists();
        let standing = glance.and_then(|glance| glance.standing.clone());
        self.standing = standing.filter(|standing| is_first && standing.is_current());
        if is_first && self.is_there {
            let last = revisions(&self.path).into_iter().next();
            self.version = last.map(|version| (version.subject, day(&version.date, this_year())));
        }
    }
}

impl Start {
    fn has_listed(&self, recent: &[PathBuf]) -> bool {
        self.listed.iter().map(|listed| &listed.path).eq(recent)
    }
}

impl Workspace {
    /// Lists the projects opened lately again if they are others than those on show.
    pub(super) fn list_recent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.start.has_listed(&self.settings.recent) {
            return;
        }
        let (glances, portraits) = (&self.settings.glances, self.portraits());
        let recent = self.settings.recent.iter();
        let known: Vec<_> = recent.map(|path| (path.clone(), glances.get(path).cloned())).collect();
        let names = known
            .iter()
            .map(|(path, glance)| Listed::new(path, glance.as_ref(), portraits.as_deref()));
        self.start.listed = names.collect();
        let mut listed = self.start.listed.clone();
        let look = cx.background_spawn(async move {
            for (i, (one, (_, glance))) in listed.iter_mut().zip(&known).enumerate() {
                one.look(glance.as_ref(), i == 0);
            }
            let used: Vec<_> = known.into_iter().filter_map(|(_, glance)| glance?.picture).collect();
            if let Some(folder) = portraits {
                sweep(&folder, &used);
            }
            listed
        });
        self.start.listing = Some(cx.spawn_in(window, async move |this, cx| {
            let listed = look.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.start.listed = listed;
                this.load_hero(window, cx);
                cx.notify();
            });
        }));
    }

    /// Takes a project off the list. Its files stay.
    pub(super) fn forget_recent(&mut self, path: &Path, cx: &mut Context<Self>) {
        self.settings.recent.retain(|recent| recent != path);
        self.settings.glances.remove(path);
        self.menu_stamp = Default::default();
        self.save_settings_soon(cx);
        cx.notify();
    }
}

/// The year it is, but for the hours that the clock here is apart from Greenwich.
fn this_year() -> u64 {
    let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    1970 + since.unwrap_or_default().as_secs() / 31_556_952
}

/// A day such as "24 Dec", from "2026-12-24 14:32", with the year if it is another one.
pub(super) fn day(date: &str, this_year: u64) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let parts: Vec<&str> = date.split([' ', '-']).collect();
    let [year, month, day, ..] = parts[..] else {
        return date.to_owned();
    };
    let month = month.parse::<usize>().ok().and_then(|n| MONTHS.get(n.checked_sub(1)?));
    let day = day.trim_start_matches('0');
    match month {
        Some(month) if year.parse() == Ok(this_year) => format!("{day} {month}"),
        Some(month) => format!("{day} {month} {year}"),
        None => date.to_owned(),
    }
}
