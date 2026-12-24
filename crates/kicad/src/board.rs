//! From a `.kicad_pcb` tree to the model.
//!
//! What each word means, and what is assumed when one is missing, is ported from KiCad's
//! `pcbnew/pcb_io/kicad_sexpr/pcb_io_kicad_sexpr_parser.cpp`.
//! Copyright (C) 2012 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use ecad_model::*;

use crate::common::*;
use crate::notes::{Note, NoteKind, Notes};
use crate::project::Project;
use crate::{BOARD_VERSION, Error, Node, Tree};

pub struct LoadedBoard {
    pub board: Board,
    /// The file. The `src` numbers in the model are node numbers in it.
    pub tree: Tree,
    /// What the file holds that the model does not, or not exactly.
    pub notes: Vec<Note>,
}

/// Reads a board, with net classes and limits from the project file next to it if there is one.
pub fn load_board(path: &Path) -> Result<LoadedBoard, Error> {
    let tree = Tree::read(path)?;
    if tree.root().head() != b"kicad_pcb" {
        return Err(Error::WrongKind {
            path: path.to_owned(),
            wanted: "board",
        });
    }
    let project = Project::read(&path.with_extension("kicad_pro"));
    let (project, bad) = match project {
        Ok(project) => (project, false),
        Err(_) => (None, true),
    };
    let (mut board, mut notes) = read_board(&tree, project);
    crate::write::read_marks(&tree, &mut board);
    if bad {
        notes.insert(0, Note::of_project());
    }
    Ok(LoadedBoard { board, tree, notes })
}

/// The table that numbers and names of nets are looked up in.
#[derive(Default)]
struct Nets<'a> {
    names: Vec<Arc<str>>,
    by_name: HashMap<&'a [u8], NetId>,
    by_number: HashMap<i64, NetId>,
}

fn unquoted(raw: &[u8]) -> &[u8] {
    raw.strip_prefix(b"\"")
        .and_then(|r| r.strip_suffix(b"\""))
        .unwrap_or(raw)
}

impl<'a> Nets<'a> {
    fn new(tree: &'a Tree, old: bool) -> Self {
        let mut nets = Self::default();
        nets.names.push("".into());
        nets.by_name.insert(b"", NetId::NONE);
        nets.by_number.insert(0, NetId::NONE);
        let mut add = |number: Option<i64>, name: Node<'a>| {
            let id = *nets.by_name.entry(unquoted(name.raw())).or_insert_with(|| {
                let name = name.text();
                nets.names
                    .push(if old { new_overbars(&name).into() } else { name.into() });
                NetId(nets.names.len() as u32 - 1)
            });
            if let Some(number) = number {
                nets.by_number.insert(number, id);
            }
        };
        let mut table = false;
        for net in tree.root().all("net") {
            let (number, name) = (net.arg(0), net.arg(1));
            if let (Some(number), Some(name)) = (number.and_then(Node::integer), name) {
                add(Some(number), name);
                table = true;
            }
        }
        if !table {
            // Newer files have no table, so every net has to be found where it is used.
            for net in (0..)
                .map_while(|id| tree.node(id))
                .filter(|n| n.is_list() && n.head() == b"net")
            {
                if let Some(name) = net.arg(0) {
                    add(None, name);
                }
            }
        }
        nets
    }

    /// The net of a track, pad or zone.
    fn find(&self, node: Node<'a>, notes: &mut Notes<'a>) -> NetId {
        let Some(first) = node.arg(0) else {
            return NetId::NONE;
        };
        let quoted = first.raw().starts_with(b"\"");
        let number = first.integer().filter(|_| !quoted).and_then(|n| self.by_number.get(&n));
        let Some(&id) = number.or_else(|| self.by_name.get(unquoted(first.raw()))) else {
            notes.problem("a net that is not in the list of nets", node);
            return NetId::NONE;
        };
        // A pad gives the name as well. KiCad leaves it unconnected when the two do not agree.
        if let (Some(name), Some(_)) = (node.arg(1), number)
            && self.by_name.get(unquoted(name.raw())) != Some(&id)
        {
            notes.problem("a net number and name that do not agree", node);
            return NetId::NONE;
        }
        id
    }
}

/// Where a list of items stands: on the board, or in a footprint.
#[derive(Clone, Copy)]
pub(crate) struct Frame {
    pub place: Placement,
    pub in_footprint: bool,
}

impl Frame {
    /// From the board to here.
    pub fn local(&self, p: Point) -> Point {
        if self.in_footprint {
            (p - self.place.at).rotated(-self.place.angle)
        } else {
            p
        }
    }
}

/// Which copper layers a via or pad keeps its ring on.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
struct Rings {
    remove: bool,
    keep_ends: bool,
    ends_only: bool,
    /// Layers where a zone joins it, as the file says.
    zones: LayerSet,
}

/// What one thread read.
#[derive(Default)]
pub(crate) struct Out<'a> {
    tracks: Vec<Track>,
    vias: Vec<(Via, Rings)>,
    zones: Vec<Arc<Zone>>,
    footprints: Vec<(Footprint, Vec<Rings>)>,
    pub shapes: Vec<Shape>,
    pub texts: Vec<Text>,
    groups: Vec<Group>,
    pub notes: Notes<'a>,
}

/// What every thread needs to know.
pub(crate) struct Reader<'a> {
    version: u32,
    layers: Vec<Layer>,
    named: HashMap<Vec<u8>, LayerSet>,
    nets: Nets<'a>,
    mask_margin: Nm,
}

fn layer_kind(name: &str, usage: &[u8]) -> (LayerKind, Side) {
    let (side, kind) = name.split_once('.').unwrap_or(("", name));
    let side = match side {
        "F" => Side::Top,
        "B" => Side::Bottom,
        _ => Side::Inner,
    };
    let kind = match kind {
        "Cu" => LayerKind::Copper(match usage {
            b"power" => CopperUse::Power,
            b"mixed" => CopperUse::Mixed,
            b"jumper" => CopperUse::Jumper,
            _ => CopperUse::Signal,
        }),
        "SilkS" => LayerKind::Silk,
        "Mask" => LayerKind::Mask,
        "Paste" => LayerKind::Paste,
        "Adhes" => LayerKind::Adhesive,
        "CrtYd" => LayerKind::Courtyard,
        "Fab" => LayerKind::Fab,
        "Cuts" => LayerKind::Edge,
        "Margin" => LayerKind::Margin,
        _ => LayerKind::User,
    };
    (kind, side)
}

/// A line of the layer table: the layer's name, its use and the user's own name for it.
type LayerLine<'a> = (Arc<str>, &'a [u8], Option<Arc<str>>);

/// The board's layers, copper first and from the top down, and what each name in the file means.
fn layers<'a>(
    table: Option<Node<'a>>,
    version: u32,
    notes: &mut Notes<'a>,
) -> (Vec<Layer>, HashMap<Vec<u8>, LayerSet>) {
    let mut copper: Vec<LayerLine> = Vec::new();
    let mut others = Vec::new();
    for l in table.into_iter().flat_map(Node::args) {
        // The number in front has changed between versions, so only the name and the order count.
        let (Some(name), Some(usage)) = (l.args().next(), l.arg(1)) else {
            notes.problem("a layer without a name", l);
            continue;
        };
        let title = l.args().skip(2).find(|t| t.raw().starts_with(b"\"")).map(arc_str);
        let is_copper = matches!(usage.raw(), b"signal" | b"power" | b"mixed" | b"jumper");
        let list = if is_copper { &mut copper } else { &mut others };
        list.push((arc_str(name), usage.raw(), title));
    }
    if copper.is_empty() {
        let plain = |names: &str| {
            names
                .split(' ')
                .map(|n| (Arc::from(n), &b""[..], None))
                .collect::<Vec<_>>()
        };
        copper = plain("F.Cu B.Cu");
        if others.is_empty() {
            others = plain(
                "F.Adhes B.Adhes F.Paste B.Paste F.SilkS B.SilkS F.Mask B.Mask Dwgs.User Cmts.User \
                 Eco1.User Eco2.User Edge.Cuts Margin F.CrtYd B.CrtYd F.Fab B.Fab",
            );
        }
    }
    let (mut layers, mut named) = (Vec::new(), HashMap::new());
    let last = copper.len() - 1;
    for (n, (written, usage, title)) in copper.into_iter().chain(others).enumerate() {
        if n == 128 {
            break;
        }
        // Before KiCad 6 the only name a copper layer had was the user's.
        let name: Arc<str> = match n {
            n if version >= 20200922 || n > last => written.clone(),
            0 => "F.Cu".into(),
            n if n == last => "B.Cu".into(),
            n => format!("In{n}.Cu").into(),
        };
        let (kind, side) = layer_kind(&name, usage);
        let title = if version < 20200922 {
            Some(written.clone())
        } else {
            title
        };
        let only: LayerSet = std::iter::once(LayerId(n as u8)).collect();
        named.insert(written.as_bytes().to_vec(), only);
        named.insert(name.as_bytes().to_vec(), only);
        layers.push(Layer {
            title: title.filter(|t| *t != name),
            name,
            kind,
            side,
        });
    }
    name_groups(&layers, &mut named);
    (layers, named)
}

/// Names that stand for several layers, such as `*.Cu`.
fn name_groups(layers: &[Layer], named: &mut HashMap<Vec<u8>, LayerSet>) {
    let all = |wanted: &dyn Fn(&str) -> bool| {
        let ids = layers.iter().enumerate().filter(|(_, l)| wanted(&l.name));
        ids.map(|(n, _)| LayerId(n as u8)).collect::<LayerSet>()
    };
    for ending in ["Cu", "Mask", "Paste", "SilkS", "Adhes", "Fab", "CrtYd"] {
        let kind = |n: &str| n.split_once('.').is_some_and(|(_, k)| k == ending);
        named.insert(format!("*.{ending}").into_bytes(), all(&kind));
    }
    named.insert(b"*In.Cu".to_vec(), all(&|n| n.starts_with("In") && n.ends_with(".Cu")));
    named.insert(b"F&B.Cu".to_vec(), all(&|n| matches!(n, "F.Cu" | "B.Cu")));
}

/// Reads the footprint in a library's file, as it would be on a board with these layers. What is on none of
/// them is left out.
pub(crate) fn read_footprint(tree: &Tree, layers: &[Layer]) -> Option<Footprint> {
    let of = |(n, layer): (usize, &Layer)| (layer.name.as_bytes().to_vec(), LayerSet(1 << n));
    let mut named: HashMap<_, _> = layers.iter().take(128).enumerate().map(of).collect();
    name_groups(layers, &mut named);
    let reader = Reader {
        version: tree.version(),
        layers: layers.to_vec(),
        named,
        nets: Nets::default(),
        mask_margin: 0,
    };
    let mut out = Out::default();
    reader.footprint(tree.root(), &mut out);
    out.footprints.pop().map(|(footprint, _)| footprint)
}

impl<'a> Reader<'a> {
    /// Every layer a list names. Layers the board does not use are left out.
    fn layer_set(&self, node: Node<'a>) -> LayerSet {
        let sets = node.args().filter_map(|l| self.named.get(unquoted(l.raw())));
        LayerSet(sets.fold(0, |all, set| all | set.0))
    }

    /// The layer of an item. Without one that the board has, the item cannot be shown.
    pub fn layer(&self, node: Option<Node<'a>>, item: Node<'a>, notes: &mut Notes<'a>) -> Option<LayerId> {
        let found = node.and_then(|n| self.named.get(unquoted(n.arg(0)?.raw())));
        let layer = found.and_then(|set| set.iter().next());
        if layer.is_none() {
            notes.add(NoteKind::LeftOut, b"an item on a layer the board does not use", item);
        }
        layer
    }

    fn is_copper(&self, layer: LayerId) -> bool {
        matches!(self.layers[layer.0 as usize].kind, LayerKind::Copper(_))
    }

    fn copper(&self) -> LayerSet {
        (0..self.layers.len() as u8)
            .map(LayerId)
            .filter(|&l| self.is_copper(l))
            .collect()
    }

    fn is_edge(&self, layer: LayerId) -> bool {
        self.layers[layer.0 as usize].kind == LayerKind::Edge
    }

    /// Text as it is written today, whichever version wrote it.
    pub fn words(&self, node: Node<'a>) -> Arc<str> {
        let text = node.text();
        if self.version < 20210606 {
            new_overbars(&text).into()
        } else {
            text.into()
        }
    }

    /// The layer of a drawn item, and the mask layer it opens as well, if any.
    fn layer_and_mask(&self, layers: Node<'a>) -> (Option<LayerId>, Option<LayerId>) {
        let set = self.layer_set(layers);
        let mask = |l: &LayerId| self.layers[l.0 as usize].kind == LayerKind::Mask;
        let main = set.iter().find(|l| !mask(l)).or_else(|| set.iter().next());
        (main, set.iter().find(|l| mask(l) && Some(*l) != main))
    }

    /// A drawn line, arc, circle, box or outline. One that opens the mask as well gives two shapes.
    fn shape(&self, node: Node<'a>, out: &mut Out<'a>) {
        let on = self.shape_on(node, None, &mut out.notes);
        out.shapes.extend(on);
    }

    /// `on` is the layer for shapes that do not name one, as in a pad.
    fn shape_on(&self, node: Node<'a>, on: Option<LayerId>, notes: &mut Notes<'a>) -> Vec<Shape> {
        let (mut start, mut mid, mut end, mut centre) = (None, None, None, None);
        let (mut angle, mut radius, mut pts) = (None, 0, None);
        let (mut width, mut style, mut fill) = (0, LineStyle::Solid, None);
        let (mut layer, mut mask, mut margin, mut net) = (on, None, None, NetId::NONE);
        for c in node.args() {
            match c.word() {
                b"start" => start = point(c),
                b"mid" => mid = point(c),
                b"end" => end = point(c),
                b"center" => centre = point(c),
                b"angle" => angle = first_number(c),
                b"radius" => radius = first_length(c).unwrap_or(0),
                b"pts" => pts = Some(c),
                b"width" => width = first_length(c).unwrap_or(0),
                b"stroke" => {
                    let s = stroke(c, notes);
                    width = s.width;
                    style = s.style.unwrap_or_default();
                }
                b"fill" => {
                    fill = Some(
                        match c
                            .args()
                            .find_map(|f| if f.is_list() { f.arg(0) } else { Some(f) })
                            .map_or(&b""[..], Node::raw)
                        {
                            b"yes" | b"solid" => Fill::Solid,
                            b"hatch" => Fill::Hatch,
                            b"reverse_hatch" => Fill::ReverseHatch,
                            b"cross_hatch" => Fill::CrossHatch,
                            _ => Fill::None,
                        },
                    );
                }
                b"layer" => layer = self.layer(Some(c), node, notes),
                b"layers" => (layer, mask) = self.layer_and_mask(c),
                b"solder_mask_margin" => margin = first_length(c),
                b"net" => net = self.nets.find(c, notes),
                _ => notes.unknown(c),
            }
        }
        let head = node.head();
        let kind = match head.get(3..).unwrap_or_default() {
            b"line" | b"vector" => start.zip(end).map(|(start, end)| ShapeKind::Line { start, end }),
            b"arc" if self.version <= 20210925 && mid.is_none() => {
                // Old arcs give the centre, then the start, then how far they go clockwise.
                start.zip(end).zip(angle).map(|((centre, start), angle)| {
                    let at = |turn: f64| (start - centre).rotated(-turn) + centre;
                    ShapeKind::Arc(Arc3 {
                        start,
                        mid: at(angle / 2.0),
                        end: at(angle),
                    })
                })
            }
            b"arc" => start
                .zip(mid)
                .zip(end)
                .map(|((start, mid), end)| ShapeKind::Arc(Arc3 { start, mid, end })),
            b"circle" => centre.zip(end).map(|(centre, end)| ShapeKind::Circle {
                centre,
                radius: centre.distance(end).round() as Nm,
            }),
            b"rect" => start.zip(end).map(|(a, b)| ShapeKind::Rect { a, b, radius }),
            b"poly" => {
                let corners = pts.map(|p| points(p, notes)).filter(|p| !p.is_empty());
                corners.map(|p| ShapeKind::Polygon(vec![p]))
            }
            b"curve" => {
                let p = pts.map(|p| points(p, notes)).unwrap_or_default();
                <[Point; 4]>::try_from(p).ok().map(ShapeKind::Bezier)
            }
            _ => None,
        };
        let Some(kind) = kind else {
            notes.problem("a drawing without all of its points", node);
            return Vec::new();
        };
        let Some(layer) = layer else { return Vec::new() };
        let fill = fill.unwrap_or_else(|| match kind {
            ShapeKind::Rect { .. } | ShapeKind::Circle { .. } if width == 0 => Fill::Solid,
            ShapeKind::Polygon(_) if !self.is_edge(layer) => Fill::Solid,
            _ => Fill::None,
        });
        if width <= 0 {
            width = if fill == Fill::None { MM / 10 } else { 0 };
        }
        let shape = Shape {
            kind,
            width,
            style,
            fill,
            layer,
            net,
            src: Some(node.id()),
        };
        let opening = mask.map(|layer| Shape {
            layer,
            net: NetId::NONE,
            width: width + 2 * margin.unwrap_or(self.mask_margin).max(-width / 2),
            ..shape.clone()
        });
        std::iter::once(shape).chain(opening).collect()
    }

    fn track(&self, node: Node<'a>, out: &mut Out<'a>) {
        let notes = &mut out.notes;
        let (mut start, mut mid, mut end) = (None, None, None);
        let (mut width, mut net, mut locked) = (0, NetId::NONE, false);
        let (mut layer, mut mask, mut margin) = (None, None, None);
        for c in node.args() {
            match c.word() {
                b"start" => start = point(c),
                b"mid" => mid = point(c),
                b"end" => end = point(c),
                b"width" => width = first_length(c).unwrap_or(0),
                b"layer" => layer = self.layer(Some(c), node, notes),
                b"layers" => (layer, mask) = self.layer_and_mask(c),
                b"net" => net = self.nets.find(c, notes),
                b"locked" => locked = c.is_on(),
                b"solder_mask_margin" => margin = first_length(c),
                _ => notes.unknown(c),
            }
        }
        let (Some(start), Some(end)) = (start, end) else {
            notes.problem("a track without both ends", node);
            return;
        };
        let arc = mid.and_then(|mid| settled(Arc3 { start, mid, end }));
        let shape = arc.map_or(TrackShape::Line { start, end }, TrackShape::Arc);
        let Some(layer) = layer.filter(|&l| self.is_copper(l)) else {
            notes.problem("a track that is not on copper", node);
            return;
        };
        let src = Some(node.id());
        out.tracks.push(Track {
            shape,
            width,
            layer,
            net,
            locked,
            src,
        });
        if let Some(mask) = mask {
            out.shapes.push(Shape {
                kind: match shape {
                    TrackShape::Line { start, end } => ShapeKind::Line { start, end },
                    TrackShape::Arc(arc) => ShapeKind::Arc(arc),
                },
                width: (width + 2 * margin.unwrap_or(self.mask_margin)).max(0),
                style: LineStyle::Solid,
                fill: Fill::None,
                layer: mask,
                net: NetId::NONE,
                src,
            });
        }
    }

    fn via(&self, node: Node<'a>, out: &mut Out<'a>) {
        let notes = &mut out.notes;
        let (mut at, mut size, mut drill, mut net, mut locked) = (None, None, 0, NetId::NONE, false);
        let (mut kind, mut ends, mut rings) = (ViaKind::Through, LayerSet::default(), Rings::default());
        for c in node.args() {
            match c.word() {
                b"blind" => kind = ViaKind::Blind,
                b"buried" => kind = ViaKind::Buried,
                b"micro" => kind = ViaKind::Micro,
                b"at" => at = point(c),
                b"size" => size = first_length(c),
                b"drill" => drill = first_length(c).unwrap_or(0),
                b"layers" => ends = self.layer_set(c),
                b"net" => net = self.nets.find(c, notes),
                b"locked" => locked = c.is_on(),
                b"free" => {}
                // Tented is usual, and the others are not.
                b"tenting" if !sides(c, b"no") => {}
                b"covering" | b"plugging" | b"filling" | b"capping" if !sides(c, b"yes") => {}
                b"tenting" | b"covering" | b"plugging" | b"filling" | b"capping" => notes.left_out(c),
                b"teardrops"
                | b"padstack"
                | b"backdrill"
                | b"tertiary_drill"
                | b"front_post_machining"
                | b"back_post_machining" => notes.left_out(c),
                _ => self.ring(c, &mut rings, notes),
            }
        }
        let (Some(at), Some(size)) = (at, size) else {
            notes.problem("a via without a place or size", node);
            return;
        };
        let copper = self.copper();
        let mut ends = ends.iter().filter(|&l| copper.contains(l));
        let outer = (LayerId(0), copper.iter().last().unwrap_or(LayerId(0)));
        let span = match (kind, ends.next(), ends.next()) {
            (ViaKind::Through, ..) => outer,
            (_, Some(a), Some(b)) => (a, b),
            _ => {
                notes.problem("a via that does not say which layers it joins", node);
                outer
            }
        };
        let pads = copper.iter().filter(|l| (span.0..=span.1).contains(l)).collect();
        out.vias.push((
            Via {
                at,
                size,
                drill,
                kind,
                span,
                pads,
                net,
                locked,
                src: Some(node.id()),
            },
            rings,
        ));
    }

    /// The words of vias and pads that say where unused rings go.
    fn ring(&self, c: Node<'a>, rings: &mut Rings, notes: &mut Notes<'a>) {
        match c.word() {
            b"remove_unused_layers" => rings.remove = c.is_on(),
            b"keep_end_layers" => rings.keep_ends = c.is_on(),
            b"start_end_only" => rings.ends_only = c.is_on(),
            b"zone_layer_connections" => rings.zones = self.layer_set(c),
            _ => notes.unknown(c),
        }
    }

    /// `node` holds the text's place, layer and effects. `value` is what it says.
    pub fn text(&self, node: Node<'a>, value: Arc<str>, frame: &Frame, notes: &mut Notes<'a>) -> Option<Text> {
        let (mut at, mut angle, mut upright) = (Point::ZERO, 0.0, frame.in_footprint);
        let (mut layer, mut knockout, mut hidden) = (None, false, false);
        let (mut drawn, mut outlines) = (None, None);
        for c in node
            .args()
            .filter(|c| c.is_list() || matches!(c.raw(), b"hide" | b"unlocked"))
        {
            match c.word() {
                b"at" => {
                    at = point(c).unwrap_or_default();
                    angle = c.arg(2).and_then(Node::number).unwrap_or(0.0);
                    upright &= !c.has("unlocked");
                }
                b"layer" => {
                    layer = Some(c);
                    knockout = c.has("knockout");
                }
                b"unlocked" => upright &= !c.is_on(),
                b"hide" => hidden = c.is_on(),
                b"effects" => {
                    let e = effects(Some(c), DEFAULT_TEXT, notes);
                    hidden |= e.hidden;
                    drawn = Some(e.style);
                }
                b"render_cache" => outlines = Some(self.outlines(c, frame, notes)),
                _ => notes.unknown(c),
            }
        }
        // A property without effects has no place on the board.
        let layer = self.layer(layer, node, notes)?;
        Some(Text {
            text: value,
            at,
            angle: if upright {
                upright_angle(angle)
            } else {
                angle.rem_euclid(360.0)
            },
            style: drawn.unwrap_or_else(|| effects(None, DEFAULT_TEXT, notes).style),
            layer,
            knockout,
            outlines,
            visible: !(hidden && frame.in_footprint),
            src: Some(node.id()),
        })
    }

    /// What KiCad worked out for text in an outline font. The file has it in board coordinates.
    pub fn outlines(&self, cache: Node<'a>, frame: &Frame, notes: &mut Notes<'a>) -> Arc<Vec<Polygon>> {
        let mut glyphs = Vec::new();
        for polygon in cache.all("polygon") {
            let mut glyph: Polygon = Vec::new();
            for pts in polygon.all("pts") {
                let ring = points(pts, notes);
                glyph.push(ring.into_iter().map(|p| frame.local(p)).collect());
            }
            glyphs.push(glyph);
        }
        Arc::new(glyphs)
    }

    fn pad(&self, node: Node<'a>, footprint: &mut Footprint, margins: &Margins, notes: &mut Notes<'a>) -> Rings {
        let word = |n: usize| node.arg(n).map_or(&b""[..], Node::raw);
        let kind = match word(1) {
            b"smd" => PadKind::Smd,
            b"connect" => PadKind::Edge,
            b"np_thru_hole" => PadKind::Unplated,
            b"thru_hole" => PadKind::Through,
            _ => {
                notes.problem("a pad of an unknown kind", node);
                PadKind::Smd
            }
        };
        let (mut at, mut angle, mut size, mut offset) = (Point::ZERO, 0.0, (0, 0), Point::ZERO);
        let (mut drill, mut set, mut net) = (None, LayerSet::default(), NetId::NONE);
        let (mut function, mut own, mut clearance) = (None, Margins::default(), None);
        let (mut ratio, mut chamfer, mut corners, mut delta) = (0.25, 0.0, [false; 4], Point::ZERO);
        let (mut rect, mut primitives, mut rings) = (false, None, Rings::default());
        for c in node.args().skip(3) {
            match c.word() {
                b"at" => {
                    at = point(c).unwrap_or_default();
                    angle = c.arg(2).and_then(Node::number).unwrap_or(0.0);
                }
                // Boards from other programs may have a height below zero.
                b"size" => size = pair(c).map_or((0, 0), |(w, h)| (w.abs(), h.abs())),
                b"rect_delta" => delta = point(c).unwrap_or_default(),
                b"drill" => {
                    let mut sizes = c.args().filter_map(Node::length);
                    let first = sizes.next();
                    drill = first.map(|w| (w, sizes.next().unwrap_or(w)));
                    offset = c.get("offset").and_then(point).unwrap_or_default();
                }
                b"layers" => set = self.layer_set(c),
                b"net" => net = self.nets.find(c, notes),
                b"pinfunction" => function = c.arg(0).map(arc_str),
                b"roundrect_rratio" => ratio = first_number(c).unwrap_or(0.25),
                b"chamfer_ratio" => chamfer = first_number(c).unwrap_or(0.0),
                b"chamfer" => {
                    corners = ["top_left", "top_right", "bottom_right", "bottom_left"].map(|corner| c.has(corner));
                }
                b"options" => {
                    for o in c.args() {
                        match o.head() {
                            b"anchor" => rect = o.has("rect"),
                            b"clearance" => {
                                if o.has("convexhull") {
                                    notes.approximate("a custom pad that zones avoid as a whole", o);
                                }
                            }
                            _ => notes.unknown(o),
                        }
                    }
                }
                b"primitives" => primitives = Some(c),
                b"clearance" => clearance = self.local(first_length(c)),
                b"pintype" | b"locked" => {}
                b"teardrops"
                | b"padstack"
                | b"backdrill"
                | b"tertiary_drill"
                | b"front_post_machining"
                | b"back_post_machining"
                | b"property"
                | b"zone_connect"
                | b"thermal_width"
                | b"tenting"
                | b"thermal_bridge_width"
                | b"thermal_bridge_angle"
                | b"thermal_gap"
                | b"die_length"
                | b"die_delay" => notes.left_out(c),
                _ if margins_word(c) => own.read(c, self),
                _ => self.ring(c, &mut rings, notes),
            }
        }
        if size.0 <= 0 || size.1 <= 0 {
            notes.problem("a pad without a size, which was made 1 µm wide", node);
            size = (1000, 1000);
        }
        if matches!(kind, PadKind::Smd | PadKind::Edge) {
            drill = None;
        }
        let copper = self.copper();
        // A hole as large as its pad leaves no copper.
        if let (PadKind::Unplated, Some(d), true) = (kind, drill, offset == Point::ZERO)
            && matches!(word(2), b"circle" | b"oval")
            && d.0 >= size.0
            && (d.1 >= size.1 || word(2) == b"circle")
        {
            set.0 &= !copper.0;
        }
        let cut = chamfer > 0.0 || corners != [false; 4];
        let shape = match word(2) {
            _ if cut => PadShape::Chamfered {
                ratio: chamfer,
                round: if word(2) == b"roundrect" { ratio } else { 0.0 },
                corners,
            },
            b"circle" => PadShape::Circle,
            b"rect" => PadShape::Rect,
            b"oval" => PadShape::Oval,
            b"roundrect" => PadShape::RoundRect { ratio },
            b"trapezoid" => PadShape::Trapezoid { delta },
            b"custom" => {
                let on = set.iter().next().unwrap_or(LayerId(0));
                let mut parts = Vec::new();
                for p in primitives.into_iter().flat_map(Node::args) {
                    match p.head() {
                        // These only say where the number and the spokes go.
                        b"gr_bbox" | b"gr_vector" => notes.left_out(p),
                        _ => parts.extend(self.shape_on(p, Some(on), notes)),
                    }
                }
                PadShape::Custom { rect, parts }
            }
            _ => {
                notes.problem("a pad of an unknown shape", node);
                PadShape::Rect
            }
        };
        footprint.pads.push(Pad {
            number: node.arg(0).map(arc_str).unwrap_or_default(),
            kind,
            shape,
            at,
            angle: angle.rem_euclid(360.0),
            size,
            offset,
            drill,
            layers: set,
            net,
            function,
            mask_margin: own.mask.or(margins.mask),
            paste_margin: own.paste.or(margins.paste),
            paste_ratio: own.ratio.or(margins.ratio),
            clearance,
            src: Some(node.id()),
        });
        rings
    }

    /// A zero in older files meant that the item has no value of its own.
    fn local<T: PartialEq + Default>(&self, value: Option<T>) -> Option<T> {
        value.filter(|v| self.version > 20240201 || *v != T::default())
    }

    fn footprint(&self, node: Node<'a>, out: &mut Out<'a>) {
        let at = node.get("at");
        let frame = Frame {
            place: Placement {
                at: at.and_then(point).unwrap_or_default(),
                angle: at.and_then(|a| a.arg(2)?.number()).unwrap_or(0.0),
            },
            in_footprint: true,
        };
        let bottom = node
            .get("layer")
            .and_then(|l| self.named.get(unquoted(l.arg(0)?.raw())));
        let bottom = bottom
            .and_then(|set| set.iter().next())
            .is_some_and(|l| self.layers[l.0 as usize].side == Side::Bottom);
        let mut f = Footprint {
            library: node.arg(0).filter(|n| !n.is_list()).map(arc_str).unwrap_or_default(),
            uuid: Arc::default(),
            place: frame.place,
            side: if bottom { Side::Bottom } else { Side::Top },
            locked: false,
            properties: Vec::new(),
            description: None,
            path: None,
            flags: FootprintFlags::default(),
            pads: Vec::new(),
            shapes: Vec::new(),
            texts: Vec::new(),
            zones: Vec::new(),
            models: Vec::new(),
            net_ties: Vec::new(),
            clearance: None,
            src: Some(node.id()),
        };
        // Pads may come before the margins they take from the footprint.
        let mut margins = Margins::default();
        node.args()
            .filter(|c| margins_word(*c))
            .for_each(|c| margins.read(c, self));
        // Drawn items go through the same code as on the board, so they need a place of their own.
        let mut inner = Out::default();
        let mut rings = Vec::new();
        let (mut tags, mut any_attr) = (Arc::default(), false);
        for c in node.args().skip(1) {
            let notes = &mut inner.notes;
            match c.word() {
                b"at" | b"layer" => {}
                b"pad" => rings.push(self.pad(c, &mut f, &margins, notes)),
                b"uuid" | b"tstamp" => f.uuid = first_str(c),
                b"locked" => f.locked = c.is_on(),
                b"descr" => f.description = c.arg(0).map(arc_str),
                b"tags" => tags = first_str(c),
                b"path" => f.path = c.arg(0).map(arc_str),
                b"property" => self.property(c, &mut f, &frame, notes),
                b"sheetname" => set_property(&mut f, "Sheetname", first_str(c), None),
                b"sheetfile" => set_property(&mut f, "Sheetfile", first_str(c), None),
                b"fp_text" => self.footprint_text(c, &mut f, &frame, notes),
                b"clearance" => f.clearance = self.local(first_length(c)),
                b"attr" => {
                    any_attr = true;
                    for a in c.args() {
                        match a.raw() {
                            b"smd" => f.flags.smd = true,
                            b"through_hole" => f.flags.through_hole = true,
                            b"board_only" => f.flags.board_only = true,
                            b"exclude_from_pos_files" => f.flags.not_in_positions = true,
                            b"exclude_from_bom" => f.flags.not_in_bom = true,
                            b"dnp" => f.flags.do_not_fit = true,
                            b"virtual" => (f.flags.not_in_positions, f.flags.not_in_bom) = (true, true),
                            b"allow_missing_courtyard" | b"allow_soldermask_bridges" => notes.left_out(a),
                            _ => notes.unknown(a),
                        }
                    }
                }
                b"net_tie_pad_groups" => {
                    for group in c.args() {
                        let names = group.text();
                        let names = names.split(',').map(|n| n.trim().into()).collect();
                        f.net_ties.push(names);
                    }
                }
                b"model" => f.models.push(model(c, notes)),
                b"zone" => self.zone(c, &mut inner),
                b"placed" | b"autoplace_cost90" | b"autoplace_cost180" | b"embedded_fonts" => {}
                b"stackup"
                | b"units"
                | b"private_layers"
                | b"duplicate_pad_numbers_are_jumpers"
                | b"jumper_pad_groups"
                | b"zone_connect"
                | b"thermal_width"
                | b"thermal_gap"
                | b"group"
                | b"embedded_files"
                | b"component_classes"
                | b"variant" => notes.left_out(c),
                _ if margins_word(c) => {}
                _ => self.drawing(c, &frame, &mut inner),
            }
        }
        if self.version < 20200826 && !any_attr {
            f.flags.through_hole = true;
        }
        if self.version <= 20220815 && tags.starts_with("net tie") {
            f.net_ties.push(f.pads.iter().map(|p| p.number.clone()).collect());
        }
        f.shapes = inner.shapes;
        f.texts.append(&mut inner.texts);
        f.zones = inner.zones;
        out.notes.merge(inner.notes);
        out.footprints.push((f, rings));
    }

    fn property(&self, c: Node<'a>, f: &mut Footprint, frame: &Frame, notes: &mut Notes<'a>) {
        let (Some(name), Some(value)) = (c.arg(0), c.arg(1)) else {
            notes.problem("a property without a name and value", c);
            return;
        };
        // Before KiCad 8 only the reference and value were drawn, and those were not properties.
        let drawn = self.version >= 20230620 && c.get("layer").is_some();
        let value = self.words(value);
        let text = drawn.then(|| self.text(c, value.clone(), frame, notes)).flatten();
        set_property(f, &name.text(), value, text);
    }

    fn footprint_text(&self, c: Node<'a>, f: &mut Footprint, frame: &Frame, notes: &mut Notes<'a>) {
        let value = c.args().skip(1).find(|v| !v.is_list() && !matches!(v.raw(), b"locked"));
        let value = value.map(|v| self.words(v)).unwrap_or_default();
        let value: Arc<str> = value.replace("%V", "${VALUE}").replace("%R", "${REFERENCE}").into();
        let text = self.text(c, value.clone(), frame, notes);
        match c.arg(0).map_or(&b""[..], Node::raw) {
            b"reference" => set_property(f, "Reference", value, text),
            b"value" => set_property(f, "Value", value, text),
            _ => f.texts.extend(text),
        }
    }

    fn zone(&self, node: Node<'a>, out: &mut Out<'a>) {
        let mut z = Zone {
            name: None,
            net: NetId::NONE,
            layers: LayerSet::default(),
            outline: Vec::new(),
            fills: Vec::new(),
            priority: 0,
            clearance: MM / 2,
            min_width: MM / 4,
            join: PadJoin::Spokes,
            spoke_gap: MM / 2,
            spoke_width: MM / 2,
            keepout: None,
            teardrop: false,
            locked: false,
            src: Some(node.id()),
        };
        let notes = &mut out.notes;
        let mut old_strokes = self.version < 20250210;
        let mut named = None;
        for c in node.args() {
            match c.word() {
                b"net" => z.net = self.nets.find(c, notes),
                b"net_name" => named = c.arg(0),
                b"layer" | b"layers" => z.layers = self.layer_set(c),
                b"name" => z.name = c.arg(0).map(arc_str).filter(|n| !n.is_empty()),
                b"priority" => z.priority = c.arg(0).and_then(Node::integer).unwrap_or(0).max(0) as u32,
                b"locked" => z.locked = c.is_on(),
                b"connect_pads" => {
                    for p in c.args() {
                        match p.word() {
                            b"yes" => z.join = PadJoin::Solid,
                            b"no" => z.join = PadJoin::None,
                            b"thru_hole_only" => z.join = PadJoin::SpokesOnHoles,
                            b"clearance" => z.clearance = first_length(p).unwrap_or(z.clearance),
                            _ => notes.unknown(p),
                        }
                    }
                }
                b"min_thickness" => z.min_width = first_length(c).unwrap_or(z.min_width),
                b"filled_areas_thickness" => old_strokes &= c.is_on(),
                b"fill" => {
                    for p in c.args() {
                        match p.word() {
                            b"yes" | b"no" | b"arc_segments" => {}
                            b"thermal_gap" => z.spoke_gap = first_length(p).unwrap_or(z.spoke_gap),
                            b"thermal_bridge_width" => z.spoke_width = first_length(p).unwrap_or(z.spoke_width),
                            // The fill itself is in the file, so these only matter for filling again.
                            b"mode"
                            | b"hatch_thickness"
                            | b"hatch_gap"
                            | b"hatch_orientation"
                            | b"hatch_smoothing_level"
                            | b"hatch_smoothing_value"
                            | b"hatch_border_algorithm"
                            | b"hatch_min_hole_area"
                            | b"smoothing"
                            | b"radius"
                            | b"island_removal_mode"
                            | b"island_area_min" => notes.left_out(p),
                            _ => notes.unknown(p),
                        }
                    }
                }
                b"keepout" => {
                    let forbids = |what| c.get(what).is_some_and(|w| w.has("not_allowed"));
                    z.keepout = Some(Keepout {
                        tracks: forbids("tracks"),
                        vias: forbids("vias"),
                        pads: forbids("pads"),
                        copper: forbids("copperpour"),
                        footprints: forbids("footprints"),
                    });
                }
                b"placement" => {
                    z.keepout.get_or_insert_default();
                    notes.left_out(c);
                }
                b"polygon" => {
                    let ring = c.get("pts").map(|p| points(p, notes)).unwrap_or_default();
                    if !ring.is_empty() {
                        z.outline.push(ring);
                    }
                }
                b"filled_polygon" => {
                    let layer = match c.get("layer") {
                        Some(l) => self.named.get(unquoted(l.arg(0).map_or(b"", Node::raw))),
                        None => Some(&z.layers),
                    };
                    let Some(layer) = layer.and_then(|set| set.iter().next()) else {
                        notes.problem("a zone's copper on a layer the board does not have", c);
                        continue;
                    };
                    z.fills.push(ZoneFill {
                        layer,
                        outline: c.get("pts").map(|p| points(p, notes)).unwrap_or_default(),
                        island: c.args().any(|i| i.word() == b"island" && i.is_on()),
                    });
                }
                b"fill_segments" | b"property" => notes.left_out(c),
                b"attr" => z.teardrop = c.get("teardrop").is_some(),
                // How the outline is hatched on screen.
                b"hatch" => {}
                _ => notes.unknown(c),
            }
        }
        if z.outline.is_empty() {
            notes.problem("a zone without an outline", node);
            return;
        }
        let has_net = z.keepout.is_none() && z.layers.0 & self.copper().0 != 0;
        if !has_net {
            z.net = NetId::NONE;
        } else if let Some(name) = named.filter(|n| !unquoted(n.raw()).is_empty()) {
            // Zones that give a name as well as a number go by the name.
            z.net = self.nets.by_name.get(unquoted(name.raw())).copied().unwrap_or(z.net);
        }
        if old_strokes && !z.fills.is_empty() && z.keepout.is_none() {
            notes.approximate("a zone's copper from before KiCad 6, without the line round it", node);
        }
        out.zones.push(Arc::new(z));
    }

    /// Whatever may stand both on a board and in a footprint.
    fn drawing(&self, node: Node<'a>, frame: &Frame, out: &mut Out<'a>) {
        match node.head() {
            b"gr_line" | b"gr_arc" | b"gr_circle" | b"gr_rect" | b"gr_poly" | b"gr_curve" | b"fp_line" | b"fp_arc"
            | b"fp_circle" | b"fp_rect" | b"fp_poly" | b"fp_curve" => self.shape(node, out),
            b"dimension" => self.dimension(node, frame, out),
            b"gr_text_box" | b"fp_text_box" => self.text_box(node, frame, out),
            b"table" => self.table(node, frame, out),
            b"image" | b"barcode" | b"point" => out.notes.left_out(node),
            _ => out.notes.unknown(node),
        }
    }

    /// One item of the board.
    fn item(&self, node: Node<'a>, out: &mut Out<'a>) {
        let frame = Frame {
            place: Placement::default(),
            in_footprint: false,
        };
        match node.head() {
            b"segment" | b"arc" => self.track(node, out),
            b"via" => self.via(node, out),
            b"footprint" | b"module" => self.footprint(node, out),
            b"zone" => self.zone(node, out),
            b"gr_text" => {
                let value = node.args().find(|v| !v.is_list() && v.raw() != b"locked");
                let value = value.map(|v| self.words(v)).unwrap_or_default();
                let text = self.text(node, value, &frame, &mut out.notes);
                out.texts.extend(text);
            }
            b"target" => self.target(node, out),
            b"group" | b"generated" => {
                let members = node.get("members").into_iter().flat_map(Node::args).map(arc_str);
                let name = node
                    .arg(0)
                    .filter(|n| !n.is_list())
                    .or_else(|| node.get("name")?.arg(0));
                out.groups.push(Group {
                    name: name.map(arc_str).unwrap_or_default(),
                    members: members.collect(),
                });
                // Its tracks are on the board like any others. Only how they were made is not kept.
                if node.head() == b"generated" {
                    out.notes.left_out(node);
                }
            }
            _ => self.drawing(node, &frame, out),
        }
    }
}

/// Whether a setting such as `(tenting (front yes) (back no))` has `value` for either side.
fn sides(node: Node, value: &[u8]) -> bool {
    node.args()
        .any(|n| n.raw() == value || n.arg(0).is_some_and(|v| v.raw() == value))
}

/// Text whose size the file does not give.
pub(crate) const DEFAULT_TEXT: Nm = 1_524_000;

/// Turned by half a turn if it would be upside down.
fn upright_angle(angle: f64) -> f64 {
    let a = angle.rem_euclid(180.0);
    if a > 90.0 { a - 180.0 } else { a }
}

fn set_property(f: &mut Footprint, name: &str, value: Arc<str>, text: Option<Text>) {
    match f.properties.iter_mut().find(|p| &*p.name == name) {
        Some(p) => (p.value, p.text) = (value, text),
        None => f.properties.push(Property {
            name: name.into(),
            value,
            text,
        }),
    }
}

/// Mask and paste sizes that a pad or a footprint sets for itself.
#[derive(Default)]
struct Margins {
    mask: Option<Nm>,
    paste: Option<Nm>,
    ratio: Option<f64>,
}

fn margins_word(c: Node) -> bool {
    matches!(
        c.head(),
        b"solder_mask_margin" | b"solder_paste_margin" | b"solder_paste_margin_ratio" | b"solder_paste_ratio"
    )
}

impl Margins {
    fn read(&mut self, c: Node, reader: &Reader) {
        match c.head() {
            b"solder_mask_margin" => self.mask = reader.local(first_length(c)),
            b"solder_paste_margin" => self.paste = reader.local(first_length(c)),
            _ => self.ratio = reader.local(first_number(c)),
        }
    }
}

fn model<'a>(node: Node<'a>, notes: &mut Notes<'a>) -> Model3d {
    let mut m = Model3d {
        path: first_str(node),
        visible: true,
        opacity: 1.0,
        offset: [0.0; 3],
        scale: [1.0; 3],
        rotate: [0.0; 3],
    };
    for c in node.args().skip(1) {
        let xyz = |default: f64| {
            let values = c.get("xyz");
            [0, 1, 2].map(|n| values.and_then(|v| v.arg(n)?.number()).unwrap_or(default))
        };
        match c.word() {
            b"hide" => m.visible = !c.is_on(),
            b"opacity" => m.opacity = first_number(c).unwrap_or(1.0),
            b"offset" => m.offset = xyz(0.0),
            // Before KiCad 5 this was in inches.
            b"at" => m.offset = xyz(0.0).map(|v| v * 25.4),
            b"scale" => m.scale = xyz(1.0),
            b"rotate" => m.rotate = xyz(0.0),
            _ => notes.unknown(c),
        }
    }
    m
}

fn stackup<'a>(
    node: Node<'a>,
    layers: &[Layer],
    finish: &mut Option<Arc<str>>,
    notes: &mut Notes<'a>,
) -> Vec<StackLayer> {
    let mut stack: Vec<StackLayer> = Vec::new();
    for c in node.args() {
        if c.head() != b"layer" {
            match c.head() {
                b"copper_finish" => *finish = c.arg(0).map(arc_str),
                b"edge_plating" | b"dielectric_constraints" | b"edge_connector" => notes.left_out(c),
                b"castellated_pads" => {}
                _ => notes.unknown(c),
            }
            continue;
        }
        let name = first_str(c);
        let on_board = layers.iter().position(|l| l.name == name);
        if on_board.is_some() && stack.iter().any(|s| s.name == name) {
            notes.problem("a second stack after the first", c);
            break;
        }
        let blank = StackLayer {
            name,
            kind: match on_board {
                Some(n) if matches!(layers[n].kind, LayerKind::Copper(_)) => StackKind::Copper(LayerId(n as u8)),
                Some(_) => StackKind::Finish,
                None => StackKind::Core,
            },
            thickness: 0,
            material: None,
            colour: None,
            permittivity: None,
            loss_tangent: None,
            roughness: None,
        };
        let mut layer = blank.clone();
        for p in c.args().skip(1) {
            match p.word() {
                // One layer of insulation may be made of several sheets.
                b"addsublayer" => {
                    let sheet = StackLayer {
                        kind: layer.kind,
                        ..blank.clone()
                    };
                    stack.push(std::mem::replace(&mut layer, sheet));
                }
                b"type" => {
                    if on_board.is_none() && first_str(p).eq_ignore_ascii_case("prepreg") {
                        layer.kind = StackKind::Prepreg;
                    }
                }
                b"thickness" => layer.thickness = first_length(p).unwrap_or(0),
                b"material" => layer.material = p.arg(0).map(arc_str),
                b"color" => layer.colour = p.arg(0).map(arc_str),
                b"epsilon_r" => layer.permittivity = first_number(p),
                b"loss_tangent" => layer.loss_tangent = first_number(p),
                _ => notes.unknown(p),
            }
        }
        stack.push(layer);
    }
    stack
}

/// What stands once at the start of a board.
#[derive(Default)]
struct Header {
    thickness: Nm,
    title: Title,
    limits: Limits,
    stackup: Vec<StackLayer>,
    finish: Option<Arc<str>>,
}

fn setup<'a>(node: Node<'a>, project: &mut Project, header: &mut Header, layers: &[Layer], notes: &mut Notes<'a>) {
    // Until KiCad 6 the board kept the settings that are in the project now, which wins if it has them.
    let limits = &mut header.limits;
    let class = &mut project.classes[0];
    for c in node.args() {
        let old = |slot: &mut Option<Nm>| *slot = slot.or_else(|| first_length(c));
        match c.head() {
            b"stackup" => header.stackup = stackup(c, layers, &mut header.finish, notes),
            b"pad_to_mask_clearance" => limits.mask_margin = first_length(c).unwrap_or(0),
            b"solder_mask_min_width" => limits.mask_min_width = first_length(c).unwrap_or(0),
            b"pad_to_paste_clearance" => limits.paste_margin = first_length(c).unwrap_or(0),
            b"pad_to_paste_clearance_ratio" => limits.paste_ratio = first_number(c).unwrap_or(0.0),
            b"trace_clearance" => old(&mut class.clearance),
            b"via_size" => old(&mut class.via_size),
            b"via_drill" => old(&mut class.via_drill),
            b"clearance_min" => old(&mut limits.clearance),
            b"trace_min" => old(&mut limits.track_width),
            b"via_min_size" => old(&mut limits.via_size),
            b"via_min_annulus" => old(&mut limits.annular_ring),
            b"through_hole_min" | b"via_min_drill" => old(&mut limits.hole),
            b"hole_to_hole_min" => old(&mut limits.hole_to_hole),
            b"pcbplotparams" => {}
            b"tenting" if !sides(c, b"no") => {}
            b"covering" | b"plugging" | b"filling" | b"capping" if !sides(c, b"yes") => {}
            b"allow_soldermask_bridges_in_footprints"
            | b"tenting"
            | b"covering"
            | b"plugging"
            | b"capping"
            | b"filling"
            | b"aux_axis_origin"
            | b"grid_origin"
            | b"zone_defaults" => notes.left_out(c),
            // Sizes for new items, from before the project file had them.
            b"last_trace_width"
            | b"user_trace_width"
            | b"zone_clearance"
            | b"zone_45_only"
            | b"user_via"
            | b"uvia_size"
            | b"uvia_drill"
            | b"uvias_allowed"
            | b"uvia_min_size"
            | b"uvia_min_drill"
            | b"blind_buried_vias_allowed"
            | b"user_diff_pair"
            | b"edge_width"
            | b"segment_width"
            | b"pcb_text_width"
            | b"pcb_text_size"
            | b"mod_edge_width"
            | b"mod_text_size"
            | b"mod_text_width"
            | b"pad_size"
            | b"pad_drill"
            | b"visible_elements"
            | b"max_error"
            | b"filled_areas_thickness"
            | b"defaults" => {}
            _ => notes.unknown(c),
        }
    }
}

/// A net class in the board itself, as KiCad 5 had it.
fn old_class(node: Node, project: &mut Project) {
    let name = first_str(node);
    let value = |key: &str| node.get(key).and_then(first_length);
    let class = NetClass {
        name: name.clone(),
        clearance: value("clearance"),
        track_width: value("trace_width"),
        via_size: value("via_dia"),
        via_drill: value("via_drill"),
        pair_width: value("diff_pair_width"),
        pair_gap: value("diff_pair_gap"),
    };
    project.add_class(class);
    for net in node.all("add_net").filter_map(|n| n.arg(0)) {
        project.assign(&new_overbars(&net.text()), &name);
    }
}

pub(crate) fn read_board(tree: &Tree, project: Option<Project>) -> (Board, Vec<Note>) {
    let root = tree.root();
    let version = tree.version();
    let mut notes = Notes::default();
    if version > BOARD_VERSION {
        notes.problem("a format newer than this app knows", root);
    }
    let from_project = project.is_some();
    let mut project = project.unwrap_or_default();
    if project.classes.is_empty() {
        project.add_class(NetClass {
            name: "Default".into(),
            ..Default::default()
        });
    }
    let (layers, named) = layers(root.get("layers"), version, &mut notes);
    let mut header = Header {
        limits: std::mem::take(&mut project.limits),
        ..Default::default()
    };
    let mut items = Vec::new();
    for node in root.args() {
        match node.head() {
            b"layers" | b"net" | b"page" | b"embedded_fonts" | b"drawings" | b"links" | b"no_connects" | b"host" => {
                if node.head() == b"page" {
                    header.title.paper = paper(node);
                }
            }
            b"paper" => header.title.paper = paper(node),
            b"general" => header.thickness = node.get("thickness").and_then(first_length).unwrap_or(0),
            b"title_block" => title(node, &mut header.title, &mut notes),
            b"setup" => setup(node, &mut project, &mut header, &layers, &mut notes),
            b"net_class" => {
                if !from_project {
                    old_class(node, &mut project);
                }
            }
            b"property" | b"embedded_files" | b"variants" | b"component_classes" => notes.left_out(node),
            _ => items.push(node),
        }
    }
    let reader = Reader {
        version,
        layers,
        named,
        nets: Nets::new(tree, version < 20210606),
        mask_margin: header.limits.mask_margin,
    };
    let mut all = read_items(&reader, &items);
    all.notes.merge(notes);
    all.settle_rings(&reader);

    let nets: Vec<Net> = reader
        .nets
        .names
        .iter()
        .map(|name| Net {
            name: name.clone(),
            class: project.class_of(name),
        })
        .collect();
    // Vias that give no hole size take it from their net.
    for (via, _) in all.vias.iter_mut().filter(|(v, _)| v.drill == 0) {
        let class = &project.classes[nets[via.net.0 as usize].class as usize];
        via.drill = class.via_drill.or(project.classes[0].via_drill).unwrap_or(300_000);
    }
    let board = Board {
        thickness: header.thickness,
        title: header.title,
        layers: Arc::new(reader.layers),
        stackup: Arc::new(header.stackup),
        finish: header.finish,
        limits: Arc::new(header.limits),
        classes: Arc::new(project.classes),
        nets: Arc::new(nets),
        tracks: Arc::new(all.tracks),
        vias: Arc::new(all.vias.into_iter().map(|(via, _)| via).collect()),
        zones: Arc::new(all.zones),
        footprints: Arc::new(all.footprints.into_iter().map(|(f, _)| Arc::new(f)).collect()),
        shapes: Arc::new(all.shapes),
        texts: Arc::new(all.texts),
        groups: Arc::new(all.groups),
        ..Default::default()
    };
    (board, all.notes.finish(tree, 0))
}

/// Reads the items on all cores and puts them together in file order.
fn read_items<'a>(reader: &Reader<'a>, items: &[Node<'a>]) -> Out<'a> {
    const BLOCK: usize = 256;
    let next = AtomicUsize::new(0);
    let work = || {
        let mut done = Vec::new();
        loop {
            let n = next.fetch_add(1, Ordering::Relaxed);
            let Some(block) = items.chunks(BLOCK).nth(n) else {
                return done;
            };
            let mut out = Out::default();
            block.iter().for_each(|&node| reader.item(node, &mut out));
            done.push((n, out));
        }
    };
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    let threads = cores.min(items.len().div_ceil(BLOCK)).max(1);
    let mut blocks = std::thread::scope(|s| {
        let others: Vec<_> = (1..threads).map(|_| s.spawn(work)).collect();
        let mut done = work();
        for other in others {
            match other.join() {
                Ok(more) => done.extend(more),
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
        done
    });
    blocks.sort_by_key(|(n, _)| *n);
    let mut all = Out::default();
    for (_, mut out) in blocks {
        all.tracks.append(&mut out.tracks);
        all.vias.append(&mut out.vias);
        all.zones.append(&mut out.zones);
        all.footprints.append(&mut out.footprints);
        all.shapes.append(&mut out.shapes);
        all.texts.append(&mut out.texts);
        all.groups.append(&mut out.groups);
        all.notes.merge(out.notes);
    }
    all
}

/// A via or pad that may lose its ring on some layers.
struct Loose {
    owner: Owner,
    part: Part,
    joined: LayerSet,
}

#[derive(Clone, Copy, PartialEq)]
enum Owner {
    Track,
    Via(usize),
    /// The footprint and the pad.
    Pad(usize, usize),
}

/// What KiCad looks at to tell whether two things on copper touch.
struct Part {
    net: NetId,
    /// Half as wide as the copper, and the layers where there certainly is some.
    ring: (Nm, LayerSet),
    /// Half as wide as the hole, and the layers where the ring is in question. Only the hole counts there.
    hole: (Nm, LayerSet),
}

impl Part {
    fn touches(&self, other: &Part, distance: f64) -> bool {
        [self.ring, self.hole].into_iter().any(|(a, on)| {
            [other.ring, other.hole]
                .into_iter()
                .any(|(b, layers)| on.0 & layers.0 != 0 && distance < (a + b) as f64)
        })
    }
}

impl Out<'_> {
    /// Takes away the rings KiCad would not draw: those that nothing but a hole passes through.
    ///
    /// Ported from `FlashLayer` in KiCad's `pcbnew/pcb_track.cpp` and `pcbnew/pad.cpp`, and from
    /// `CN_VISITOR` in `pcbnew/connectivity/connectivity_algo.cpp`.
    fn settle_rings(&mut self, reader: &Reader) {
        let copper = reader.copper();
        let last = copper.iter().last().unwrap_or(LayerId(0));
        let part = |net, layers: LayerSet, ends: (LayerId, LayerId), rings: &Rings, ring: Nm, hole: Nm| {
            let ends = 1 << ends.0.0 | 1 << ends.1.0;
            let kept = if rings.keep_ends { ends } else { 0 } | rings.zones.0;
            let on = layers.0 & copper.0;
            let sure = if rings.remove && !rings.ends_only {
                kept
            } else {
                u128::MAX
            };
            Part {
                net,
                ring: (ring, LayerSet(on & sure)),
                hole: (hole, LayerSet(on & !sure)),
            }
        };
        let (mut joints, mut loose) = (Vec::new(), Vec::new());
        for (n, (via, rings)) in self.vias.iter_mut().enumerate() {
            if rings.ends_only {
                via.pads.0 &= 1 << via.span.0.0 | 1 << via.span.1.0;
            }
            let part = part(via.net, via.pads, via.span, rings, via.size / 2, via.drill / 2);
            joints.push((Owner::Via(n), via.at, part));
        }
        for (n, (f, rings)) in self.footprints.iter_mut().enumerate() {
            for (p, (pad, rings)) in f.pads.iter_mut().zip(rings).enumerate() {
                let through = pad.kind == PadKind::Through;
                if through && rings.ends_only {
                    pad.layers.0 &= 1 | 1 << last.0 | !copper.0;
                }
                let rings = if through { *rings } else { Rings::default() };
                let hole = pad.drill.map_or(0, |(w, h)| w.min(h) / 2);
                let ring = pad.size.0.min(pad.size.1) / 2;
                let part = part(pad.net, pad.layers, (LayerId(0), last), &rings, ring, hole);
                joints.push((Owner::Pad(n, p), f.place.apply(pad.at), part));
            }
        }
        // shortcut: pads count as round, measure their real outline if a ring is ever found wrong.
        for (owner, at, part) in &joints {
            if part.hole.1 != LayerSet::default() {
                loose.push((
                    *at,
                    Loose {
                        owner: *owner,
                        part: Part { ..*part },
                        joined: LayerSet::default(),
                    },
                ));
            }
        }
        if loose.is_empty() {
            return;
        }
        self.find_joined(&mut loose, &joints);
        for (_, l) in loose {
            let gone = l.part.hole.1.0 & !l.joined.0;
            match l.owner {
                Owner::Via(n) => self.vias[n].0.pads.0 &= !gone,
                Owner::Pad(n, p) => self.footprints[n].0.pads[p].layers.0 &= !gone,
                Owner::Track => {}
            }
        }
    }

    /// Finds the layers of the tracks, vias and pads of the same net that touch each loose ring.
    fn find_joined(&self, loose: &mut [(Point, Loose)], joints: &[(Owner, Point, Part)]) {
        let widest = |sizes: &mut dyn Iterator<Item = Nm>| sizes.max().unwrap_or(0);
        let cell = widest(&mut loose.iter().map(|(_, l)| l.part.ring.0.max(l.part.hole.0)))
            + widest(&mut self.tracks.iter().map(|t| t.width / 2)).max(MM / 2);
        let key = |p: Point| (p.x.div_euclid(cell), p.y.div_euclid(cell));
        let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        for (n, (at, _)) in loose.iter().enumerate() {
            grid.entry(key(*at)).or_default().push(n);
        }
        let mut touch = |a: Point, b: Point, part: &Part, owner: Owner| {
            // Steps of a cell with a look at the cells around each cannot miss a ring in reach.
            let steps = (a.distance(b) / cell as f64).ceil().max(1.0) as i64;
            let mut last = None;
            for s in 0..=steps {
                let at = Point::new(a.x + (b.x - a.x) * s / steps, a.y + (b.y - a.y) * s / steps);
                let (x, y) = key(at);
                if last.replace((x, y)) == Some((x, y)) {
                    continue;
                }
                for near in (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (x + dx, y + dy))) {
                    for &n in grid.get(&near).into_iter().flatten() {
                        let (at, l) = &mut loose[n];
                        let own = match (owner, l.owner) {
                            // Two pads that may both lose their rings do not keep each other's.
                            (Owner::Pad(a, _), Owner::Pad(b, _)) => a == b || part.hole.1 != LayerSet::default(),
                            (a, b) => a == b,
                        };
                        if l.part.net == part.net && !own && l.part.touches(part, distance_to_line(*at, a, b)) {
                            l.joined.0 |= part.ring.1.0 | part.hole.1.0;
                        }
                    }
                }
            }
        };
        for t in &self.tracks {
            let part = Part {
                net: t.net,
                ring: (t.width / 2, LayerSet(1 << t.layer.0)),
                hole: (0, LayerSet::default()),
            };
            match t.shape {
                TrackShape::Line { start, end } => touch(start, end, &part, Owner::Track),
                TrackShape::Arc(arc) => {
                    let points = arc.flatten(CURVE);
                    points.windows(2).for_each(|w| touch(w[0], w[1], &part, Owner::Track));
                }
            }
        }
        for (owner, at, part) in joints {
            touch(*at, *at, part, *owner);
        }
    }
}

/// The arc KiCad makes of three points. `None` for a straight one.
///
/// When the middle lies past one of the ends, KiCad still takes the short way between the ends.
/// Ported from `PCB_ARC::GetAngle` in KiCad's `pcbnew/pcb_track.cpp`.
fn settled(arc: Arc3) -> Option<Arc3> {
    let s = arc.sweep()?;
    let turn = std::f64::consts::TAU;
    let to_mid = (arc.mid.y as f64 - s.cy).atan2(arc.mid.x as f64 - s.cx) - s.from;
    let near = |angle: f64| angle - (angle / turn).round() * turn;
    let by = near(to_mid) + near(s.by - to_mid);
    if (by - s.by).abs() < 1.0 {
        return Some(arc);
    }
    let (sin, cos) = (s.from + by / 2.0).sin_cos();
    let mid = Point::new(
        (s.cx + s.radius * cos).round() as Nm,
        (s.cy + s.radius * sin).round() as Nm,
    );
    Some(Arc3 { mid, ..arc })
}

fn distance_to_line(p: Point, a: Point, b: Point) -> f64 {
    let (d, v) = (b - a, p - a);
    let (dx, dy, vx, vy) = (d.x as f64, d.y as f64, v.x as f64, v.y as f64);
    let along = if d == Point::ZERO {
        0.0
    } else {
        ((vx * dx + vy * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0)
    };
    (vx - along * dx).hypot(vy - along * dy)
}
