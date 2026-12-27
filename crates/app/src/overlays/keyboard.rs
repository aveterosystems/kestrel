//! The keys that work while a menu or the palette is open.

use gpui::{Context, FontWeight, Keystroke, ScrollStrategy, TextRun, Window, px};

use crate::{
    commands::menus::MENUS,
    layout::Rect,
    overlays::{MenuLine, Overlay, OverlayContent, menu::Branch},
    workspace::Workspace,
};

impl Workspace {
    /// True when the key was used here.
    pub(crate) fn overlay_key(&mut self, keystroke: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let shows_parts = matches!(self.overlay.as_ref().map(|o| &o.what), Some(OverlayContent::Parts));
        if shows_parts && self.parts_key(keystroke, window, cx) {
            return true;
        }
        let Some(overlay) = &self.overlay else { return false };
        if keystroke.key == "escape" {
            self.close_overlay(window, cx);
            return true;
        }
        match overlay.what {
            OverlayContent::Menu(_, bar) => self.menu_key(keystroke, bar, window, cx),
            OverlayContent::Palette(_) => self.palette_key(keystroke, window, cx),
            OverlayContent::Footprints => self.footprints_key(keystroke, cx),
            OverlayContent::Update => self.update_key(&keystroke.key, window, cx),
            OverlayContent::Page
                if matches!(&*keystroke.key, "left" | "right") && !self.is_in_document_box(window, cx) =>
            {
                self.turn_page(keystroke.key == "right", cx);
                true
            }
            // With the keyboard on a button, that is what Enter presses.
            OverlayContent::Export if keystroke.key == "enter" && overlay.focus.is_focused(window) => {
                self.export_main(window, cx);
                true
            }
            _ => false,
        }
    }

    /// `bar` is the menu's place in the bar of menus, if it is one of those.
    fn menu_key(
        &mut self,
        keystroke: &Keystroke,
        bar: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        match keystroke.key.as_str() {
            "down" => self.menu_step(1),
            "up" => self.menu_step(-1),
            "tab" => self.close_overlay(window, cx),
            "home" | "end" => {
                if let Some(overlay) = &mut self.overlay {
                    let beside = overlay.is_beside();
                    let list = overlay.menu_lines(beside).unwrap_or_default();
                    let row = match &*keystroke.key {
                        "home" => usable(list).next(),
                        _ => usable(list).last(),
                    };
                    if let Some(row) = row {
                        overlay.go_to_row(beside, row);
                    }
                }
            }
            "enter" | "space" => {
                if self.step_into_branch() {
                    return true;
                }
                let Some(overlay) = &mut self.overlay else { return true };
                let beside = overlay.is_beside();
                if let Some(row) = *overlay.row_mut(beside) {
                    self.run_menu_line(row, beside, window, cx);
                }
            }
            "right" if self.step_into_branch() => {}
            "left" if self.overlay.as_ref().is_some_and(Overlay::is_beside) => {
                if let Some(overlay) = &mut self.overlay {
                    overlay.branch = None;
                }
            }
            "left" | "right" => {
                if let Some(b) = bar {
                    let n = MENUS.len();
                    let to = if keystroke.key == "left" { b + n - 1 } else { b + 1 } % n;
                    // Where that menu's own button is, is only known to the button, so it
                    // opens a step along from here until the pointer moves.
                    let at = self.bar_menu_place(to, window);
                    self.open_menu_bar(to, at, window, cx);
                    self.menu_step(1);
                }
            }
            _ if is_system(keystroke) => return false,
            // A line numbered with this key runs at once, as the layers a via may go to do.
            key if key.chars().all(|c| c.is_ascii_digit()) && self.menu_line_with_key(key).is_some() => {
                if let Some(r) = self.menu_line_with_key(key) {
                    self.run_menu_line(r, false, window, cx);
                }
            }
            letter if letter.chars().count() == 1 => self.menu_letter(letter),
            _ => {}
        }
        cx.notify();
        true
    }

    fn palette_key(&mut self, keystroke: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(over) = &mut self.overlay else { return false };
        let n = over.found.len();
        let by = match keystroke.key.as_str() {
            "down" => 1,
            "up" => n.saturating_sub(1),
            "k" if is_system(keystroke) => {
                self.close_overlay(window, cx);
                return true;
            }
            _ => return false,
        };
        if n > 0 {
            let to = (over.at_row.unwrap_or(0) + by) % n;
            over.at_row = Some(to);
            over.scroll.scroll_to_item(to, ScrollStrategy::Nearest);
            cx.notify();
        }
        true
    }

    /// A letter goes to the next line that starts with it.
    fn menu_line_with_key(&self, key: &str) -> Option<usize> {
        let Some(Overlay {
            what: OverlayContent::Menu(list, _),
            ..
        }) = &self.overlay
        else {
            return None;
        };
        let is_it = |line: &MenuLine| line.act.is_some() && line.keys.eq_ignore_ascii_case(key);
        list.iter().position(|line| line.as_ref().is_some_and(is_it))
    }

    /// Goes to the first of the lines that the chosen one leads to. False when it leads to none.
    fn step_into_branch(&mut self) -> bool {
        let Some(overlay) = self.overlay.as_mut().filter(|o| !o.is_beside()) else {
            return false;
        };
        let Some(row) = overlay.at_row else { return false };
        let before = overlay.branch.replace(Branch { row, at_row: None });
        let first = overlay.menu_lines(true).and_then(|list| usable(list).next());
        if first.is_none() {
            overlay.branch = before;
            return false;
        }
        overlay.branch = Some(Branch { row, at_row: first });
        true
    }

    fn menu_letter(&mut self, letter: &str) {
        let Some(overlay) = &mut self.overlay else { return };
        let beside = overlay.is_beside();
        let from = overlay.row_mut(beside).map_or(0, |row| row + 1);
        let letter = letter.to_lowercase();
        let Some(list) = overlay.menu_lines(beside) else { return };
        let starts = |line: &MenuLine| line.act.is_some() && line.name.to_lowercase().starts_with(&letter);
        let mut rows = (from..list.len()).chain(0..from.min(list.len()));
        if let Some(hit) = rows.find(|i| list[*i].as_ref().is_some_and(starts)) {
            overlay.go_to_row(beside, hit);
        }
    }

    pub(super) fn menu_step(&mut self, by: isize) {
        let Some(overlay) = &mut self.overlay else { return };
        let beside = overlay.is_beside();
        let now = *overlay.row_mut(beside);
        let Some(list) = overlay.menu_lines(beside) else { return };
        let usable: Vec<usize> = usable(list).collect();
        let n = usable.len() as isize;
        if n == 0 {
            return;
        }
        let k = now.and_then(|r| usable.iter().position(|u| *u == r));
        let k = k.map_or(if by > 0 { 0 } else { n - 1 }, |k| (k as isize + by).rem_euclid(n));
        overlay.go_to_row(beside, usable[k as usize]);
    }

    fn bar_menu_place(&self, menu: usize, window: &mut Window) -> Rect {
        let style = window.text_style();
        let font = style.font();
        let wide = |i: usize, name: &str| {
            let mut font = font.clone();
            if i == 0 {
                font.weight = FontWeight::SEMIBOLD;
            }
            let run = TextRun {
                len: name.len(),
                font,
                ..Default::default()
            };
            let line = window
                .text_system()
                .shape_line(name.to_owned().into(), px(12.5), &[run], None);
            f32::from(line.width) + 14.
        };
        let start = if cfg!(target_os = "macos") { 86. } else { 8. };
        let x = start + (0..menu).map(|i| wide(i, MENUS[i].0)).sum::<f32>();
        Rect::new(x, 9., wide(menu, MENUS[menu].0), 24.)
    }
}

/// The lines that can be chosen now.
fn usable(list: &[Option<MenuLine>]) -> impl Iterator<Item = usize> {
    let can = |line: &Option<MenuLine>| line.as_ref().is_some_and(|line| line.act.is_some());
    list.iter()
        .enumerate()
        .filter(move |(_, line)| can(line))
        .map(|(row, _)| row)
}

impl Overlay {
    /// The keyboard goes to a line. What another one had open beside it shuts.
    fn go_to_row(&mut self, beside: bool, row: usize) {
        if !beside {
            self.branch = None;
        }
        *self.row_mut(beside) = Some(row);
    }
}

/// The system's own shortcuts, such as quit, still work while something is open.
fn is_system(keystroke: &Keystroke) -> bool {
    keystroke.modifiers.platform || keystroke.modifiers.control
}
