//! One job to do to a board, and what comes of it.

use std::sync::Arc;

use ecad_edit::{Command, Item, Relayered, schematic};
use ecad_model::{Board, LayerId, NetId, Nm, Point, Rect, Schematic, TeardropSetup};
use ecad_parts::MadePart;
use ecad_route::{FanoutOptions, Tidying, ViaRows, World};

use crate::{
    Kind, Watch,
    kinds::{
        areas, arranging, block_diagram, circuit, draw_tracks, fan_out, fields, layers, layout_needs, loads, making,
        match_lengths, moving, net_class, net_colours, outline, pad_vias, place_names, placing, removal, remove_area,
        repeating, round_corners, route_nets, rows, set_area, smooth, spokes, supply_areas, teardrops, tidy, unroute,
        update,
    },
};

/// A job with all it needs to know. The numbers in it are those of the board it was made for.
#[derive(Clone, Debug)]
pub enum Action {
    /// Puts a symbol or a footprint that no library has into the project's own.
    MakePart(Box<making::NewPart>),
    /// Gives a footprint a 3D model, and the parts that have it too.
    MakeModel(making::model::Modelling),
    /// Lays single tracks by the places they are to go by.
    DrawTracks(Vec<draw_tracks::Drawing>),
    /// Lays tracks and vias for whole nets.
    RouteNets(route_nets::RouteOptions),
    /// Gives each pad of a part a track and a via.
    FanOut {
        part: usize,
        options: FanoutOptions,
    },
    /// Puts vias on a grid over areas or closed shapes.
    Stitch {
        areas: Vec<Item>,
        rows: ViaRows,
    },
    /// Puts vias of a net at these places.
    PlaceVias {
        net: NetId,
        at: Vec<Point>,
    },
    /// Puts vias in a row either side of tracks.
    Shield {
        tracks: Vec<Item>,
        rows: ViaRows,
    },
    /// Adds teardrops to the chosen items, or everywhere.
    AddTeardrops {
        on: Option<Vec<Item>>,
        setup: TeardropSetup,
    },
    RemoveTeardrops {
        on: Option<Vec<Item>>,
    },
    /// Gives pads vias of their own to the areas of these nets on other layers, or of all nets if there are none.
    AddPadVias {
        nets: Vec<NetId>,
    },
    /// Gives pads in areas the thermal spokes they lack, with tracks of other nets moved out of the way or not.
    AddSpokes {
        move_tracks: bool,
    },
    /// Takes away what is spare of tracks and vias.
    Tidy(Tidying),
    /// Lays tracks anew without needless corners, along the whole stretch between two pads or branches.
    SmoothTracks {
        tracks: Vec<u32>,
    },
    /// Turns corners between tracks into arcs. With a radius, the arcs among them get it too.
    RoundCorners {
        tracks: Vec<u32>,
        radius: Option<Nm>,
    },
    /// Bends tracks until nets are as long as each other, or as asked.
    MatchLengths(match_lengths::Matching),
    /// Builds the board as a standard stackup, with as many copper layers as that has.
    SetLayers(layers::Layers),
    /// Draws the outline of the board, in place of the one it has.
    SetOutline(outline::Outline),
    /// Says what the layout needs, or that something found isn't so.
    SetLayoutNeeds(Vec<layout_needs::Saying>),
    /// Says what feeds the nets, what parts take from them and the heat they give off.
    SetLoads(Vec<loads::LoadSaying>),
    /// Works out places for parts.
    PlaceParts(placing::Placing),
    /// Puts parts at places, turned and on a side as asked.
    MoveParts(Vec<moving::Spot>),
    /// Lays the other sets of parts that are joined as these are out like them.
    RepeatLayout(repeating::Repeating),
    /// Writes what the silkscreen has to say, with the references of the parts, where it can be read.
    PlaceNames(Box<place_names::Lettering>),
    /// Makes a net class or changes it, and puts nets in it.
    SetNetClass(net_class::ClassChange),
    /// Gives nets and net classes the colours they are shown in.
    SetNetColours(Vec<net_colours::Colouring>),
    /// Takes away the tracks and vias of nets.
    Unroute {
        nets: Vec<NetId>,
    },
    /// Adds a copper area over the whole board.
    AddArea(areas::AreaOptions),
    /// Works out copper areas for the supplies of a placed board.
    AddSupplyAreas(supply_areas::SupplyOptions),
    /// Changes how copper areas of a net are filled.
    SetArea(set_area::AreaChange),
    /// Takes copper areas of a net away.
    RemoveArea(remove_area::Areas),
    /// Adds parts and joins pins on a sheet.
    DrawCircuit(Box<circuit::Circuit>),
    /// Makes the first sheet a block diagram of the others.
    DrawBlockDiagram(Box<ecad_arrange::BlockDiagram>),
    /// Puts what is on a sheet in better places, and changes nothing else.
    ArrangeSheet(arranging::Arranging),
    /// Takes parts out of the schematic, by their references.
    RemoveFromSheet(Vec<Arc<str>>),
    /// Changes what fields of parts say on their sheets.
    SetFields(Vec<fields::NewField>),
    /// Brings to the board what differs on the schematic.
    UpdateBoard(update::Updating),
}

/// What an action runs on, and how it is followed.
pub struct Run<'a> {
    pub world: &'a Arc<World>,
    pub schematic: &'a Schematic,
    pub watch: Watch<'a>,
    /// Writes a length in the unit of whoever reads it.
    pub length: &'a dyn Fn(Nm) -> String,
}

/// What came of an action. Nothing of it is on the board yet.
#[derive(Clone, Debug, Default)]
pub struct Done {
    /// The changes in their order, each for the board after the one before.
    pub commands: Vec<Command>,
    /// Other copper layers for the board, after those changes. It can't be a command, as the board is read again.
    pub relayered: Option<Relayered>,
    /// The changes to the schematic.
    pub on_sheets: Vec<schematic::Command>,
    /// Symbols and footprints for the project's own library.
    pub made: Vec<MadePart>,
    /// What came of it, in a sentence or two.
    pub said: String,
    /// What it couldn't do, what else could be had or what to look at, one line for each.
    pub left: Vec<String>,
    /// The same as places on the board, for a window to go to, where it is about places.
    pub places: Vec<Place>,
    /// What it looks like, as PNG, for whoever holds it against a drawing.
    pub pictures: Vec<Vec<u8>>,
    /// The piece of the board whose copper is worth looking at after it.
    pub look: Option<Rect>,
}

/// A place on the board to look at, and why.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    /// Such as "Too few vias for the current: GND 1 of 2 at C3.1, no room for more".
    pub text: String,
    pub at: Point,
    /// `None` where it is about all layers.
    pub layer: Option<LayerId>,
}

impl Place {
    pub(crate) fn new(text: String, at: Point, layer: Option<LayerId>) -> Self {
        Self { text, at, layer }
    }
}

impl Done {
    pub(crate) fn new(command: impl IntoIterator<Item = Command>, said: String) -> Self {
        Self {
            commands: command.into_iter().collect(),
            said,
            ..Self::default()
        }
    }

    pub(crate) fn on_sheets(commands: Vec<schematic::Command>, said: String) -> Self {
        Self {
            on_sheets: commands,
            said,
            ..Self::default()
        }
    }
}

impl Action {
    fn kind(&self) -> &'static Kind {
        match self {
            Self::MakePart(new) => new.kind(),
            Self::MakeModel(_) => &making::MODEL,
            Self::DrawTracks(_) => &draw_tracks::KIND,
            Self::RouteNets(_) => &route_nets::KIND,
            Self::FanOut { .. } => &fan_out::KIND,
            Self::Stitch { .. } | Self::PlaceVias { .. } => &rows::STITCH,
            Self::Shield { .. } => &rows::SHIELD,
            Self::AddTeardrops { .. } => &teardrops::ADD,
            Self::RemoveTeardrops { .. } => &teardrops::REMOVE,
            Self::AddPadVias { .. } => &pad_vias::KIND,
            Self::AddSpokes { .. } => &spokes::KIND,
            Self::Tidy(_) => &tidy::KIND,
            Self::SmoothTracks { .. } => &smooth::KIND,
            Self::RoundCorners { .. } => &round_corners::KIND,
            Self::MatchLengths(_) => &match_lengths::KIND,
            Self::SetLayers(_) => &layers::KIND,
            Self::SetOutline(_) => &outline::KIND,
            Self::SetLayoutNeeds(_) => &layout_needs::KIND,
            Self::SetLoads(_) => &loads::KIND,
            Self::PlaceParts(_) => &placing::KIND,
            Self::MoveParts(_) => &moving::KIND,
            Self::RepeatLayout(_) => &repeating::KIND,
            Self::PlaceNames(_) => &place_names::KIND,
            Self::SetNetClass(_) => &net_class::KIND,
            Self::SetNetColours(_) => &net_colours::KIND,
            Self::Unroute { .. } => &unroute::KIND,
            Self::SetArea(_) => &set_area::KIND,
            Self::RemoveArea(_) => &remove_area::KIND,
            Self::AddArea(_) => &areas::KIND,
            Self::AddSupplyAreas(_) => &supply_areas::KIND,
            Self::DrawCircuit(_) | Self::ArrangeSheet(_) => &circuit::KIND,
            Self::DrawBlockDiagram(_) => &block_diagram::KIND,
            Self::RemoveFromSheet(_) => &removal::KIND,
            Self::SetFields(_) => &fields::KIND,
            Self::UpdateBoard(_) => &update::KIND,
        }
    }

    /// What it is called while it runs, such as "Routing nets" or "Fanning out U3".
    pub fn doing(&self, board: &Board) -> String {
        if let Self::ArrangeSheet(what) = self {
            return what.doing().to_owned();
        }
        let kind = self.kind();
        let object = match self {
            Self::FanOut { part, .. } => board.footprints.get(*part).map(|part| part.reference()),
            _ => None,
        };
        format!("{} {}", kind.verbs.0, object.unwrap_or(kind.object))
    }

    /// Works it out for the board of `run`, which stays as it is. An error says why nothing can be done.
    pub fn run(&self, run: &Run) -> Result<Done, String> {
        match self {
            Self::MakePart(new) => Ok(new.done()),
            Self::MakeModel(new) => making::model::run(new, run),
            Self::DrawTracks(drawings) => draw_tracks::run(drawings, run),
            Self::RouteNets(options) => route_nets::run(options, run),
            Self::FanOut { part, options } => fan_out::run(*part, options, run),
            Self::Stitch { areas, rows } => rows::stitch(areas, rows, run),
            Self::PlaceVias { net, at } => rows::place_vias(*net, at, run),
            Self::Shield { tracks, rows } => rows::shield(tracks, rows, run),
            Self::AddTeardrops { on, setup } => teardrops::add(on.as_deref(), setup, run),
            Self::RemoveTeardrops { on } => teardrops::remove(on.as_deref(), run),
            Self::AddPadVias { nets } => pad_vias::run(nets, run),
            Self::AddSpokes { move_tracks } => spokes::run(*move_tracks, run),
            Self::Tidy(what) => tidy::run(*what, run),
            Self::SmoothTracks { tracks } => smooth::run(tracks, run),
            Self::RoundCorners { tracks, radius } => round_corners::run(tracks, *radius, run),
            Self::MatchLengths(matching) => match_lengths::run(matching, run),
            Self::SetLayers(layers) => layers::run(layers, run),
            Self::SetOutline(outline) => outline::run(outline, run),
            Self::SetLayoutNeeds(all) => layout_needs::run(all, run),
            Self::SetLoads(all) => loads::run(all, run),
            Self::PlaceParts(placing) => placing::run(placing, run),
            Self::MoveParts(spots) => moving::run(spots, run),
            Self::RepeatLayout(asked) => repeating::run(asked, run),
            Self::PlaceNames(asked) => place_names::run(asked, run),
            Self::SetNetClass(change) => net_class::run(change, run),
            Self::SetNetColours(all) => net_colours::run(all, run),
            Self::Unroute { nets } => unroute::run(nets, run),
            Self::SetArea(change) => set_area::run(change, run),
            Self::RemoveArea(areas) => remove_area::run(areas, run),
            Self::AddArea(options) => areas::run(options, run),
            Self::AddSupplyAreas(options) => supply_areas::run(options, run),
            Self::DrawCircuit(circuit) => circuit::run(circuit, run),
            Self::ArrangeSheet(what) => arranging::run(what, run),
            Self::DrawBlockDiagram(wanted) => block_diagram::run(wanted, run),
            Self::RemoveFromSheet(parts) => removal::run(parts, run),
            Self::SetFields(all) => fields::run(all, run),
            Self::UpdateBoard(updating) => update::run(updating, run),
        }
    }
}
