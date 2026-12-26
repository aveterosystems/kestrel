//! Which classes nets are in and what puts them there, and moving them to another.

use std::sync::Arc;

use ecad_edit::NetEdit;
use ecad_model::{ClassSettings, Member, NetClasses, Why};
use ecad_text::unescape;
use gpui::Context;

use crate::{overlays::MenuLine, workspace::Workspace};

impl Workspace {
    /// The classes of the project to put nets in, with those marked that all of them are in now.
    pub(super) fn class_lines(&self, nets: &[Arc<str>]) -> Vec<Option<MenuLine>> {
        let settings = &self.design.board.net_settings;
        let known = NetClasses::new(settings.clone());
        let members: Vec<Vec<Member>> = nets.iter().map(|net| known.members_of(net)).collect();
        let is_in = |class: &Arc<str>, at: usize, of: &Vec<Member>| match at {
            0 => of.is_empty(),
            _ => of.iter().any(|member| member.class == *class),
        };
        let line = |(at, class): (usize, &ClassSettings)| {
            let (name, nets) = (class.values.name.clone(), nets.to_vec());
            let on = members.iter().all(|of| is_in(&name, at, of));
            let to = name.clone();
            let line = MenuLine::new(name.to_string(), move |this, _, cx| this.move_nets(&nets, &to, cx));
            Some(line.on(on))
        };
        let mut classes: Vec<_> = settings.classes.iter().enumerate().collect();
        // The default class first, and then as they count.
        classes[1..].sort_by_key(|(_, class)| (class.priority, &class.values.name));
        classes.into_iter().map(line).collect()
    }

    /// Puts nets in a class, and says so when something else puts them in another as well.
    pub(super) fn move_nets(&mut self, nets: &[Arc<str>], class: &Arc<str>, cx: &mut Context<Self>) {
        let edit = NetEdit::Move {
            nets: nets.to_vec(),
            class: class.clone(),
        };
        self.change_classes(edit, cx);
        if let Some(note) = self.still_elsewhere(nets, class).filter(|_| self.design.has_board) {
            self.flash(note, cx);
        }
    }

    /// What besides the project's own list of nets puts one in a class, with that class.
    pub(super) fn what_else_puts(&self, net: &str) -> Option<String> {
        let known = NetClasses::new(self.design.board.net_settings.clone());
        let member = known
            .members_of(net)
            .into_iter()
            .find(|member| member.why != Why::Name)?;
        let by = match &member.why {
            Why::Pattern(pattern) => format!("pattern {}", unescape(pattern)),
            _ => "schematic label".to_owned(),
        };
        Some(format!("{} by {by}", member.class))
    }

    /// The same of another class than nets were just put in, so that nobody thinks they are in that alone.
    fn still_elsewhere(&self, nets: &[Arc<str>], class: &Arc<str>) -> Option<String> {
        let mut known = NetClasses::new(self.design.board.net_settings.clone());
        let is_other = |member: &Member| member.class != *class && member.why != Why::Name;
        let mut others = nets.iter().filter_map(|net| {
            let member = known.members_of(net).into_iter().find(is_other)?;
            Some((net, member))
        });
        let (net, member) = others.next()?;
        let count = 1 + others.count();
        if nets.len() > 1 {
            let are = if count == 1 { "net is" } else { "nets are" };
            return Some(format!("{count} {are} in another class too, by pattern or label."));
        }
        let first = known.of(net).name.split(", ").next() != Some(&**class);
        let comes_first = if first { ", which comes first" } else { "" };
        let who = in_words(&member.why);
        Some(format!("{who} puts it in {} too{comes_first}.", member.class))
    }
}

fn in_words(why: &Why) -> String {
    match why {
        Why::Label => "A label on the schematic".to_owned(),
        Why::Name => "Its name".to_owned(),
        Why::Pattern(pattern) => format!("Pattern {}", unescape(pattern)),
    }
}
