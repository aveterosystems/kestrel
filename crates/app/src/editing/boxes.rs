//! The boxes in the properties panel that a figure of the selection is typed in.
//!
//! A box shows what the board says until someone types in it. Enter, or leaving the box, makes the change, which is
//! one step. What cannot be read or done is said under the box, and changes nothing.

use ecad_edit::{AreaSetting, Command, Item, Setting, TextSetting, is_plated_hole};
use ecad_model::{Board, Nm, Point, Zone};
use ecad_route::radius_of;
use gpui::{Context, Div, ParentElement, Styled, Window, div, prelude::*, px};

use super::{
    amount,
    typed::{TypedBoxes, new_box},
};
use crate::{grids::step_in_words, settings::Unit, workspace::Workspace};

/// What a box is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Figure {
    X,
    Y,
    Angle,
    Width,
    /// Of an arc between two tracks.
    Radius,
    ViaSize,
    ViaHole,
    /// How wide the back drills from the top of the selected holes are, and below those from the bottom.
    BackDrillTop,
    BackDrillBottom,
    Clearance,
    SmallestWidth,
    SpokeGap,
    SpokeWidth,
    Priority,
    TextHeight,
    TextThickness,
    /// Of a dimension: how long its arrows are, and what its lines leave open next to what is measured.
    ArrowLength,
    ArrowGap,
    /// Of the next mounting hole, which is a choice of the tool and not of the selection, as are those below.
    HoleSize,
    /// Of the next track, via, pair, test point and bends.
    NextWidth,
    NextGap,
    NextVia,
    NextHole,
    TestPointSize,
    TestPointHole,
    BendHeight,
    BendSpacing,
    Rows,
    Columns,
    PitchX,
    PitchY,
    Count,
    /// How far each copy round a circle turns from the one before.
    Step,
    CentreX,
    CentreY,
    /// How a DXF drawing is imported.
    DxfScale,
    DxfWidth,
    DxfX,
    DxfY,
    /// How far teardrops reach along a track, as a share of the pad or via, and at most.
    TeardropLength,
    TeardropLongest,
    /// How wide they are where they meet the pad or via, as a share of it, and at most.
    TeardropWidth,
    TeardropWidest,
    /// From one stitching or shielding via to the next.
    Pitch,
    /// Between the area of a supply and the copper of others.
    SupplyClearance,
    /// The grid, and where it and the drill files start.
    GridStep,
    GridX,
    GridY,
    DrillX,
    DrillY,
    /// How long nets are to be, and how near that.
    MatchLength,
    MatchWithin,
    /// Between parts that are placed automatically.
    PartRoom,
    /// Of the tracks of supplies when nets are routed.
    SupplyWidth,
    /// How long routing nets may take.
    RouteMinutes,
    /// Of the texts at pins on the silkscreen.
    MarkingHeight,
}

/// The boxes that have been on show, each with what is in it.
pub(crate) type Boxes = TypedBoxes<Figure>;

impl Figure {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::X => "X",
            Self::Y => "Y",
            Self::Angle => "Angle",
            Self::Width => "Width",
            Self::Radius => "Radius",
            Self::ViaSize => "Diameter",
            Self::ViaHole => "Hole",
            Self::BackDrillTop | Self::BackDrillBottom => "Drill width",
            Self::Clearance | Self::SupplyClearance => "Clearance",
            Self::SmallestWidth => "Min width",
            Self::SpokeGap => "Spoke gap",
            Self::SpokeWidth => "Spoke width",
            Self::Priority => "Priority",
            Self::TextHeight => "Height",
            Self::TextThickness => "Thickness",
            Self::ArrowLength => "Arrow length",
            Self::ArrowGap => "Gap",
            Self::HoleSize => "Drill",
            Self::NextWidth => "Width",
            Self::NextGap => "Gap",
            Self::NextVia | Self::TestPointSize => "Diameter",
            Self::NextHole | Self::TestPointHole => "Hole",
            Self::BendHeight => "Amplitude",
            Self::BendSpacing => "Spacing",
            Self::Rows => "Rows",
            Self::Columns => "Columns",
            Self::PitchX => "Across",
            Self::PitchY => "Down",
            Self::Count => "Copies",
            Self::Step => "Angle",
            Self::CentreX => "Centre X",
            Self::CentreY => "Centre Y",
            Self::DxfScale => "Scale",
            Self::DxfWidth => "Line width",
            Self::DxfX => "X",
            Self::DxfY => "Y",
            Self::TeardropLength => "Length (%)",
            Self::TeardropLongest => "Max",
            Self::TeardropWidth => "Width (%)",
            Self::TeardropWidest => "Max",
            Self::Pitch => "Pitch",
            Self::GridStep => "Spacing",
            Self::GridX | Self::DrillX => "X",
            Self::GridY | Self::DrillY => "Y",
            Self::MatchLength => "Length",
            Self::MatchWithin => "Tolerance",
            Self::PartRoom => "Extra room between parts",
            Self::SupplyWidth => "Supply track width",
            Self::RouteMinutes => "Time limit, minutes",
            Self::MarkingHeight => "Text height at pins",
        }
    }

    /// What it is of one thing, in nanometres or degrees. `None` of what has no such figure.
    fn of(self, board: &Board, item: Item) -> Option<f64> {
        let at = |p: Point| if self == Self::X { p.x } else { p.y } as f64;
        match (self, item) {
            (Self::X | Self::Y, Item::Footprint(n)) => Some(at(board.footprints.get(n as usize)?.place.at)),
            (Self::X | Self::Y, Item::Via(n)) => Some(at(board.vias.get(n as usize)?.at)),
            (Self::X | Self::Y, Item::Text(n)) => Some(at(board.texts.get(n as usize)?.at)),
            (Self::Angle, Item::Footprint(n)) => Some(board.footprints.get(n as usize)?.place.angle),
            (Self::Angle, Item::Text(n)) => Some(board.texts.get(n as usize)?.angle),
            (Self::Width, Item::Track(n)) => Some(board.tracks.get(n as usize)?.width as f64),
            (Self::Width, Item::Shape(n)) => Some(board.shapes.get(n as usize)?.width as f64),
            (Self::Radius, Item::Track(n)) => Some(radius_of(board.tracks.get(n as usize)?)? as f64),
            (Self::ViaSize, Item::Via(n)) => Some(board.vias.get(n as usize)?.size as f64),
            (Self::ViaHole, Item::Via(n)) => Some(board.vias.get(n as usize)?.drill as f64),
            (Self::BackDrillTop | Self::BackDrillBottom, _) => self.back_drill_of(board, item),
            (Self::TextHeight, Item::Text(n)) => Some(board.texts.get(n as usize)?.style.size.1 as f64),
            (Self::TextThickness, Item::Text(n)) => Some(board.texts.get(n as usize)?.style.thickness? as f64),
            (_, Item::Zone(n)) => self.of_area(board.zones.get(n as usize)?),
            _ => None,
        }
    }

    /// How wide the back drill of a via is, or that of the first plated hole of a part, from the side the box is for.
    fn back_drill_of(self, board: &Board, item: Item) -> Option<f64> {
        let machining = match item {
            Item::Via(n) => board.vias.get(n as usize)?.machining.as_deref(),
            Item::Footprint(n) => {
                let pads = &board.footprints.get(n as usize)?.pads;
                pads.iter().find(|pad| is_plated_hole(pad))?.machining.as_deref()
            }
            _ => None,
        };
        let side = usize::from(self == Self::BackDrillBottom);
        Some(machining?.back_drills[side]?.width as f64)
    }

    fn of_area(self, area: &Zone) -> Option<f64> {
        Some(match self {
            Self::Clearance => area.clearance as f64,
            Self::SmallestWidth => area.min_width as f64,
            Self::SpokeGap => area.spoke_gap as f64,
            Self::SpokeWidth => area.spoke_width as f64,
            Self::Priority => f64::from(area.priority),
            _ => return None,
        })
    }

    pub(super) fn show(self, value: f64, unit: Unit) -> String {
        match self {
            Self::Priority | Self::Rows | Self::Columns | Self::Count | Self::DxfScale | Self::RouteMinutes => {
                format!("{value}")
            }
            Self::TeardropLength | Self::TeardropWidth => format!("{}", (value * 1000.).round() / 10.),
            Self::Angle | Self::Step => format!("{}", (value * 100.).round() / 100.),
            Self::X | Self::Y | Self::GridX | Self::GridY | Self::DrillX | Self::DrillY => unit.show(value, 3),
            Self::GridStep => step_in_words(value, unit),
            _ => unit.short(value),
        }
    }

    /// Whether it is a length, which has a unit.
    pub(super) fn is_length(self) -> bool {
        !matches!(
            self,
            Self::Angle
                | Self::Step
                | Self::Priority
                | Self::Rows
                | Self::Columns
                | Self::Count
                | Self::DxfScale
                | Self::TeardropLength
                | Self::TeardropWidth
                | Self::RouteMinutes
        )
    }

    /// What was typed, where places are measured from `start`.
    fn read(self, typed: &str, unit: Unit, start: Nm) -> Result<Setting, &'static str> {
        match self {
            Self::Angle => Ok(Setting::Angle(amount::angle(typed)?)),
            Self::Priority => {
                let number = typed
                    .parse()
                    .map_err(|_| "Priority must be a whole number, 0 or higher.")?;
                Ok(Setting::Area(AreaSetting::Priority(number)))
            }
            _ => self
                .of_length(amount::length(typed, unit)? + start)
                .ok_or("This applies to the tool, not the selection."),
        }
    }

    /// The change that gives the selection this length. `None` for what is no length of it.
    pub(super) fn of_length(self, length: Nm) -> Option<Setting> {
        Some(match self {
            Self::X => Setting::X(length),
            Self::Y => Setting::Y(length),
            Self::Width => Setting::Width(length),
            Self::ViaSize => Setting::ViaSize(length),
            Self::ViaHole => Setting::ViaDrill(length),
            Self::BackDrillTop => Setting::BackDrillWidth(0, length),
            Self::BackDrillBottom => Setting::BackDrillWidth(1, length),
            Self::Clearance => Setting::Area(AreaSetting::Clearance(length)),
            Self::SmallestWidth => Setting::Area(AreaSetting::SmallestWidth(length)),
            Self::SpokeGap => Setting::Area(AreaSetting::SpokeGap(length)),
            Self::SpokeWidth => Setting::Area(AreaSetting::SpokeWidth(length)),
            Self::TextHeight => Setting::Text(TextSetting::Height(length)),
            Self::TextThickness => Setting::Text(TextSetting::Thickness(length)),
            _ => return None,
        })
    }
}

impl Workspace {
    /// Boxes side by side, each under its name.
    pub(crate) fn figure_boxes(&mut self, figures: &[Figure], window: &mut Window, cx: &mut Context<Self>) -> Div {
        // Three of them stand beside each other, with room for a place such as -110.490.
        let mut narrow = |&f| self.figure_box(f, false, window, cx).px(px(6.));
        let boxes: Vec<Div> = figures.iter().map(&mut narrow).collect();
        let theme = &self.theme;
        let wrong = figures.iter().find_map(|f| self.editing.boxes.wrong(f));
        let moving = if wrong.is_none() {
            self.moving_to(figures, cx)
        } else {
            None
        };
        div()
            .child(
                div()
                    .flex()
                    .gap(px(6.))
                    .children(figures.iter().zip(boxes).map(|(figure, body)| {
                        let name = div().text_size(px(12.)).text_color(theme.ink3).mb(px(1.));
                        div()
                            .flex_1()
                            // An angle is short, and leaves its room to the places, where sums are typed.
                            .when(*figure == Figure::Angle, |s| s.flex_grow(0.8))
                            .min_w_0()
                            .child(name.child(figure.name()))
                            .child(body)
                    })),
            )
            .children(wrong.map(|why| div().mt(px(4.)).text_color(theme.err).child(why.to_owned())))
            .children(moving)
    }

    /// Puts the keyboard in a box that is on show.
    pub(crate) fn focus_figure(&self, figure: Figure, window: &mut Window, cx: &mut Context<Self>) {
        self.editing.boxes.focus(&figure, window, cx);
    }

    /// The box for one figure of the selection, framed or for a row of the panel.
    pub(super) fn figure_box(
        &mut self,
        figure: Figure,
        in_row: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let value = self.figure_of_selection(figure);
        let placeholder = match (figure, value) {
            (Figure::BendHeight | Figure::BendSpacing, _) => "Auto",
            (Figure::MatchLength, _) => "Longest",
            (figure, _) if figure.is_for_laying() => "From rules",
            (_, Some(Some(_))) => "",
            (_, None) => "Not set",
            _ => "Mixed",
        };
        let shown = value.flatten().map_or(String::new(), |v| figure.show(v, self.unit()));
        let about = (self.editing.revision, self.selection.clone());
        let entered = move |this: &mut Self, leaving, window: &mut Window, cx: &mut Context<Self>| {
            this.figure_entered(figure, leaving, window, cx)
        };
        let make = |window: &mut Window, cx: &mut Context<Self>| new_box(figure.name().into(), entered, window, cx);
        let theme = self.theme.clone();
        let unit = if figure.is_length() { self.unit().name() } else { "" };
        let boxes = &mut self.editing.boxes;
        if in_row {
            let what = (shown, (placeholder, unit), about);
            return boxes.show_in_row(&figure, what, make, &theme, window, cx);
        }
        boxes.show(&figure, (shown, placeholder, about), make, &theme, window, cx)
    }

    /// What a figure is of all that is selected and has it. `Some(None)` when they differ. What is carried is where it
    /// is now.
    pub(crate) fn figure_of_selection(&self, figure: Figure) -> Option<Option<f64>> {
        if figure.is_choice() {
            return Some(self.choice_figure(figure));
        }
        if let Some(of_dimension) = self.dimension_figure(figure) {
            return Some(of_dimension);
        }
        let things = self.selection.things();
        let carried = self.editing.carried.as_ref().filter(|c| !c.is_new());
        let (board, by) = match carried {
            Some(c) => (c.board(self.editing.history.board()), c.by),
            None => (&self.design.board, Point::ZERO),
        };
        let mut all = things.into_iter().filter_map(|i| figure.of(board, i));
        let first = all.next()?;
        let by = match figure {
            Figure::X => by.x,
            Figure::Y => by.y,
            _ => 0,
        } - self.start_of(figure);
        Some(all.all(|v| v == first).then_some(first + by as f64))
    }

    /// Where a place in a box is measured from on the board. 0 for all that is no place.
    fn start_of(&self, figure: Figure) -> Nm {
        match figure {
            Figure::X => self.measured_from().x,
            Figure::Y => self.measured_from().y,
            _ => 0,
        }
    }

    /// Makes the change that was typed.
    fn figure_entered(&mut self, figure: Figure, leaving: bool, window: &mut Window, cx: &mut Context<Self>) {
        let unit = self.unit();
        let Some((words, shown, (revision, about))) = self.editing.boxes.typed(&figure, cx) else {
            return;
        };
        if figure.is_choice() {
            return self.choice_entered(figure, &words, &shown, leaving, window, cx);
        }
        // The numbers of what it was about hold only as long as nothing else has changed the board.
        let holds = revision == self.editing.revision && self.editing.carried.is_none();
        if words == shown || !holds {
            return self.fill_figure_box(figure, shown, window, cx);
        }
        let done = match figure {
            Figure::Radius => self.radius_typed(&words, &about.things(), cx),
            _ if self.is_of_dimension(figure, &about.things()) => {
                self.dimension_figure_typed(figure, &words, &about.things(), cx)
            }
            _ => figure
                .read(&words, unit, self.start_of(figure))
                .map_err(str::to_owned)
                .and_then(|to| {
                    let items = about.things();
                    let command = Command::Set { items, to };
                    command.on(self.editing.history.board()).map_err(|e| e.to_string())?;
                    self.edit(&command, cx);
                    Ok(())
                }),
        };
        match done {
            Ok(()) => {
                let now = self.figure_of_selection(figure).flatten();
                let now = now.map_or(String::new(), |v| figure.show(v, unit));
                self.fill_figure_box(figure, now, window, cx);
            }
            Err(why) if leaving => {
                self.flash(format!("{why} {} wasn't changed.", figure.name()), cx);
                self.fill_figure_box(figure, shown, window, cx);
            }
            Err(why) => self.editing.boxes.refuse(&figure, why),
        }
        cx.notify();
    }

    pub(super) fn fill_figure_box(
        &mut self,
        figure: Figure,
        words: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let about = (self.editing.revision, self.selection.clone());
        self.editing.boxes.fill(&figure, words, about, window, cx);
    }

    /// Puts back what was typed and not entered.
    pub(crate) fn forget_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editing.boxes.forget(window, cx);
        self.editing.words.forget(window, cx);
        self.checks.reason.forget(window, cx);
        self.drafting.boxes.forget(window, cx);
        self.net_rules.boxes.forget(window, cx);
        self.design_rules.forget_typed(window, cx);
        self.title_block.forget_typed(window, cx);
        self.sheet_shapes.forget_typed(window, cx);
    }
}
