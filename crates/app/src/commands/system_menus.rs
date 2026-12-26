//! The menu bar the system draws, which only a Mac has.

use gpui::{Action, Context, Menu, MenuItem};

use crate::{
    commands::{
        COMMANDS, OpenRecent, Place, Run, index,
        menus::{MENUS, menu_items},
    },
    keys::show,
    workspace::Workspace,
};

/// Stands in for a command that cannot be used now. The Mac menu bar greys out what nothing
/// answers, and only that.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = app, no_json)]
struct Unready {
    id: &'static str,
}

impl Workspace {
    /// Hands the menus to the system again when a tick, a shortcut or the view has changed.
    pub(crate) fn update_system_menus(&mut self, cx: &mut Context<Self>) {
        if self.own_menus && !cfg!(target_os = "macos") {
            return;
        }
        let place = self.menu_place();
        let mut stamp = vec![
            place == Place::Schematic,
            place == Place::Footprint,
            place == Place::Symbol,
        ];
        let mut names = String::new();
        for (m, _) in MENUS.iter().enumerate() {
            for id in menu_items(m, place) {
                stamp.extend([self.is_ticked(id), self.is_available(id)]);
                names += &self.command_title(id);
            }
        }
        let stamp = (stamp, names);
        if stamp == self.menu_stamp {
            return;
        }
        self.menu_stamp = stamp;
        let menus = MENUS.iter().enumerate().map(|(m, (name, _))| {
            let mut items: Vec<MenuItem> = menu_items(m, place)
                .iter()
                .filter(|id| self.has_command(id))
                .map(|id| self.system_menu_line(id))
                .collect();
            if m == 0 && cfg!(target_os = "macos") {
                let services = MenuItem::os_submenu("Services", gpui::SystemMenuType::Services);
                let at = items.len().saturating_sub(1);
                items.splice(at..at, [services, MenuItem::separator()]);
            }
            Menu::new(*name).items(items)
        });
        let menus: Vec<Menu> = menus.collect();
        cx.set_menus(menus);
    }

    fn system_menu_line(&self, id: &'static str) -> MenuItem {
        let Some(c) = index(id).map(|i| &COMMANDS[i]) else {
            return MenuItem::separator();
        };
        if id == "recent" {
            let files = self.settings.recent.iter().map(|p| {
                let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
                MenuItem::action(name, OpenRecent { path: p.clone() })
            });
            return MenuItem::submenu(
                Menu::new(c.title)
                    .items(files)
                    .disabled(self.settings.recent.is_empty()),
            );
        }
        // The system can only show a key it can press itself, so pairs and plain letters go in the
        // name.
        let first = self.keys.of(id).first();
        let can = self.is_available(id);
        let native = can && first.is_some_and(|k| self.keys.native().iter().any(|(i, _)| *i == id) && !k.contains(' '));
        let title = self.command_title(id);
        let name = match first {
            Some(k) if !native => format!("{title}   ({})", show(k)),
            _ => title.to_string(),
        };
        let name = if id == "about" || id == "quit" {
            format!("{} {}", c.title, crate::NAME)
        } else {
            name
        };
        let item = if can {
            MenuItem::action(name, Run { id })
        } else {
            MenuItem::action(name, Unready { id })
        };
        item.checked(self.is_ticked(id)).disabled(!can)
    }
}
