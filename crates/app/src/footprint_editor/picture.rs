//! The footprint as a small board on the board's own canvas: its pads and properties stay in the footprint, and its
//! drawings and texts are the board's own, so that each can be picked by itself.

use std::sync::Arc;

use ecad_edit::footprint::{Command, Item};
use ecad_model::{Board, Footprint, Layer, LayerId, LayerKind, Net, Placement, Point, Rect, Side, mm};
use ecad_render::{Grid, Item as Drawn, Mark, Scene, Tone};
use gpui::{App, AppContext, Context};

use crate::{drawings::board::EditedLook, footprint_editor::FootprintEditor, workspace::Workspace};

/// The footprint on a board of its own, at the origin.
pub(super) fn board_of(footprint: &Footprint, layers: Arc<Vec<Layer>>) -> Board {
    let mut part = footprint.clone();
    part.place = Placement::default();
    part.side = Side::Top;
    // Shapes go to the board so each can be picked by itself. Texts stay, so `${REFERENCE}` is the footprint's.
    let shapes = std::mem::take(&mut part.shapes);
    Board {
        thickness: mm(1.6),
        layers,
        nets: Arc::new(vec![Net::default()]),
        classes: Arc::new(vec![Default::default()]),
        shapes: Arc::new(shapes),
        footprints: Arc::new(vec![Arc::new(part)]),
        ..Default::default()
    }
}

/// What a thing picked on the canvas is in the footprint.
pub(super) fn item_of(drawn: Drawn) -> Option<Item> {
    Some(match drawn {
        Drawn::Pad(0, k) => Item::Pad(k),
        Drawn::Property(0, k) => Item::Property(k),
        Drawn::Shape(n) => Item::Shape(n),
        Drawn::PartText(0, k) => Item::Text(k),
        _ => return None,
    })
}

/// How a thing of the footprint is drawn.
pub(super) fn drawn_as(item: Item) -> Drawn {
    match item {
        Item::Pad(k) => Drawn::Pad(0, k),
        Item::Property(k) => Drawn::Property(0, k),
        Item::Shape(n) => Drawn::Shape(n),
        Item::Text(k) => Drawn::PartText(0, k),
    }
}

impl FootprintEditor {
    /// The footprint as it is on show: with what is dragged where it is now.
    pub(super) fn on_show(&self) -> Arc<Footprint> {
        let now = self.history.footprint();
        let Some((items, by)) = &self.pointing.carried else {
            return now.clone();
        };
        let command = Command::Move {
            items: items.clone(),
            by: *by,
        };
        command
            .on(now, self.history.layers())
            .map_or_else(|_| now.clone(), |done| Arc::new(done.footprint))
    }

    /// A number for what is on show, which changes whenever it does.
    fn version_on_show(&self) -> u64 {
        let moved = self.pointing.carried.as_ref().map_or(Point::ZERO, |c| c.1);
        let moved = (moved.x as u64).wrapping_mul(31).wrapping_add(moved.y as u64);
        self.history.version().wrapping_mul(1_000_003).wrapping_add(moved)
    }
}

impl Workspace {
    /// Makes the picture of the footprint anew in the background when it has changed.
    pub(super) fn draw_footprint(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.footprint.open.as_deref_mut() else {
            return;
        };
        let version = editor.version_on_show();
        if editor.drawn == version {
            return;
        }
        editor.drawn = version;
        let board = board_of(&editor.on_show(), editor.history.layers().clone());
        let made = cx.background_spawn(async move { Arc::new(Scene::build(&board)) });
        editor.drawing = Some(cx.spawn(async move |this, cx| {
            let scene = made.await;
            let _ = this.update(cx, |this, cx| {
                let Some(editor) = this.footprint.open.as_deref_mut() else {
                    return;
                };
                // A later picture is on its way.
                if editor.drawn != version {
                    return;
                }
                editor
                    .canvas
                    .update(cx, |canvas, cx| canvas.change(cx).show_edited(scene, version));
                editor.drawing = None;
                cx.notify();
            });
        }));
    }

    /// What the canvas of the footprint shows over it.
    pub(super) fn footprint_look(&self, editor: &FootprintEditor, cx: &App) -> EditedLook {
        let layers = editor.history.layers();
        // Mask and paste would lie over the pads and their numbers, as they do on the board until asked for.
        let hidden = |kind| {
            matches!(
                kind,
                LayerKind::Margin | LayerKind::Mask | LayerKind::Paste | LayerKind::Adhesive
            )
        };
        let visible = (layers.iter().zip(0..)).filter(|(l, n)| !hidden(l.kind) || LayerId(*n) == editor.layer);
        let copper = [LayerId(0), LayerId(1)];
        let board = Board {
            layers: layers.clone(),
            ..Default::default()
        };
        let mut theme = self.theme_of_board(&board, &copper);
        theme.board = theme.ground;
        EditedLook {
            visible: visible.map(|(_, n)| LayerId(n)).collect(),
            // Pad numbers are written only over the active copper, so a drawing layer leaves the front copper active.
            active: if copper.contains(&editor.layer) {
                editor.layer
            } else {
                LayerId(0)
            },
            theme: Arc::new(theme),
            grid: Some(Grid {
                step: self.grid_step(),
                origin: Point::ZERO,
                lines: false,
            }),
            selected: Arc::new(editor.selection.iter().copied().map(drawn_as).collect()),
            hovered: editor.pointing.hovered.map(drawn_as),
            marks: self.footprint_marks(editor),
            still: cx.reduce_motion(),
        }
    }

    /// The step of the grid things keep to.
    pub(super) fn grid_step(&self) -> i64 {
        mm(f64::from(self.board_shows.grid)).max(1)
    }

    /// The marks over the footprint: what is being drawn, a measurement, the box and the places of findings.
    fn footprint_marks(&self, editor: &FootprintEditor) -> Vec<Mark> {
        let mut marks = self.drawing_marks(editor);
        if let Some((a, b)) = editor
            .pointing
            .measured
            .and_then(|(a, b)| Some((a, b.or(editor.pointing.pointer)?)))
        {
            marks.push(Mark::Measure(a, b));
        }
        if let Some((area, touching)) = editor.pointing.boxed {
            marks.push(Mark::Box { area, touching });
        }
        // The origin, which everything in a footprint is placed from.
        marks.push(Mark::Ring(Point::ZERO, mm(0.25), Tone::Ink));
        let wrong = editor
            .findings
            .iter()
            .filter(|_| editor.checked == Some(editor.history.version()));
        marks.extend(wrong.map(|finding| Mark::Spot(finding.at)));
        marks
    }
}

/// The box round a footprint's pads and courtyard, or its drawings when it has no courtyard, to bring into view.
/// Its texts may reach beyond it, as a long value would leave the pads too small to work on.
pub(super) fn extent(footprint: &Footprint, layers: &[Layer]) -> Rect {
    let pads = footprint.pads.iter().map(|pad| {
        let half = Point::new(pad.size.0.max(pad.size.1) / 2, pad.size.0.max(pad.size.1) / 2);
        Rect::around([pad.at - half, pad.at + half])
    });
    let courtyard = |layer: LayerId| {
        layers
            .get(layer.0 as usize)
            .is_some_and(|l| l.kind == LayerKind::Courtyard)
    };
    let has_courtyard = footprint.shapes.iter().any(|shape| courtyard(shape.layer));
    let mut points = vec![];
    for shape in footprint
        .shapes
        .iter()
        .filter(|shape| !has_courtyard || courtyard(shape.layer))
    {
        let mut kind = shape.kind.clone();
        kind.each_point(|p| points.push(*p));
    }
    let area = pads
        .chain(points.into_iter().map(|p| Rect::around([p])))
        .fold(Rect::EMPTY, Rect::union);
    if area.is_empty() {
        Rect::around([Point::mm(-6., -6.), Point::mm(6., 6.)])
    } else {
        // Room for the reference and value, which sit just outside.
        area.grown(mm(1.5))
    }
}

impl FootprintEditor {
    /// The camera of its drawing.
    pub(crate) fn canvas_eye<'a>(&self, cx: &'a App) -> &'a crate::drawings::eye::Eye {
        &self.canvas.read(cx).drawer().eye
    }
}
