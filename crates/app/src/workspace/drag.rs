//! Whatever is being dragged: a gap, a panel, a drawing's name, or something on a drawing.

use gpui::{
    Context, CursorStyle, HitboxBehavior, IntoElement, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, Styled, Window, canvas,
};

use crate::{
    bom::TitleDrag,
    drawings::DrawingId,
    layout::{DropMove, DropSpot, Frame, Gap, Layout, Panel, Side},
    workspace::Workspace,
};

/// What is being dragged.
pub(crate) enum Drag {
    Gap {
        gap: Gap,
        from: Point<Pixels>,
        layout: Box<Layout>,
        frame: Box<Frame>,
    },
    Panel {
        panel: Panel,
        /// What the pointer carries: the panel's name, or that of one of the tables.
        name: &'static str,
        from: Point<Pixels>,
        at: Option<Point<Pixels>>,
        drop: Option<DropSpot>,
    },
    /// A drawing carried by its name, to swap the two over.
    Pane {
        second: bool,
        from: Point<Pixels>,
        at: Option<Point<Pixels>>,
    },
    /// A title over the bill of materials, or its edge.
    Title {
        what: TitleDrag,
        from: Point<Pixels>,
        at: Option<Point<Pixels>>,
    },
    /// A press on a drawing, with whether it adds to the selection or means the net and not the part.
    Drawing {
        drawing: DrawingId,
        button: MouseButton,
        from: Point<Pixels>,
        last: Point<Pixels>,
        moved: bool,
        add: bool,
        net: bool,
    },
}

impl Drag {
    fn button(&self) -> MouseButton {
        match self {
            Self::Drawing { button, .. } => *button,
            _ => MouseButton::Left,
        }
    }
}

impl Workspace {
    fn drag_to(&mut self, at: Point<Pixels>, modifiers: Modifiers, cx: &mut Context<Self>) {
        let far = |from: &Point<Pixels>| {
            let d = at - *from;
            f32::from(d.x).hypot(f32::from(d.y)) >= 7.
        };
        let (x, y) = (f32::from(at.x), f32::from(at.y));
        match &mut self.drag {
            Some(Drag::Gap {
                gap,
                from,
                layout,
                frame,
            }) => {
                let d = at - *from;
                self.settings.layout = layout.resized(*gap, frame, d.x.into(), d.y.into());
                self.sliding.moving = None;
            }
            Some(Drag::Panel {
                panel,
                from,
                at: now,
                drop,
                ..
            }) => {
                if now.is_none() && !far(from) {
                    return;
                }
                *now = Some(at);
                *drop = self
                    .settings
                    .layout
                    .spot(*panel, &self.frame, &self.strip_places.borrow(), x, y);
            }
            Some(Drag::Pane { from, at: now, .. }) => {
                if now.is_none() && !far(from) {
                    return;
                }
                *now = Some(at);
            }
            Some(Drag::Title { what, from, at: now }) => {
                let is_edge = matches!(what, TitleDrag::Edge { .. });
                if now.is_none() && !is_edge && !far(from) {
                    return;
                }
                self.drag_title(at);
            }
            Some(Drag::Drawing { .. }) => return self.drawing_dragged(at, modifiers, cx),
            None => return,
        }
        cx.notify();
    }

    pub(crate) fn end_drag(&mut self, land: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !land && self.in_library_editor() && matches!(self.drag, Some(Drag::Drawing { .. })) {
            self.drag = None;
            return self.library_drag_cancelled(cx);
        }
        match self.drag.take() {
            Some(Drag::Gap { layout, .. }) => {
                if !land {
                    self.settings.layout = *layout;
                }
                self.save_settings_soon(cx);
            }
            Some(Drag::Panel {
                panel,
                name,
                drop: Some(d),
                at: Some(_),
                ..
            }) if land => {
                self.sliding.drops[panel as usize] += 1;
                self.change_layout(cx, |l| l.apply(panel, d.go));
                let note = match d.go {
                    DropMove::To(s, _) => Some(format!("{name} moved to the {}.", s.name())),
                    DropMove::Join(to) => Some(format!("{name} is now a tab beside {}.", to.title())),
                    DropMove::Stay => None,
                };
                // Seen by everyone else, so only told to a screen reader through the toast.
                if let Some(n) = note.filter(|_| cx.reduce_motion()) {
                    self.flash(n, cx);
                }
            }
            Some(Drag::Pane {
                second, at: Some(at), ..
            }) if land => {
                let other = self.sliding.drawn.panes[usize::from(!second)];
                if other.contains(at.x.into(), at.y.into()) {
                    self.change_layout(cx, |l| {
                        l.swap = !l.swap;
                        l.split = 1. - l.split;
                    });
                }
            }
            Some(Drag::Title { what, at: Some(_), .. }) => self.drop_title(what, land, cx),
            Some(Drag::Drawing { .. }) if self.is_held() => {
                if land {
                    self.land(cx);
                } else {
                    self.put_back(cx);
                }
            }
            Some(d @ Drag::Drawing { .. }) if land => self.drawing_released(d, window, cx),
            Some(Drag::Drawing { .. }) => {
                // A corner that was on its way stays where it was.
                self.outlines.end_drag();
                self.sheet_shapes.end_drag();
            }
            _ => {}
        }
        cx.notify();
    }

    /// Follows the pointer anywhere in the window while something is dragged.
    pub(super) fn drag_layer(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let held = self.drag.as_ref()?.button();
        let (style, block) = match self.drag.as_ref()? {
            Drag::Drawing { button, moved, .. } => {
                let pans = *moved && *button != MouseButton::Left;
                (CursorStyle::ClosedHand, pans)
            }
            Drag::Gap { gap, .. } => {
                let flat = match gap {
                    Gap::Side(s) => *s == Side::Bottom,
                    Gap::Panel(p) => self.settings.layout.side_of(*p) != Side::Bottom,
                    Gap::Split => self.settings.layout.stack,
                };
                (
                    if flat {
                        CursorStyle::ResizeUpDown
                    } else {
                        CursorStyle::ResizeLeftRight
                    },
                    true,
                )
            }
            Drag::Title {
                what: TitleDrag::Edge { .. },
                ..
            } => (CursorStyle::ResizeLeftRight, true),
            Drag::Title { at, .. } | Drag::Panel { at, .. } | Drag::Pane { at, .. } => {
                (CursorStyle::ClosedHand, at.is_some())
            }
        };
        let view = cx.entity();
        Some(
            canvas(
                // Blocks the buttons under it only once the drag has begun, so a click still counts.
                move |b, window, _| block.then(|| window.insert_hitbox(b, HitboxBehavior::BlockMouse)),
                move |_, hit, window, _| {
                    if hit.is_some() {
                        window.set_window_cursor_style(style);
                    }
                    let up = view.clone();
                    window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                        if phase.capture() {
                            view.update(cx, |this, cx| {
                                if e.pressed_button == Some(held) {
                                    this.drag_to(e.position, e.modifiers, cx);
                                } else {
                                    // The button came up outside the window.
                                    this.end_drag(false, window, cx);
                                }
                            });
                        }
                    });
                    let pressed = up.clone();
                    window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
                        // The other button gives up what this one drags.
                        if phase.capture() && e.button == MouseButton::Right && held == MouseButton::Left {
                            let given_up = pressed.update(cx, |this, cx| {
                                let held = this.is_held();
                                if held {
                                    this.end_drag(false, window, cx);
                                }
                                held
                            });
                            if given_up {
                                cx.stop_propagation();
                            }
                        }
                    });
                    window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
                        if phase.capture() && e.button == held {
                            up.update(cx, |this, cx| this.end_drag(true, window, cx));
                        }
                    });
                },
            )
            .absolute()
            .size_full(),
        )
    }
}
