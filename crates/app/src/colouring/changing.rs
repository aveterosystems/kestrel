//! The colour each thing has now, and giving it another.

use ecad_edit::{Command, NetEdit};
use ecad_model::{LayerKind, SchFill, Side};
use gpui::Context;

use super::{
    Coloured,
    covers::{cover_edit, own_cover},
};
use crate::{
    design::names::net_short,
    sheet_shapes::{Look, opaque},
    workspace::Workspace,
};

impl Workspace {
    pub(super) fn coloured_name(&self, what: &Coloured) -> String {
        let class = |id: &u32| {
            let classes = &self.design.board.net_settings.classes;
            let class = classes.iter().find(|class| class.id == *id);
            class.map_or(String::new(), |class| class.values.name.to_string())
        };
        match what {
            Coloured::Accent => "Accent".to_owned(),
            Coloured::Layer(i) => {
                let layer = self.design.facts.copper.get(*i);
                layer.map_or(String::new(), |layer| self.design.layer_name(*layer).to_owned())
            }
            Coloured::Board(what) => what.name().to_owned(),
            Coloured::Cover(kind, side) => {
                let what = if *kind == LayerKind::Mask {
                    "Solder mask"
                } else {
                    "Silkscreen"
                };
                match side {
                    Some(Side::Top) => format!("{what}, top"),
                    Some(_) => format!("{what}, bottom"),
                    None => what.to_owned(),
                }
            }
            Coloured::Nets(nets) => match &nets[..] {
                [net] => net_short(net),
                nets => format!("{} nets", nets.len()),
            },
            Coloured::ClassOnBoard(id) => format!("{}, copper", class(id)),
            Coloured::ClassOnSheets(id) => format!("{}, wires", class(id)),
            Coloured::SheetLine | Coloured::TableLines(_) => "Line colour".to_owned(),
            Coloured::SheetFill => "Fill colour".to_owned(),
        }
    }

    /// The colour something has, given to it or not. `None` as well for nets that differ.
    pub(crate) fn colour_now(&self, what: &Coloured) -> Option<u32> {
        let looks = &self.settings.looks;
        let settings = &self.design.board.net_settings;
        let class = |id: u32| settings.classes.iter().find(|class| class.id == id);
        match what {
            Coloured::Accent => Some(looks.scheme().accent),
            Coloured::Layer(i) => {
                let count = self.design.facts.copper.len();
                (*i < count).then(|| looks.layer(*i, count))
            }
            Coloured::Board(what) => self.board_colour(*what),
            Coloured::Cover(kind, side) => Some(self.cover_shown(*kind, side.unwrap_or(Side::Top))),
            Coloured::Nets(nets) => {
                let mut colours = nets.iter().map(|net| settings.colours.get(net).copied());
                let first = colours.next().flatten();
                first.filter(|_| colours.all(|colour| colour == first))
            }
            Coloured::ClassOnBoard(id) => class(*id)?.board_colour,
            Coloured::ClassOnSheets(id) => class(*id)?.sheet_colour,
            Coloured::SheetLine | Coloured::SheetFill => self.look_colour(*what == Coloured::SheetFill),
            Coloured::TableLines(kind) => self.table_line_colour(*kind),
        }
    }

    /// Whether there is a colour to take away.
    pub(super) fn has_own_colour(&self, what: &Coloured) -> bool {
        match what {
            Coloured::Accent => false,
            Coloured::Layer(i) => self.settings.looks.own_layers().contains_key(i),
            Coloured::Board(what) => self.settings.looks.own_board().contains_key(what),
            Coloured::Cover(kind, side) => {
                let sides = side.map_or([Side::Top, Side::Bottom], |side| [side; 2]);
                sides.into_iter().any(|side| self.cover_in_file(*kind, side).is_some())
            }
            Coloured::Nets(nets) => {
                let colours = &self.design.board.net_settings.colours;
                nets.iter().any(|net| colours.contains_key(net))
            }
            _ => self.colour_now(what).is_some(),
        }
    }

    /// Gives a colour, or takes it away. A drag through the picker gives many, which are one step.
    pub(crate) fn give_colour(&mut self, what: &Coloured, colour: Option<u32>, cx: &mut Context<Self>) {
        let class = |id: u32| {
            let classes = &self.design.board.net_settings.classes;
            classes.iter().find(|class| class.id == id).cloned().map(Box::new)
        };
        let edit = match what {
            Coloured::Accent | Coloured::Layer(_) | Coloured::Board(_) => {
                return self.colour_window(what, colour, cx);
            }
            Coloured::Cover(kind, side) => {
                let colour = colour.map(|colour| own_cover(*kind, colour));
                return self.edit_by_key(&cover_edit(*kind, *side, colour), cx);
            }
            Coloured::SheetLine => return self.give_look(Look::Colour(colour), true, cx),
            Coloured::TableLines(kind) => return self.give_table_line(*kind, Look::Colour(colour), true, cx),
            Coloured::SheetFill => {
                let fill = colour.map_or(SchFill::None, |colour| SchFill::Colour(opaque(colour)));
                return self.give_look(Look::Fill(fill), true, cx);
            }
            Coloured::Nets(nets) => NetEdit::Colour {
                nets: nets.clone(),
                colour,
            },
            Coloured::ClassOnBoard(id) => {
                let Some(mut class) = class(*id) else { return };
                class.board_colour = colour;
                NetEdit::Class(class)
            }
            Coloured::ClassOnSheets(id) => {
                let Some(mut class) = class(*id) else { return };
                class.sheet_colour = colour;
                NetEdit::Class(class)
            }
        };
        if self.begin_nets(cx) {
            self.edit_by_key(&Command::Nets(edit), cx);
        }
    }

    /// The same for a colour of the window.
    fn colour_window(&mut self, what: &Coloured, colour: Option<u32>, cx: &mut Context<Self>) {
        self.restyle(cx, |looks| match (what, colour) {
            (Coloured::Accent, Some(accent)) => {
                looks.own = Some(crate::theme::Scheme {
                    accent,
                    ..looks.scheme()
                });
            }
            (Coloured::Layer(i), Some(colour)) => {
                looks.my_layers().insert(*i, colour);
            }
            (Coloured::Layer(i), None) => {
                looks.my_layers().remove(i);
            }
            (Coloured::Board(what), Some(colour)) => {
                looks.my_board().insert(*what, colour);
            }
            (Coloured::Board(what), None) => {
                looks.my_board().remove(what);
            }
            _ => {}
        });
    }
}
