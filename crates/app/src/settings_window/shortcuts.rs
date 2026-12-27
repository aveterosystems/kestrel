//! The page of shortcuts, and giving a command new keys.

use std::collections::BTreeSet;

use gpui::{Context, Div, FontWeight, Styled, Task, Window, div, prelude::*, px};

use crate::{
    commands::{
        COMMANDS, Command, Place, index,
        menus::{MENUS, menu_items},
    },
    keys::{KeySet, Keys, show},
    widgets::{Seg, button, choice, field, follows, heading, ms, press, quiet, seg, wash},
    workspace::Workspace,
};

/// Below this width of the program's window there is room for one column.
const NARROW: f32 = 860.;

/// New keys on their way in for a command.
pub(crate) struct ShortcutCapture {
    pub id: &'static str,
    got: Vec<String>,
    timer: Option<Task<()>>,
}

impl Workspace {
    /// One key or a pair. Backspace clears the shortcut and Escape leaves it alone.
    pub(crate) fn capture_key(&mut self, chord: Option<String>, cx: &mut Context<Self>) {
        let (Some(c), Some(chord)) = (&mut self.capture, chord) else {
            return;
        };
        let id = c.id;
        if c.got.is_empty() && (chord == "Escape" || chord == "Backspace") {
            self.capture = None;
            if chord == "Backspace" {
                self.change_shortcut(id, "", cx);
            }
            cx.notify();
            return;
        }
        c.got.push(chord);
        if c.got.len() == 2 {
            self.finish_capture(cx);
        } else {
            c.timer = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(ms(900)).await;
                let _ = this.update(cx, |this, cx| this.finish_capture(cx));
            }));
        }
        cx.notify();
    }

    /// Takes the keys that were pressed so far, also when the page is left before a second one could have come.
    pub(crate) fn finish_capture(&mut self, cx: &mut Context<Self>) {
        if let Some(capture) = self.capture.take().filter(|capture| !capture.got.is_empty()) {
            self.change_shortcut(capture.id, &capture.got.join(" "), cx);
        }
    }

    pub(super) fn shortcuts_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let theme = self.theme.clone();
        let ask = self.inputs.keys.read(cx).value().trim().to_lowercase();
        let columns = if f32::from(window.viewport_size().width) < NARROW {
            1
        } else {
            2
        };

        // Room at the left for the key buttons, which start a little before the text.
        let mut body = div().pl(px(7.)).pr(px(4.)).pb(px(24.));
        let groups = self.shortcut_groups(&ask);
        let none = groups.is_empty();
        for (name, list) in groups {
            body = body.child(heading(name));
            for row in list.chunks(columns) {
                body = body.child(
                    div()
                        .flex()
                        .gap(px(20.))
                        .mb(px(3.))
                        .children(row.iter().map(|c| self.shortcut_row(c, cx)))
                        .children((row.len()..columns).map(|_| div().flex_1())),
                );
            }
        }
        if none {
            body = body.child(div().mt(px(16.)).text_color(theme.ink3).child("No shortcut matches."));
        }
        let own = !self.keys.own().is_empty();
        let body = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .pl(px(20.))
            .pr(px(20.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .mb(px(8.))
                    .child(
                        field(&self.inputs.keys, &theme, window, cx)
                            .h(px(30.))
                            .flex_1()
                            .min_w_0(),
                    )
                    .child(div().text_color(theme.ink3).child("Shortcuts from"))
                    .child(self.key_sets(cx))
                    .when(own, |s| {
                        s.child(
                            button("resetkeys", "Reset all", &theme).on_click(cx.listener(|this, _, _, cx| {
                                this.keys.reset_all();
                                this.keys_changed(cx);
                                this.flash("Shortcuts reset.", cx);
                            })),
                        )
                    }),
            )
            .child(div().text_color(theme.ink2).child(
                "Click a shortcut to change it. Backspace clears it. Press the first key of a sequence, such as \
                    P, to see what can follow.",
            ))
            .child(follows(
                div().id("shortcuts").flex_1().min_h_0().overflow_y_scroll().ml(px(-7.)),
                &self.scroll("settings"),
                body,
            ));
        div().flex().flex_col().child(body)
    }

    /// The commands under each menu that match, then those in none. Each is listed once.
    pub(super) fn shortcut_groups(&self, ask: &str) -> Vec<(&'static str, Vec<&'static Command>)> {
        let mut seen = BTreeSet::new();
        let menus = MENUS.iter().enumerate();
        let menus = menus.map(|(i, m)| {
            (
                m.0,
                [Place::Board, Place::Schematic, Place::Footprint, Place::Symbol]
                    .map(|place| menu_items(i, place))
                    .concat(),
            )
        });
        let every = COMMANDS.iter().map(|c| c.id).collect();
        let groups = menus.chain([("Everything else", every)]).map(|(name, ids)| {
            let list: Vec<_> = ids
                .into_iter()
                .filter_map(|id| index(id).map(|i| &COMMANDS[i]))
                .filter(|c| c.ready && self.has_command(c.id) && seen.insert(c.id))
                .filter(|c| self.shortcut_matches(c, ask))
                .collect();
            (name, list)
        });
        groups.filter(|(_, list)| !list.is_empty()).collect()
    }

    /// Whether a command has this in its name, or keys that start with it.
    fn shortcut_matches(&self, command: &Command, ask: &str) -> bool {
        let mut keys = self.keys.of(command.id).iter();
        ask.is_empty()
            || command.title.to_lowercase().contains(ask)
            || keys.any(|k| k.to_lowercase().starts_with(ask) || show(k).to_lowercase() == ask)
    }

    /// Chooses the program whose keys to start from.
    fn key_sets(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let on = KeySet::ALL.iter().position(|s| *s == self.settings.key_set);
        seg(
            "sets",
            Seg::Plain,
            KeySet::ALL.iter().map(|s| choice(s.title())).collect(),
            on,
            &self.theme,
            cx,
            |this, i, _, cx| {
                this.settings.key_set = KeySet::ALL[i];
                this.keys = Keys::new(this.settings.key_set, this.settings.keys.clone());
                this.keys_changed(cx);
            },
        )
        .aria_label("Shortcuts from")
    }

    fn shortcut_row(&self, command: &'static Command, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let id = command.id;
        let waiting = self.capture.as_ref().filter(|w| w.id == id);
        let text = match waiting {
            Some(w) if w.got.is_empty() => "Press keys".to_owned(),
            Some(w) => show(&w.got.join(" ")),
            None => self.keys.text(id),
        };
        let (wait, unset) = (waiting.is_some(), text.is_empty());
        let over = theme.gold_text;
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .gap(px(10.))
            .line_height(px(19.))
            .child(
                div().w(px(104.)).flex_none().child(
                    press(
                        ("key", index(id).unwrap_or(0)),
                        format!("Keys for {}: {text}", command.title),
                        theme,
                    )
                    .max_w_full()
                    .w_auto()
                    .ml(px(-7.))
                    .px(px(7.))
                    .rounded(px(6.))
                    .font_weight(if unset {
                        FontWeight::NORMAL
                    } else {
                        FontWeight::SEMIBOLD
                    })
                    .when(unset, |s| s.text_color(theme.ink3))
                    .when(wait, |s| s.bg(theme.raised).text_color(theme.gold_text))
                    .hover(move |s| s.text_color(over))
                    .child(wash(theme.raised, 6.))
                    .child(div().relative().child(if unset { "Set".to_owned() } else { text }))
                    .debug_selector(move || format!("keys {id}"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.finish_capture(cx);
                        this.capture = Some(ShortcutCapture {
                            id,
                            got: vec![],
                            timer: None,
                        });
                        cx.notify();
                    })),
                ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .text_color(theme.ink2)
                    .child(div().min_w_0().child(command.title))
                    .when(self.keys.own().contains_key(id), |s| {
                        s.child(
                            quiet(("unkey", index(id).unwrap_or(0)), "Reset", false, theme)
                                .h(px(19.))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.keys.reset(id);
                                    this.keys_changed(cx);
                                })),
                        )
                    }),
            )
    }
}
