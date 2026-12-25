//! The gaps between areas, which can be dragged to give one more room.

use gpui::{
    Bounds, Context, CursorStyle, HitboxBehavior, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    ParentElement, Role, Styled, canvas, fill, point, prelude::*, px, size,
};
use gpui_base::motion::Easing;

use crate::{
    layout::{Gap, Rect},
    widgets::{POP, eased, place},
    workspace::{Drag, Workspace},
};

impl Workspace {
    /// A gap between panels. It resizes by drag and by the arrow keys, and a double-click puts it
    /// back.
    pub(crate) fn gap_handle(&self, gap: Gap, rect: Rect, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = &self.theme;
        let tall = rect.h > rect.w;
        let held = matches!(self.drag, Some(Drag::Gap { gap: g, .. }) if g == gap);
        let (grip, act) = (theme.ink3, theme.act);
        // Two drawings share one panel, so a line parts them where panels have a gap.
        let line = (gap == Gap::Split).then_some(theme.line);
        let name = match gap {
            Gap::Side(s) => format!("Resize the {} side", s.name()),
            Gap::Panel(p) => format!("Resize {}", p.title()),
            Gap::Split => "Resize the two drawings".to_owned(),
        };
        let id = match gap {
            Gap::Side(s) => s as usize,
            Gap::Panel(p) => 10 + p as usize,
            Gap::Split => 20,
        };
        let wider = if tall {
            Rect::new(rect.x - 2., rect.y, rect.w + 4., rect.h)
        } else {
            Rect::new(rect.x, rect.y - 2., rect.w, rect.h + 4.)
        };
        place(wider)
            .id(("gap", id))
            .role(Role::Splitter)
            .aria_label(name)
            .tab_index(0)
            .rounded(px(4.))
            .cursor(if tall {
                CursorStyle::ResizeLeftRight
            } else {
                CursorStyle::ResizeUpDown
            })
            .hover(|s| s)
            .focus_visible(move |s| s.bg(act))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if e.click_count == 2 {
                        this.drag = None;
                        this.change_layout(cx, |l| l.reset(gap));
                        return;
                    }
                    this.drag = Some(Drag::Gap {
                        gap,
                        from: e.position,
                        layout: Box::new(this.settings.layout.clone()),
                        frame: Box::new(this.frame.clone()),
                    });
                    cx.notify();
                }),
            )
            .on_key_down(cx.listener(move |this, e: &KeyDownEvent, _, cx| {
                let (x, y) = match e.keystroke.key.as_str() {
                    "left" => (-16., 0.),
                    "right" => (16., 0.),
                    "up" => (0., -16.),
                    "down" => (0., 16.),
                    _ => return,
                };
                cx.stop_propagation();
                this.settings.layout = this.settings.layout.resized(gap, &this.frame, x, y);
                this.save_settings_soon(cx);
                cx.notify();
            }))
            .child(
                canvas(
                    |b, window, _| window.insert_hitbox(b, HitboxBehavior::Normal),
                    move |b, hit, window, cx| {
                        if let Some(line) = line {
                            let s = if tall {
                                size(px(1.), b.size.height)
                            } else {
                                size(b.size.width, px(1.))
                            };
                            let mid = Bounds::new(b.center() - point(s.width / 2., s.height / 2.), s);
                            window.paint_quad(fill(mid, line));
                        }
                        let on = f32::from(u8::from(held || hit.is_hovered(window)));
                        let a = eased("shade", on, 160, Easing::EaseOut, window, cx);
                        let long = 32. * (0.4 + 0.6 * eased("size", on, 280, POP, window, cx));
                        if a <= 0. {
                            return;
                        }
                        let s = if tall {
                            size(px(3.), px(long))
                        } else {
                            size(px(long), px(3.))
                        };
                        let bar = Bounds::new(b.center() - point(s.width / 2., s.height / 2.), s);
                        let ink = if held { act } else { grip };
                        window.paint_quad(fill(bar, ink.opacity(a)).corner_radii(px(3.)));
                    },
                )
                .size_full(),
            )
    }
}
