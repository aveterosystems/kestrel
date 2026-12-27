//! A menu: its lines, what they lead to, opening it and choosing from it.

use std::{cell::Cell, rc::Rc};

use gpui::{Context, Pixels, Point, SharedString, Window};

use crate::{
    commands::{index, menus::menu_items},
    layout::Rect,
    overlays::{Overlay, OverlayContent},
    workspace::Workspace,
};

type MenuAction = Rc<dyn Fn(&mut Workspace, &mut Window, &mut Context<Workspace>)>;

/// A line in a menu. `None` in a list of them is a line between groups.
#[derive(Clone)]
pub(crate) struct MenuLine {
    pub(super) name: SharedString,
    pub(super) keys: String,
    pub(super) on: bool,
    /// `None` for one that cannot be used now.
    pub(super) act: Option<MenuAction>,
    pub(super) head: bool,
    pub(super) picture: Option<&'static str>,
    pub(super) under: Option<Rc<Under>>,
}

/// The lines beside a line that leads to more of them.
pub(super) struct Under {
    pub lines: Vec<Option<MenuLine>>,
    /// Where the line that leads to them was last drawn.
    pub at: Cell<Rect>,
}

/// The line whose own lines are open beside it, and the one of those that is pointed at.
#[derive(Clone, Copy)]
pub(super) struct Branch {
    pub row: usize,
    pub at_row: Option<usize>,
}

impl MenuLine {
    pub(crate) fn new(
        name: impl Into<SharedString>,
        act: impl Fn(&mut Workspace, &mut Window, &mut Context<Workspace>) + 'static,
    ) -> Self {
        Self {
            name: name.into(),
            keys: String::new(),
            on: false,
            act: Some(Rc::new(act)),
            head: false,
            picture: None,
            under: None,
        }
    }

    /// A line that opens more of them beside it. It cannot be used when none of them can.
    pub(crate) fn leading_to(name: impl Into<SharedString>, lines: Vec<Option<MenuLine>>) -> Self {
        let mut line = Self::new(name, |_, _, _| {});
        if !lines.iter().flatten().any(Self::can_be_used) {
            line.act = None;
        }
        let at = Cell::default();
        line.under = Some(Rc::new(Under { lines, at }));
        line
    }

    /// With a picture where others have their tick.
    pub(crate) fn picture(self, picture: &'static str) -> Self {
        Self {
            picture: Some(picture),
            ..self
        }
    }

    pub(crate) fn named(self, name: impl Into<SharedString>) -> Self {
        Self {
            name: name.into(),
            ..self
        }
    }

    pub(crate) fn can_be_used(&self) -> bool {
        self.act.is_some()
    }

    pub(crate) fn on(self, on: bool) -> Self {
        Self { on, ..self }
    }

    pub(crate) fn keys(self, keys: String) -> Self {
        Self { keys, ..self }
    }

    /// Says why something cannot be done now.
    pub(crate) fn cannot(why: impl Into<SharedString>) -> Self {
        Self {
            act: None,
            ..Self::new(why, |_, _, _| {})
        }
    }

    pub(crate) fn head(name: impl Into<SharedString>) -> Self {
        Self {
            act: None,
            head: true,
            ..Self::new(name, |_, _, _| {})
        }
    }
}

impl Workspace {
    /// Which menu of the bar is open.
    pub(crate) fn open_bar_menu(&self) -> Option<usize> {
        match &self.overlay {
            Some(Overlay {
                what: OverlayContent::Menu(_, bar),
                closing: None,
                ..
            }) => *bar,
            _ => None,
        }
    }

    pub(crate) fn open_menu_bar(&mut self, menu: usize, at: Rect, window: &mut Window, cx: &mut Context<Self>) {
        let list = menu_items(menu, self.menu_place())
            .iter()
            .filter(|id| self.has_command(id))
            .map(|id| self.command_item(id));
        let list = list.collect();
        self.open_overlay(OverlayContent::Menu(list, Some(menu)), at, window, cx);
    }

    pub(crate) fn open_recent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let list = self.settings.recent.iter().map(|p| {
            let path = p.clone();
            let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
            Some(MenuLine::new(name, move |this, window, cx| {
                this.open_file(path.clone(), window, cx)
            }))
        });
        let mut list: Vec<_> = list.collect();
        if list.is_empty() {
            list.push(Some(MenuLine::head("No recent projects")));
        }
        self.open_overlay(
            OverlayContent::Menu(list, None),
            Rect::new(16., 36., 0., 0.),
            window,
            cx,
        );
    }

    pub(crate) fn open_menu_at(
        &mut self,
        list: Vec<Option<MenuLine>>,
        x: f32,
        y: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_overlay(
            OverlayContent::Menu(list, None),
            Rect::new(x, y - 4., 0., 0.),
            window,
            cx,
        );
    }

    pub(crate) fn command_item(&self, id: &'static str) -> Option<MenuLine> {
        index(id)?;
        let mut item = MenuLine::new(self.command_title(id), move |this, window, cx| this.run(id, window, cx))
            .keys(self.keys.text(id))
            .on(self.is_ticked(id));
        if !self.is_available(id) {
            item.act = None;
        }
        Some(item)
    }

    /// Chooses a line of the menu, or `beside` it one of those that are open beside a line.
    pub(super) fn run_menu_line(&mut self, row: usize, beside: bool, window: &mut Window, cx: &mut Context<Self>) {
        // A menu that is fading out has been answered already: a click on it is meant for what is under it.
        let Some(overlay) = self.overlay.as_mut().filter(|o| o.closing.is_none()) else {
            return;
        };
        let Some(line) = overlay
            .menu_lines(beside)
            .and_then(|list| list.get(row).cloned().flatten())
        else {
            return;
        };
        if line.under.is_some() {
            overlay.branch = Some(Branch { row, at_row: None });
            return cx.notify();
        }
        if let Some(act) = line.act {
            self.close_overlay(window, cx);
            act(self, window, cx);
            cx.notify();
        }
    }
}

impl Overlay {
    /// The lines of the menu, or those that are open `beside` one of them.
    pub(super) fn menu_lines(&self, beside: bool) -> Option<&[Option<MenuLine>]> {
        let OverlayContent::Menu(list, _) = &self.what else {
            return None;
        };
        if !beside {
            return Some(list);
        }
        Some(&self.branch_line()?.lines)
    }

    /// What the line that is open leads to.
    pub(super) fn branch_line(&self) -> Option<&Under> {
        let line = self.menu_lines(false)?.get(self.branch?.row)?.as_ref()?;
        line.under.as_deref()
    }

    /// Whether the keyboard is on the lines beside the menu.
    pub(super) fn is_beside(&self) -> bool {
        self.branch.is_some_and(|branch| branch.at_row.is_some())
    }

    /// The line that is pointed at, in the menu or `beside` it.
    pub(super) fn row_mut(&mut self, beside: bool) -> &mut Option<usize> {
        match &mut self.branch {
            Some(branch) if beside => &mut branch.at_row,
            _ => &mut self.at_row,
        }
    }

    /// The pointer is on a line. One that leads to more opens them at once.
    pub(super) fn point_at(&mut self, row: usize, beside: bool, at: Point<Pixels>) {
        let before = std::mem::replace(&mut self.pointer, at);
        if beside {
            *self.row_mut(true) = Some(row);
            return;
        }
        // On its way to the lines that are open the pointer crosses others, which are not meant.
        let (along, down) = (f32::from(at.x - before.x), f32::from(at.y - before.y));
        let along = if self.opens_left { -along } else { along };
        if self.branch.is_some_and(|branch| branch.row != row) && along > 0. && down.abs() < 3. * along {
            return;
        }
        self.at_row = Some(row);
        let lines = self.menu_lines(false);
        let leads = lines
            .and_then(|list| list.get(row)?.as_ref())
            .is_some_and(|line| line.under.is_some());
        self.branch = leads.then_some(Branch { row, at_row: None });
    }
}
