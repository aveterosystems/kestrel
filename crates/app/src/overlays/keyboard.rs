//! The keys that work while a menu or the palette is open.

use gpui::{Context, FontWeight, Keystroke, ScrollStrategy, Window, px};

use crate::{
    commands::menus::MENUS,
    layout::Rect,
    overlays::{Overlay, OverlayContent},
    workspace::Workspace,
};

impl Workspace {
    pub fn overlay_key(&mut self, keystroke: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(over) = &mut self.overlay else { return false };
        if keystroke.key == "escape" {
            self.close_overlay(window, cx);
            return true;
        }
        // The system's own shortcuts, such as quit, still work.
        let system = keystroke.modifiers.platform || keystroke.modifiers.control;
        match &over.what {
            OverlayContent::Menu(list, bar) => {
                let (bar, row, len) = (*bar, over.at_row, list.len());
                match keystroke.key.as_str() {
                    "down" => self.menu_step(1),
                    "up" => self.menu_step(-1),
                    "tab" => self.close_overlay(window, cx),
                    "home" | "end" => {
                        over.at_row = None;
                        self.menu_step(if keystroke.key == "home" { 1 } else { -1 });
                    }
                    "enter" | "space" => {
                        if let Some(r) = row {
                            self.run_menu_line(r, window, cx);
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
                    _ if system => return false,
                    // A letter goes to the next line that starts with it.
                    c if c.chars().count() == 1 => {
                        let from = row.map_or(0, |r| r + 1);
                        let hit = (from..len).chain(0..from).find(|i| {
                            list[*i].as_ref().is_some_and(|x| {
                                x.act.is_some() && x.name.to_lowercase().starts_with(&keystroke.key.to_lowercase())
                            })
                        });
                        if hit.is_some() {
                            over.at_row = hit;
                        }
                    }
                    _ => {}
                }
                cx.notify();
                true
            }
            OverlayContent::Palette(_) => {
                let n = over.found.len();
                let by = match keystroke.key.as_str() {
                    "down" => 1,
                    "up" => n.saturating_sub(1),
                    "k" if system => {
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
            _ => false,
        }
    }

    pub(super) fn menu_step(&mut self, by: isize) {
        let Some(Overlay {
            what: OverlayContent::Menu(list, _),
            at_row,
            ..
        }) = &mut self.overlay
        else {
            return;
        };
        let usable: Vec<usize> = (0..list.len())
            .filter(|i| list[*i].as_ref().is_some_and(|x| x.act.is_some()))
            .collect();
        let n = usable.len() as isize;
        if n == 0 {
            return;
        }
        let k = at_row.and_then(|r| usable.iter().position(|u| *u == r));
        let k = k.map_or(if by > 0 { 0 } else { n - 1 }, |k| (k as isize + by).rem_euclid(n));
        *at_row = Some(usable[k as usize]);
    }

    fn bar_menu_place(&self, menu: usize, window: &mut Window) -> Rect {
        let style = window.text_style();
        let font = style.font();
        let wide = |i: usize, name: &str| {
            let mut font = font.clone();
            if i == 0 {
                font.weight = FontWeight::SEMIBOLD;
            }
            let run = gpui::TextRun {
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
