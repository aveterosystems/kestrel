//! From `.kicad_sch` and `.kicad_sym` trees to the model.
//!
//! What each word means, and what is assumed when one is missing, is ported from KiCad's
//! `eeschema/sch_io/kicad_sexpr/sch_io_kicad_sexpr_parser.cpp`. How texts turn with their symbol comes
//! from `eeschema/sch_field.cpp`, and how symbols take over from others from `eeschema/lib_symbol.cpp`.
//! Copyright (C) 2020 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use ecad_model::*;

use crate::alternates;
use crate::common::*;
use crate::drawn::table_rules;
use crate::notes::{Note, NoteKind, Notes};
use crate::project::Project;
use crate::{Error, Node, SCHEMATIC_VERSION, SYMBOLS_VERSION, Tree};

/// The size of text whose file does not say.
const TEXT: Nm = 1_270_000;

/// Sheets that hold each other many times over could fill the memory from a small file.
const MOST_SHEETS: usize = 10_000;

pub struct SheetFile {
    pub path: PathBuf,
    /// The `src` numbers in the sheet at the same place in [`Schematic::sheets`] are node numbers in it.
    pub tree: Tree,
}

pub struct LoadedSchematic {
    pub schematic: Schematic,
    /// One for each of [`Schematic::sheets`], in the same order.
    pub files: Vec<SheetFile>,
    /// What the files hold that the model does not, or not exactly.
    pub notes: Vec<Note>,
}

pub struct LoadedSymbols {
    /// A symbol that extends another has the drawing of that one.
    pub symbols: Vec<SymbolDef>,
    pub tree: Tree,
    pub notes: Vec<Note>,
}

/// Reads a sheet and every sheet below it, with bus aliases from the project file next to it.
pub fn load_schematic(path: &Path) -> Result<LoadedSchematic, Error> {
    let project = Project::read(&path.with_extension("kicad_pro"));
    let bad_project = project.is_err();
    let folder = path.parent().unwrap_or(Path::new(""));
    let mut files = vec![SheetFile {
        path: path.to_owned(),
        tree: sheet_tree(path)?,
    }];
    let mut known = HashMap::from([(tidy(path), 0)]);
    let (mut parts, mut notes) = (Vec::<Part>::new(), Vec::new());
    while parts.len() < files.len() {
        let at = parts.len();
        let (part, below, found) = {
            let file = &files[at];
            let mut reader = Reader::new(&file.tree);
            reader.project = path.file_stem().unwrap_or_default().to_string_lossy();
            let mut part = reader.sheet(file.tree.root());
            alternates::apply(&file.tree, &mut part.sheet);
            let shown = file.path.strip_prefix(folder).unwrap_or(&file.path);
            part.sheet.file = shown.to_string_lossy().replace('\\', "/").into();
            let mut below = Vec::new();
            for (n, child) in part.sheet.children.iter().enumerate() {
                let name = child.file.replace('\\', "/");
                let name = name.replace("${KIPRJMOD}", &folder.to_string_lossy());
                let beside = file.path.parent().unwrap_or(folder).join(&name);
                let path = if beside.exists() { beside } else { folder.join(&name) };
                let place = match known.get(&tidy(&path)) {
                    Some(&place) => Some(place),
                    None => match sheet_tree(&path) {
                        Ok(tree) => {
                            let place = files.len() + below.len();
                            known.insert(tidy(&path), place);
                            below.push(SheetFile { path, tree });
                            Some(place)
                        }
                        Err(_) => {
                            let node = child.src.and_then(|id| file.tree.node(id));
                            let what = "a sheet whose file is missing or cannot be read";
                            reader.notes.problem(what, node.unwrap_or(file.tree.root()));
                            None
                        }
                    },
                };
                part.below[n].file = place;
            }
            (part, below, reader.notes.finish(&file.tree, at))
        };
        parts.push(part);
        files.extend(below);
        notes.extend(found);
    }
    let instances = instances(&parts, path, &mut notes);
    let root_uuid = parts[0].sheet.uuid.clone();
    let old = Old {
        symbols: std::mem::take(&mut parts[0].old_symbols),
        power: files[0].tree.version() < 20230221,
        top: root_uuid,
    };
    if let Ok(Some(project)) = project {
        let aliases = Arc::make_mut(&mut parts[0].sheet.bus_aliases);
        aliases.extend(project.bus_aliases);
    }
    let sheets = parts.into_iter().enumerate();
    let sheets = sheets.map(|(n, part)| {
        let uses: Vec<_> = instances.iter().filter(|i| i.sheet == n).map(|i| &i.path).collect();
        Arc::new(part.with_references(&uses, &old))
    });
    let schematic = Schematic {
        sheets: Arc::new(sheets.collect()),
        instances: Arc::new(instances),
    };
    if bad_project {
        notes.insert(0, Note::of_project());
    }
    Ok(LoadedSchematic {
        schematic,
        files,
        notes,
    })
}

/// Reads a symbol library.
pub fn load_symbols(path: &Path) -> Result<LoadedSymbols, Error> {
    let tree = Tree::read(path)?;
    if tree.root().head() != b"kicad_symbol_lib" {
        return Err(Error::WrongKind {
            path: path.to_owned(),
            wanted: "symbol library",
        });
    }
    let library = path.file_stem().unwrap_or_default().to_string_lossy();
    let (symbols, notes) = read_symbols(&tree, &library);
    Ok(LoadedSymbols { symbols, tree, notes })
}

pub(crate) fn read_symbols(tree: &Tree, library: &str) -> (Vec<SymbolDef>, Vec<Note>) {
    let mut reader = Reader::new(tree);
    if tree.version() > SYMBOLS_VERSION {
        reader.notes.problem(NEWER, tree.root());
    }
    let mut symbols = reader.library(tree.root());
    for s in &mut symbols {
        s.id = format!("{library}:{}", s.id).into();
    }
    (symbols, reader.notes.finish(tree, 0))
}

const NEWER: &str = "a format newer than this app knows";

fn sheet_tree(path: &Path) -> Result<Tree, Error> {
    let tree = Tree::read(path)?;
    match tree.root().head() {
        b"kicad_sch" => Ok(tree),
        _ => Err(Error::WrongKind {
            path: path.to_owned(),
            wanted: "schematic",
        }),
    }
}

/// The path without `.` and `..`, so that a file is found again however it was named.
fn tidy(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir if matches!(out.components().next_back(), Some(Component::Normal(_))) => {
                out.pop();
            }
            part => out.push(part),
        }
    }
    out
}

/// Every place a sheet is used, from the top down.
fn instances(parts: &[Part], top: &Path, notes: &mut Vec<Note>) -> Vec<SheetInstance> {
    let mut problem = |what: &str, file: usize| {
        notes.push(Note {
            kind: NoteKind::Problem,
            what: what.into(),
            count: 1,
            line: 0,
            file,
        });
    };
    let pages = &parts[0].old_pages;
    let page = |path: &str| pages.iter().find(|(p, _)| **p == *path).map(|(_, page)| page.clone());
    let path: Arc<str> = format!("/{}", parts[0].sheet.uuid).into();
    let mut all = vec![SheetInstance {
        sheet: 0,
        parent: None,
        name: top.file_stem().unwrap_or_default().to_string_lossy().into(),
        page: page(&path).or_else(|| page("/")).unwrap_or_else(|| "1".into()),
        path,
    }];
    let mut at = 0;
    while at < all.len() {
        let SheetInstance { sheet, ref path, .. } = all[at];
        let path = path.clone();
        for (child, below) in parts[sheet].sheet.children.iter().zip(&parts[sheet].below) {
            let Some(file) = below.file else { continue };
            let up = std::iter::successors(Some(at), |&n| all[n].parent);
            if up.into_iter().any(|n| all[n].sheet == file) {
                problem("a sheet that holds itself", sheet);
                continue;
            }
            if all.len() == MOST_SHEETS {
                problem("sheets beyond the first 10,000", sheet);
                return all;
            }
            let own: Arc<str> = format!("{path}/{}", child.uuid).into();
            let mut given = below
                .pages
                .iter()
                .filter(|(p, _)| *p == path)
                .map(|(_, page)| page.clone());
            all.push(SheetInstance {
                sheet: file,
                parent: Some(at),
                name: child.name.clone(),
                page: given.next().or_else(|| page(&own)).unwrap_or_default(),
                path: own,
            });
        }
        at += 1;
    }
    all
}

/// Paths and what they stand for.
type ByPath<T> = Vec<(Arc<str>, T)>;

/// What a file says about a sheet below it, next to [`ChildSheet`].
#[derive(Default)]
struct Below {
    file: Option<usize>,
    /// Page numbers by the path of the sheet it is on.
    pages: ByPath<Arc<str>>,
}

/// What KiCad 6 keeps in the top sheet about one use of a symbol.
struct OldSymbol {
    reference: Arc<str>,
    unit: u32,
    value: Arc<str>,
    footprint: Arc<str>,
}

/// What the age of the top sheet means for every sheet.
struct Old {
    symbols: HashMap<String, OldSymbol>,
    power: bool,
    top: Arc<str>,
}

/// One file, before it is known where it is used.
#[derive(Default)]
struct Part {
    sheet: Sheet,
    below: Vec<Below>,
    /// Page numbers and references in the top sheet, as KiCad 6 has them.
    old_pages: ByPath<Arc<str>>,
    old_symbols: HashMap<String, OldSymbol>,
}

impl Part {
    /// The sheet, with one instance on each symbol for each place the sheet is used.
    fn with_references(self, uses: &[&Arc<str>], old: &Old) -> Sheet {
        let mut sheet = self.sheet;
        for s in Arc::make_mut(&mut sheet.symbols) {
            let given = std::mem::take(&mut s.instances);
            let usual = s.properties.iter().find(|p| &*p.name == "Reference");
            let usual = usual.map(|p| p.text.text.clone()).unwrap_or_default();
            let mut instance = |path: &&Arc<str>| {
                if let Some(one) = given.iter().find(|i| i.path == **path) {
                    return one.clone();
                }
                // KiCad 6 left the top sheet out of these paths, and the versions just after it did not.
                let full = format!("{path}/{}", s.uuid);
                let short = full.strip_prefix(&format!("/{}", old.top)).unwrap_or(&full);
                let (reference, unit) = if let Some(one) = old.symbols.get(short).or_else(|| old.symbols.get(&full)) {
                    for p in &mut s.properties {
                        match &*p.name {
                            "Value" if !one.value.is_empty() => p.text.text = one.value.clone(),
                            "Footprint" if !one.footprint.is_empty() => p.text.text = one.footprint.clone(),
                            _ => {}
                        }
                    }
                    (one.reference.clone(), one.unit)
                } else if let Some(one) = given.first() {
                    (one.reference.clone(), one.unit)
                } else {
                    (usual.clone(), s.unit)
                };
                SymbolInstance {
                    path: (*path).clone(),
                    reference,
                    unit,
                }
            };
            s.instances = uses.iter().map(&mut instance).collect();
            // The hidden pin of an old power symbol named the net, whatever the symbol said. KiCad shows that name.
            let def = s.def.map(|n| &sheet.library[n]).filter(|d| d.power && old.power);
            let pin = def.and_then(|d| d.units.iter().flat_map(|u| &u.pins).next());
            let pin = pin.filter(|p| p.kind == PinKind::PowerIn && !p.visible);
            let value = s.properties.iter_mut().find(|p| &*p.name == "Value");
            if let Some((pin, value)) = pin.zip(value) {
                value.text.text = pin.name.clone();
            }
        }
        sheet
    }
}

struct Reader<'a> {
    version: u32,
    /// The project a schematic belongs to.
    project: Cow<'a, str>,
    notes: Notes<'a>,
}

/// Symbols in libraries have y pointing up.
fn up(p: Point) -> Point {
    Point::new(p.x, -p.y)
}

fn as_is(p: Point) -> Point {
    p
}

type Put = fn(Point) -> Point;

impl<'a> Reader<'a> {
    fn new(tree: &'a Tree) -> Self {
        Self {
            version: tree.version(),
            project: Cow::Borrowed(""),
            notes: Notes::default(),
        }
    }

    /// Text that says `~` for nothing, as it did until KiCad 10.
    fn value(&self, node: Option<Node<'a>>) -> Arc<str> {
        match node {
            Some(n) if self.version < 20250318 && matches!(n.raw(), b"~" | b"\"~\"") => "".into(),
            Some(n) => arc_str(n),
            None => "".into(),
        }
    }

    /// Text that may have an overbar, which was written in another way before KiCad 6.
    fn barred(&self, node: Option<Node<'a>>) -> Arc<str> {
        let text = self.value(node);
        if self.version < 20210606 {
            new_overbars(&text).into()
        } else {
            text
        }
    }

    fn sheet(&mut self, root: Node<'a>) -> Part {
        if self.version > SCHEMATIC_VERSION {
            self.notes.problem(NEWER, root);
        }
        let mut part = Part::default();
        let sheet = &mut part.sheet;
        let (mut wires, mut junctions, mut crosses) = (Vec::new(), Vec::new(), Vec::new());
        let (mut entries, mut labels, mut children) = (Vec::new(), Vec::new(), Vec::new());
        let (mut shapes, mut texts, mut aliases) = (Vec::new(), Vec::new(), Vec::new());
        let (mut symbols, mut areas) = (Vec::new(), Vec::new());
        for node in root.args() {
            match node.head() {
                b"uuid" => sheet.uuid = first_str(node),
                b"paper" => sheet.title.paper = paper(node),
                // This was the word for paper at first, and later for something of no use here.
                b"page" => {
                    if self.version <= 20200506 {
                        sheet.title.paper = paper(node);
                    }
                }
                b"title_block" => title(node, &mut sheet.title, &mut self.notes),
                b"lib_symbols" => sheet.library = Arc::new(self.library(node).into_iter().map(Arc::new).collect()),
                b"symbol" => symbols.push(node),
                b"wire" => wires.extend(self.wire(node, WireKind::Wire)),
                b"bus" => wires.extend(self.wire(node, WireKind::Bus)),
                b"junction" => junctions.extend(self.junction(node)),
                b"no_connect" => match node.get("at").and_then(point) {
                    Some(at) => crosses.push(at),
                    None => self.notes.problem("a no-connect mark without a place", node),
                },
                b"bus_entry" => entries.extend(self.bus_entry(node)),
                b"label" | b"global_label" | b"hierarchical_label" | b"directive_label" | b"netclass_flag" => {
                    labels.extend(self.label(node, &mut texts));
                }
                b"text" => texts.extend(self.text(node, as_is, 1.0)),
                b"text_box" => self.text_box(node, as_is, &mut shapes, &mut texts),
                b"table" => self.table(node, &mut shapes, &mut texts),
                b"polyline" | b"arc" | b"circle" | b"rectangle" | b"bezier" => self.shape(node, as_is, &mut shapes),
                b"rule_area" => {
                    for c in node.args() {
                        match c.head() {
                            b"polyline" => {
                                let from = shapes.len();
                                self.shape(c, as_is, &mut shapes);
                                close(&mut shapes, from);
                                areas.push(from as u32);
                            }
                            _ => self.flag(c),
                        }
                    }
                }
                b"sheet" => {
                    if let Some((child, below)) = self.child(node) {
                        children.push(child);
                        part.below.push(below);
                    }
                }
                b"sheet_instances" => {
                    let page = |p: Node<'a>| Some((first_str(p), page_name(p)?));
                    // Until KiCad 7 these paths did not start at the top sheet.
                    let top = format!("/{}", sheet.uuid);
                    let full = |(path, page): (Arc<str>, Arc<str>)| {
                        let path = match &*path {
                            "/" => top.clone().into(),
                            p if self.version < 20221002 => format!("{top}{p}").into(),
                            _ => path,
                        };
                        (path, page)
                    };
                    part.old_pages = node.all("path").filter_map(page).map(full).collect();
                }
                b"symbol_instances" => {
                    for p in node.all("path") {
                        let text = |name| p.get(name).map(first_str).unwrap_or_default();
                        let one = OldSymbol {
                            reference: text("reference"),
                            unit: whole(p.get("unit"), 1),
                            value: text("value"),
                            footprint: text("footprint"),
                        };
                        part.old_symbols.insert(first_str(p).to_string(), one);
                    }
                }
                b"bus_alias" => aliases.push(BusAlias {
                    name: self.barred(node.arg(0)),
                    members: node
                        .get("members")
                        .into_iter()
                        .flat_map(Node::args)
                        .map(|m| self.barred(Some(m)))
                        .collect(),
                }),
                b"image" | b"group" | b"embedded_files" => self.notes.left_out(node),
                b"embedded_fonts" | b"host" => {}
                _ => self.notes.unknown(node),
            }
        }
        let by_name: HashMap<_, _> = sheet
            .library
            .iter()
            .enumerate()
            .map(|(n, s)| (s.id.clone(), n))
            .collect();
        sheet.symbols = Arc::new(symbols.into_iter().filter_map(|s| self.symbol(s, &by_name)).collect());
        sheet.wires = Arc::new(wires);
        sheet.junctions = Arc::new(junctions);
        sheet.no_connects = Arc::new(crosses);
        sheet.bus_entries = Arc::new(entries);
        sheet.labels = Arc::new(labels);
        sheet.children = Arc::new(children);
        sheet.shapes = Arc::new(shapes);
        sheet.rule_areas = Arc::new(areas);
        sheet.texts = Arc::new(texts);
        sheet.bus_aliases = Arc::new(aliases);
        part
    }

    /// The settings that keep an item out of something, which only symbols have a place for.
    fn flag(&mut self, c: Node<'a>) {
        let usual = match c.word() {
            b"exclude_from_sim" | b"dnp" | b"duplicate_pin_numbers_are_jumpers" => !c.is_on(),
            b"in_bom" | b"on_board" | b"in_pos_files" => c.is_on(),
            b"fields_autoplaced" | b"do_not_autoplace" | b"embedded_fonts" => true,
            _ => return self.notes.unknown(c),
        };
        if !usual {
            self.notes.left_out(c);
        }
    }

    fn wire(&mut self, node: Node<'a>, kind: WireKind) -> Option<Wire> {
        let ends = node
            .get("pts")
            .and_then(|p| Some((point(p.arg(0)?)?, point(p.arg(1)?)?)));
        let Some((start, end)) = ends else {
            self.notes.problem("a wire without two ends", node);
            return None;
        };
        let stroke = node.get("stroke").map(|s| stroke(s, &mut self.notes));
        Some(Wire {
            kind,
            start,
            end,
            width: stroke.as_ref().map_or(0, |s| s.width),
            style: stroke.as_ref().and_then(|s| s.style).unwrap_or_default(),
            colour: stroke.and_then(|s| s.colour),
            src: Some(node.id()),
        })
    }

    fn junction(&mut self, node: Node<'a>) -> Option<Junction> {
        let Some(at) = node.get("at").and_then(point) else {
            self.notes.problem("a junction without a place", node);
            return None;
        };
        if let Some(c) = node.get("color").filter(|c| colour(*c).is_some()) {
            self.notes.left_out(c);
        }
        Some(Junction {
            at,
            diameter: node.get("diameter").and_then(first_length).unwrap_or(0),
            src: Some(node.id()),
        })
    }

    fn bus_entry(&mut self, node: Node<'a>) -> Option<(Point, Point)> {
        let (Some(at), Some(size)) = (node.get("at").and_then(point), node.get("size").and_then(point)) else {
            self.notes.problem("a bus entry without a place and size", node);
            return None;
        };
        let own = node.get("stroke").map(|s| stroke(s, &mut self.notes));
        if own.is_some_and(|s| s.width != 0 || s.style.is_some() || s.colour.is_some()) {
            self.notes.approximate("the line style of a bus entry", node);
        }
        Some((at, at + size))
    }

    /// The words of a text's node, with its place. `unit` is how many degrees one step of its angle is.
    fn text(&mut self, node: Node<'a>, put: Put, unit: f64) -> Option<SchText> {
        let (mut at, mut angle, mut looks) = (None, 0.0, None);
        for c in node.args().filter(|c| c.is_list()) {
            match c.head() {
                b"at" => {
                    at = point(c);
                    angle = c.arg(2).and_then(Node::number).unwrap_or(0.0) * unit;
                }
                b"effects" => looks = Some(effects(Some(c), TEXT, &mut self.notes)),
                _ => self.flag(c),
            }
        }
        let Some(at) = at else {
            self.notes.problem("a text without a place", node);
            return None;
        };
        let looks = looks.unwrap_or_else(|| effects(None, TEXT, &mut self.notes));
        let words = node.args().find(|w| !w.is_list() && w.raw() != b"private");
        // Only texts in symbols can be hidden.
        let in_symbol = put(Point::new(0, 1)) != Point::new(0, 1);
        Some(SchText {
            text: self.barred(words),
            at: put(at),
            angle: upright(angle),
            style: plain(looks.style),
            visible: !(looks.hidden && in_symbol),
            boxed: None,
            src: Some(node.id()),
        })
    }

    fn text_box(&mut self, node: Node<'a>, put: Put, shapes: &mut Vec<SchShape>, texts: &mut Vec<SchText>) {
        let (mut from, mut to, mut size, mut angle) = (None, None, None, 0.0);
        let (mut looks, mut border, mut filled, mut margins) = (None, None, SchFill::None, None);
        for c in node.args().filter(|c| c.is_list()) {
            match c.head() {
                b"at" | b"start" => {
                    from = point(c);
                    angle = c.arg(2).and_then(Node::number).unwrap_or(0.0);
                }
                b"end" => to = point(c),
                b"size" => size = point(c),
                b"stroke" => border = Some(stroke(c, &mut self.notes)),
                b"fill" => filled = self.fill(c),
                b"effects" => looks = Some(effects(Some(c), TEXT, &mut self.notes)),
                // Which cells one covers is up to the table.
                b"span" => {}
                b"margins" => margins = Some(c),
                _ => self.flag(c),
            }
        }
        let far = to.or_else(|| Some(from? + size?));
        let (Some(a), Some(b)) = (from.map(put), far.map(put)) else {
            self.notes.problem("a text box without a place and size", node);
            return;
        };
        let r = Rect::around([a, b]);
        let src = Some(node.id());
        let line = border.as_ref().map_or(0, |b| b.width);
        // A table draws the lines round its cells itself, and only fills them here.
        if border.is_some() || filled != SchFill::None {
            shapes.push(SchShape {
                kind: ShapeKind::Rect {
                    a: r.min,
                    b: r.max,
                    radius: 0,
                },
                width: if border.is_some() { line } else { -1 },
                style: border.as_ref().and_then(|b| b.style).unwrap_or_default(),
                fill: filled,
                colour: border.and_then(|b| b.colour),
                src,
            });
        }
        let looks = looks.unwrap_or_else(|| effects(None, TEXT, &mut self.notes));
        if let Some(margins) = margins {
            // What KiCad leaves round the text when nobody chose it.
            let high = looks.style.size.1 as f64;
            let usual = [high * 0.8, high * 0.75 + line as f64 / 2.0].map(|m| m as Nm);
            let near = |m: Node| usual.iter().any(|u| m.length().is_some_and(|m| (m - u).abs() < 1_000));
            if !margins.args().all(near) {
                self.notes.approximate("the space round the text of a box", margins);
            }
        }
        let words = node.args().find(|w| !w.is_list() && w.raw() != b"private");
        texts.push(SchText {
            text: words.map(arc_str).unwrap_or_default(),
            at: r.min,
            angle: upright(angle),
            style: plain(looks.style),
            visible: true,
            boxed: Some((r.max.x - r.min.x, r.max.y - r.min.y)),
            src,
        });
    }

    fn table(&mut self, node: Node<'a>, shapes: &mut Vec<SchShape>, texts: &mut Vec<SchText>) {
        let mut cells = Vec::new();
        for c in node.get("cells").into_iter().flat_map(Node::args) {
            let n = |i| c.get("span").and_then(|s| s.arg(i)?.integer()).unwrap_or(1);
            let before = texts.len();
            self.text_box(c, as_is, shapes, texts);
            let Some(SchText {
                at,
                boxed: Some((w, h)),
                ..
            }) = texts.get(before)
            else {
                return;
            };
            let (a, b) = (*at, *at + Point::new(*w, *h));
            cells.push(([a, Point::new(b.x, a.y), b, Point::new(a.x, b.y)], (n(0), n(1))));
        }
        texts.retain(|t| !t.text.is_empty() || t.boxed.is_none());
        for (start, end, s) in table_rules(node, &cells, &mut self.notes) {
            shapes.push(SchShape {
                kind: ShapeKind::Line { start, end },
                width: s.width,
                style: s.style.unwrap_or_default(),
                fill: SchFill::None,
                colour: s.colour,
                src: Some(node.id()),
            });
        }
    }

    fn fill(&mut self, node: Node<'a>) -> SchFill {
        let own = node.get("color").and_then(colour);
        match node.get("type").and_then(|t| t.arg(0)).map_or(&b""[..], Node::raw) {
            b"outline" => SchFill::Outline,
            b"background" => SchFill::Background,
            b"color" => own.map_or(SchFill::None, SchFill::Colour),
            b"hatch" => SchFill::Pattern(Fill::Hatch),
            b"reverse_hatch" => SchFill::Pattern(Fill::ReverseHatch),
            b"cross_hatch" => SchFill::Pattern(Fill::CrossHatch),
            _ => SchFill::None,
        }
    }

    fn shape(&mut self, node: Node<'a>, put: Put, shapes: &mut Vec<SchShape>) {
        let (mut line, mut filled) = (None, SchFill::None);
        let mut radius = 0;
        for c in node.args() {
            match c.word() {
                b"stroke" => line = Some(stroke(c, &mut self.notes)),
                b"fill" => filled = self.fill(c),
                b"radius" => radius = first_length(c).unwrap_or(0),
                b"pts" | b"start" | b"mid" | b"end" | b"center" | b"private" => {}
                _ => self.notes.unknown(c),
            }
        }
        let place = |key: &str| node.get(key).and_then(point).map(put);
        let pts: Vec<Point> = match node.get("pts") {
            Some(pts) => points(pts, &mut self.notes).into_iter().map(put).collect(),
            None => Vec::new(),
        };
        let kinds = match node.head() {
            b"arc" => self.arc(node, put).map(|k| vec![k]),
            b"circle" => place("center").map(|centre| vec![ShapeKind::Circle { centre, radius }]),
            b"rectangle" => place("start")
                .zip(place("end"))
                .map(|(a, b)| vec![ShapeKind::Rect { a, b, radius }]),
            b"bezier" => <[Point; 4]>::try_from(pts).ok().map(|p| vec![ShapeKind::Bezier(p)]),
            _ if pts.len() < 2 => None,
            _ if filled != SchFill::None || (pts.len() > 3 && pts.first() == pts.last()) => {
                Some(vec![ShapeKind::Polygon(vec![pts])])
            }
            _ => {
                let lines = pts.windows(2).map(|w| ShapeKind::Line { start: w[0], end: w[1] });
                Some(lines.collect())
            }
        };
        let Some(kinds) = kinds else {
            self.notes.problem("a drawing without its points", node);
            return;
        };
        // KiCad 6 drew the lines of a sheet dashed unless told otherwise.
        let dashed = node.head() == b"polyline" && put(Point::new(0, 1)).y == 1 && self.version <= 20211123;
        let usual = if dashed && line.is_some() {
            LineStyle::Dash
        } else {
            LineStyle::Solid
        };
        for kind in kinds {
            shapes.push(SchShape {
                kind,
                width: line.as_ref().map_or(0, |l| l.width),
                style: line.as_ref().and_then(|l| l.style).unwrap_or(usual),
                fill: filled,
                colour: line.as_ref().and_then(|l| l.colour),
                src: Some(node.id()),
            });
        }
    }

    fn arc(&mut self, node: Node<'a>, put: Put) -> Option<ShapeKind> {
        let place = |key: &str| node.get(key).and_then(point).map(put);
        let (start, end) = (place("start")?, place("end")?);
        let around = |centre: Point, a: Point, b: Point| {
            // Half way along the way round that is shorter. Square to the chord, as the centre of an old arc is
            // not quite as far from one end as from the other.
            let (chord, r) = (b - a, a - centre);
            let r = (r.x as f64).hypot(r.y as f64);
            let long = (chord.x as f64).hypot(chord.y as f64).max(1.0);
            let square = Point::new(-chord.y, chord.x);
            let half = a - centre + (b - centre);
            let same = half.x as f64 * square.x as f64 + half.y as f64 * square.y as f64;
            // Half a circle has no shorter way: old files draw it against the clock from the end.
            let out = if same.abs() > r * long * 1e-3 {
                same.signum()
            } else {
                1.0
            } * r
                / long;
            centre
                + Point::new(
                    (square.x as f64 * out).round() as Nm,
                    (square.y as f64 * out).round() as Nm,
                )
        };
        let old = node.get("radius").and_then(|r| r.get("at")).and_then(point);
        let mut arc = match (place("mid"), old) {
            (Some(mid), _) => Arc3 { start, mid, end },
            (None, Some(centre)) => {
                let mid = around(put(centre), start, end);
                Arc3 { start, mid, end }
            }
            _ => return None,
        };
        let Some(s) = arc.sweep() else {
            return Some(ShapeKind::Line { start, end });
        };
        // Symbols before KiCad 7 only have arcs up to half a circle, though some files say otherwise.
        if put(Point::new(0, 1)).y == -1 && self.version <= 20230121 && s.by.abs() > std::f64::consts::PI * 1.001 {
            let centre = Point::new(s.cx.round() as Nm, s.cy.round() as Nm);
            arc.mid = around(centre, start, end);
        }
        Some(ShapeKind::Arc(arc))
    }

    /// `texts` gets the visible properties, since the model keeps no place for them on a label.
    fn label(&mut self, node: Node<'a>, texts: &mut Vec<SchText>) -> Option<Label> {
        let (mut at, mut angle, mut looks, mut shape) = (None, 0.0, None, PortShape::Passive);
        let mut properties = Vec::new();
        let flag = matches!(node.head(), b"directive_label" | b"netclass_flag");
        for c in node.args().skip(1) {
            match c.word() {
                b"at" => {
                    at = point(c);
                    angle = c.arg(2).and_then(Node::number).unwrap_or(0.0);
                }
                b"effects" => looks = Some(effects(Some(c), TEXT, &mut self.notes)),
                b"shape" if flag => self.notes.approximate("the shape of a net class flag", c),
                b"shape" => shape = self.port(c.arg(0), node),
                b"length" => self.notes.approximate("the length of a net class flag", c),
                b"property" => {
                    let p = self.property(c, as_is);
                    properties.push(Property {
                        name: p.name,
                        value: p.text.text.clone(),
                        text: None,
                    });
                    if p.text.visible && !p.text.text.is_empty() {
                        texts.push(p.text);
                    }
                }
                b"iref" => {}
                _ => self.flag(c),
            }
        }
        let Some(at) = at else {
            self.notes.problem("a label without a place", node);
            return None;
        };
        let kind = match node.head() {
            b"label" => LabelKind::Local,
            b"global_label" => LabelKind::Global(shape),
            b"hierarchical_label" => LabelKind::Hierarchical(shape),
            _ => LabelKind::Directive,
        };
        let looks = looks.unwrap_or_else(|| effects(None, TEXT, &mut self.notes));
        Some(Label {
            kind,
            text: self.barred(node.arg(0)),
            at,
            angle: upright(angle),
            style: plain(looks.style),
            properties,
            src: Some(node.id()),
        })
    }

    fn port(&mut self, word: Option<Node<'a>>, node: Node<'a>) -> PortShape {
        match word.map_or(&b""[..], Node::raw) {
            b"input" => PortShape::Input,
            b"output" => PortShape::Output,
            b"bidirectional" => PortShape::Bidirectional,
            b"tri_state" => PortShape::TriState,
            b"passive" => PortShape::Passive,
            _ => {
                self.notes.problem("a label of an unknown shape", node);
                PortShape::Passive
            }
        }
    }

    fn property(&mut self, node: Node<'a>, put: Put) -> SchProperty {
        let mut words = node.args().filter(|w| !w.is_list() && w.raw() != b"private");
        let (name, value) = (words.next(), words.next());
        let (mut at, mut angle, mut looks, mut hidden) = (Point::ZERO, 0.0, None, false);
        for c in node.args().filter(|c| c.is_list()) {
            match c.head() {
                b"at" => {
                    at = point(c).unwrap_or_default();
                    angle = c.arg(2).and_then(Node::number).unwrap_or(0.0);
                }
                b"effects" => {
                    let e = effects(Some(c), TEXT, &mut self.notes);
                    hidden |= e.hidden;
                    looks = Some(e);
                }
                b"hide" => hidden = c.is_on(),
                b"show_name" => {
                    if c.is_on() {
                        self.notes.left_out(c);
                    }
                }
                _ => self.flag(c),
            }
        }
        let looks = looks.unwrap_or_else(|| effects(None, TEXT, &mut self.notes));
        let name = name.map(arc_str).unwrap_or_default();
        let text = match name.eq_ignore_ascii_case("Value") {
            true => self.barred(value),
            false => self.value(value),
        };
        SchProperty {
            // KiCad does not mind the case of its own names.
            name: ["Reference", "Value", "Footprint", "Datasheet", "Description"]
                .into_iter()
                .find(|n| name.eq_ignore_ascii_case(n))
                .map_or(name, Arc::from),
            text: SchText {
                text,
                at: put(at),
                angle: angle.rem_euclid(360.0),
                style: plain(looks.style),
                visible: !hidden,
                boxed: None,
                src: Some(node.id()),
            },
        }
    }

    fn child(&mut self, node: Node<'a>) -> Option<(ChildSheet, Below)> {
        let mut below = Below::default();
        let (mut at, mut size, mut pins, mut properties) = (None, None, Vec::new(), Vec::new());
        let mut uuid = Arc::default();
        let (mut in_bom, mut on_board, mut do_not_fit) = (true, true, false);
        for c in node.args() {
            match c.word() {
                b"in_bom" => in_bom = c.is_on(),
                b"on_board" => on_board = c.is_on(),
                b"dnp" => do_not_fit = c.is_on(),
                b"at" => at = point(c),
                b"size" => size = pair(c),
                b"uuid" => uuid = first_str(c),
                b"stroke" => {
                    let s = stroke(c, &mut self.notes);
                    if s.colour.is_some() || !matches!(s.style, None | Some(LineStyle::Solid)) {
                        self.notes.approximate("the line round a sheet", c);
                    }
                }
                b"fill" => {
                    if c.get("color").and_then(colour).is_some() {
                        self.notes.approximate("the colour of a sheet", c);
                    }
                }
                b"property" => {
                    let mut p = self.property(c, as_is);
                    let old = self.version <= 20200310;
                    p.name = match &*p.name.to_ascii_lowercase() {
                        "sheetname" | "sheet name" => "Sheetname".into(),
                        "sheetfile" | "sheet file" => "Sheetfile".into(),
                        // Early files had wrong names here, but always the same order.
                        _ if old && properties.is_empty() => "Sheetname".into(),
                        _ if old && properties.len() == 1 => "Sheetfile".into(),
                        _ => p.name,
                    };
                    p.text.angle = upright(p.text.angle);
                    properties.push(p);
                }
                b"pin" => pins.extend(self.sheet_pin(c)),
                b"instances" => {
                    for p in c.all("project").flat_map(|p| p.all("path")) {
                        below.pages.extend(page_name(p).map(|page| (first_str(p), page)));
                        p.all("variant").for_each(|v| self.notes.left_out(v));
                    }
                }
                _ => self.flag(c),
            }
        }
        let (Some(at), Some(size)) = (at, size) else {
            self.notes.problem("a sheet without a place and size", node);
            return None;
        };
        let value = |name: &str| {
            let p = properties.iter().find(|p| &*p.name == name);
            p.map(|p| p.text.text.clone()).unwrap_or_default()
        };
        let child = ChildSheet {
            uuid,
            name: value("Sheetname"),
            file: value("Sheetfile"),
            at,
            size,
            pins,
            in_bom,
            on_board,
            do_not_fit,
            properties,
            src: Some(node.id()),
        };
        Some((child, below))
    }

    fn sheet_pin(&mut self, node: Node<'a>) -> Option<Label> {
        let Some(at) = node.get("at").and_then(point) else {
            self.notes.problem("a sheet pin without a place", node);
            return None;
        };
        let angle = node.get("at").and_then(|a| a.arg(2)?.number()).unwrap_or(0.0);
        Some(Label {
            kind: LabelKind::Hierarchical(self.port(node.arg(1), node)),
            text: self.barred(node.arg(0)),
            at,
            angle: upright(angle),
            style: plain(effects(node.get("effects"), TEXT, &mut self.notes).style),
            properties: Vec::new(),
            src: Some(node.id()),
        })
    }

    fn symbol(&mut self, node: Node<'a>, library: &HashMap<Arc<str>, usize>) -> Option<Symbol> {
        let (mut name, mut place, mut quarter) = (None, None, 0.0);
        let mut s = Symbol {
            uuid: Arc::default(),
            def: None,
            id: Arc::default(),
            place: Placement::default(),
            mirror: Mirror::None,
            unit: 1,
            body: 1,
            in_bom: true,
            on_board: true,
            in_positions: true,
            do_not_fit: false,
            properties: Vec::new(),
            instances: Vec::new(),
            src: Some(node.id()),
        };
        for c in node.args() {
            match c.word() {
                b"lib_name" => name = Some(slashed(&first_str(c))),
                b"lib_id" => s.id = slashed(&first_str(c)),
                b"at" => {
                    place = point(c);
                    quarter = c.arg(2).and_then(Node::number).unwrap_or(0.0).rem_euclid(360.0);
                }
                b"mirror" => {
                    s.mirror = match c.arg(0).map_or(&b""[..], Node::raw) {
                        b"x" => Mirror::X,
                        _ => Mirror::Y,
                    }
                }
                b"unit" => s.unit = whole(Some(c), 1),
                b"convert" | b"body_style" => s.body = whole(Some(c), 1),
                b"uuid" => s.uuid = first_str(c),
                b"in_bom" => s.in_bom = c.is_on(),
                b"on_board" => s.on_board = c.is_on(),
                b"in_pos_files" => s.in_positions = c.is_on(),
                b"dnp" => s.do_not_fit = c.is_on(),
                b"property" => {
                    let mut p = self.property(c, as_is);
                    if s.properties.iter().any(|q| q.name == p.name) {
                        p.name = first_str(c);
                    }
                    s.properties.push(p);
                }
                // `alternates` reads the functions chosen here.
                b"pin" => {}
                b"instances" => {
                    // A sheet may be shared, and `with_references` takes the first when none fits.
                    let mut projects: Vec<_> = c.all("project").collect();
                    projects.sort_by_key(|p| p.arg(0).is_none_or(|n| n.text() != self.project));
                    for p in projects.into_iter().flat_map(|p| p.all("path")) {
                        s.instances.push(SymbolInstance {
                            path: first_str(p),
                            reference: p.get("reference").map(first_str).unwrap_or_default(),
                            unit: whole(p.get("unit"), 1),
                        });
                        p.all("variant").for_each(|v| self.notes.left_out(v));
                    }
                }
                b"default_instance" => {}
                _ => self.flag(c),
            }
        }
        let Some(at) = place else {
            self.notes.problem("a symbol without a place", node);
            return None;
        };
        if quarter % 90.0 != 0.0 {
            self.notes
                .problem("the angle of a symbol that is not a quarter turn", node);
            quarter = 0.0;
        }
        s.place = Placement { at, angle: quarter };
        s.def = library.get(name.as_ref().unwrap_or(&s.id)).copied();
        if s.def.is_none() {
            self.notes
                .problem("the drawing of a symbol, which the file does not hold", node);
        }
        let turn = |p: Point| s.apply(p) - at;
        let turned: Vec<_> = s.properties.iter().map(|p| as_drawn(&p.text, turn)).collect();
        for (p, (angle, h, v)) in s.properties.iter_mut().zip(turned) {
            (p.text.angle, p.text.style.h, p.text.style.v) = (angle, h, v);
        }
        Some(s)
    }

    /// The symbols of a library, with those that extend another filled in.
    fn library(&mut self, node: Node<'a>) -> Vec<SymbolDef> {
        let mut read: Vec<(SymbolDef, Option<Arc<str>>)> = Vec::new();
        for s in node.args() {
            match s.head() {
                b"symbol" => read.push(self.symbol_def(s)),
                _ => self.notes.unknown(s),
            }
        }
        let by_name: HashMap<_, _> = read.iter().enumerate().map(|(n, (s, _))| (s.id.clone(), n)).collect();
        let whole = (0..read.len()).map(|n| {
            // From the symbol itself up to the one it all rests on, which may not come round again.
            let mut chain = vec![n];
            while let Some(above) = &read[chain[chain.len() - 1]].1 {
                match by_name.get(above) {
                    Some(above) if !chain.contains(above) => chain.push(*above),
                    _ => {
                        self.notes.problem("a symbol that extends one that is not there", node);
                        break;
                    }
                }
            }
            chain.into_iter().rev().map(|n| &read[n].0).fold(None, |base, own| {
                let Some(mut base): Option<SymbolDef> = base else {
                    return Some(own.clone());
                };
                base.id = own.id.clone();
                for p in &own.properties {
                    let standard = ["Reference", "Value", "Footprint", "Datasheet", "Description"].contains(&&*p.name);
                    match base.properties.iter_mut().find(|b| b.name == p.name) {
                        Some(_) if standard && p.text.text.is_empty() => {}
                        Some(b) => *b = p.clone(),
                        None => base.properties.push(p.clone()),
                    }
                }
                Some(base)
            })
        });
        whole.flatten().collect()
    }

    fn symbol_def(&mut self, node: Node<'a>) -> (SymbolDef, Option<Arc<str>>) {
        let id = slashed(&first_str(node));
        let short = id.rsplit(':').next().unwrap_or(&id).to_owned();
        let mut s = SymbolDef {
            id,
            show_pin_numbers: true,
            show_pin_names: true,
            // What KiCad takes when the file does not say.
            pin_name_offset: 508_000,
            in_bom: true,
            on_board: true,
            ..Default::default()
        };
        let mut extends = None;
        let mut bare = UnitDef {
            unit: 0,
            body: 0,
            ..Default::default()
        };
        for c in node.args().skip(1) {
            match c.word() {
                b"power" => {
                    s.power = true;
                    s.local = c.has("local");
                }
                b"pin_names" => {
                    s.pin_name_offset = c.get("offset").and_then(first_length).unwrap_or(s.pin_name_offset);
                    s.show_pin_names = !hides(c);
                }
                b"pin_numbers" => s.show_pin_numbers = !hides(c),
                b"in_bom" => s.in_bom = c.is_on(),
                b"on_board" => s.on_board = c.is_on(),
                b"property" => {
                    let p = self.property(c, up);
                    s.properties.push(p);
                }
                b"extends" => extends = c.arg(0).map(|n| slashed(&n.text())),
                b"symbol" => {
                    let name = first_str(c);
                    let name = slashed(&name);
                    let parts = name.strip_prefix(&short).and_then(|n| n.strip_prefix('_'));
                    let numbers = parts.and_then(|n| {
                        let (unit, body) = n.split_once('_')?;
                        Some((unit.parse().ok()?, body.parse().ok()?))
                    });
                    let Some((unit, body)) = numbers else {
                        self.notes.problem("a unit of a symbol without its number", c);
                        continue;
                    };
                    let mut unit = UnitDef {
                        unit,
                        body,
                        ..Default::default()
                    };
                    c.args().skip(1).for_each(|d| self.drawing(d, &mut unit));
                    s.units.push(unit);
                }
                b"arc" | b"bezier" | b"circle" | b"pin" | b"polyline" | b"rectangle" | b"text" | b"text_box" => {
                    self.drawing(c, &mut bare);
                }
                b"body_styles" => {
                    if !c.has("demorgan") {
                        self.notes.left_out(c);
                    }
                }
                b"duplicate_pin_numbers_are_jumpers" => s.same_numbers_join = c.is_on(),
                b"jumper_pin_groups" => {
                    let numbers = |g: Node<'a>| g.children().map(arc_str).collect();
                    s.joined_pins = c.args().filter(|g| g.is_list()).map(numbers).collect();
                }
                b"embedded_files" => self.notes.left_out(c),
                _ => self.flag(c),
            }
        }
        if bare
            != (UnitDef {
                unit: 0,
                body: 0,
                ..Default::default()
            })
        {
            s.units.push(bare);
        }
        (s, extends)
    }

    fn drawing(&mut self, node: Node<'a>, unit: &mut UnitDef) {
        match node.head() {
            b"pin" => unit.pins.extend(self.pin(node)),
            // Tenths of a degree, unlike everywhere else.
            b"text" => unit.texts.extend(self.text(node, up, 0.1)),
            b"text_box" => self.text_box(node, up, &mut unit.shapes, &mut unit.texts),
            b"unit_name" => self.notes.left_out(node),
            b"arc" | b"bezier" | b"circle" | b"polyline" | b"rectangle" => self.shape(node, up, &mut unit.shapes),
            _ => self.notes.unknown(node),
        }
    }

    fn pin(&mut self, node: Node<'a>) -> Option<PinDef> {
        let word = |n| node.arg(n).map_or(&b""[..], Node::raw);
        let kind = pin_kind(word(0)).unwrap_or_else(|| {
            self.notes.problem("a pin of an unknown kind", node);
            PinKind::Unspecified
        });
        let shape = pin_shape(word(1)).unwrap_or_else(|| {
            self.notes.problem("a pin of an unknown shape", node);
            PinShape::Line
        });
        let (mut at, mut angle, mut length, mut visible) = (None, 0.0, 0, true);
        let (mut name, mut number) = ((Arc::default(), TEXT), (Arc::default(), TEXT));
        for c in node.args().skip(2) {
            match c.word() {
                b"at" => {
                    at = point(c);
                    angle = c.arg(2).and_then(Node::number).unwrap_or(0.0).rem_euclid(360.0);
                }
                b"length" => length = first_length(c).unwrap_or(0),
                b"hide" => visible = !c.is_on(),
                b"name" | b"number" => {
                    let size = effects(c.get("effects"), TEXT, &mut self.notes).style.size.1;
                    let text = (self.barred(c.arg(0)), size);
                    if c.head() == b"name" {
                        name = text
                    } else {
                        number = text
                    }
                }
                b"alternate" => self.notes.left_out(c),
                _ => self.notes.unknown(c),
            }
        }
        let Some(at) = at else {
            self.notes.problem("a pin without a place", node);
            return None;
        };
        Some(PinDef {
            kind,
            shape,
            at: up(at),
            angle,
            length,
            name: name.0,
            number: number.0,
            name_size: name.1,
            number_size: number.1,
            visible,
        })
    }
}

/// The words for what a pin does.
pub(crate) fn pin_kind(word: &[u8]) -> Option<PinKind> {
    Some(match word {
        b"input" => PinKind::Input,
        b"output" => PinKind::Output,
        b"bidirectional" => PinKind::Bidirectional,
        b"tri_state" => PinKind::TriState,
        b"passive" => PinKind::Passive,
        b"free" => PinKind::Free,
        b"unspecified" => PinKind::Unspecified,
        b"power_in" => PinKind::PowerIn,
        b"power_out" => PinKind::PowerOut,
        b"open_collector" => PinKind::OpenCollector,
        b"open_emitter" => PinKind::OpenEmitter,
        b"no_connect" | b"unconnected" => PinKind::NoConnect,
        _ => return None,
    })
}

/// The words for how a pin is drawn.
pub(crate) fn pin_shape(word: &[u8]) -> Option<PinShape> {
    Some(match word {
        b"line" => PinShape::Line,
        b"inverted" => PinShape::Inverted,
        b"clock" => PinShape::Clock,
        b"inverted_clock" => PinShape::InvertedClock,
        b"input_low" => PinShape::InputLow,
        b"clock_low" => PinShape::ClockLow,
        b"output_low" => PinShape::OutputLow,
        b"edge_clock_high" => PinShape::EdgeClockHigh,
        b"non_logic" => PinShape::NonLogic,
        _ => return None,
    })
}

/// Makes the lines from `from` on into one closed outline.
fn close(shapes: &mut Vec<SchShape>, from: usize) {
    let corners: Vec<Point> = shapes[from..]
        .iter()
        .filter_map(|s| match s.kind {
            ShapeKind::Line { start, .. } => Some(start),
            _ => None,
        })
        .collect();
    let last = shapes.last().map(|s| s.kind.clone());
    if let (Some(first), Some(ShapeKind::Line { end, .. })) = (shapes.get_mut(from), last) {
        first.kind = ShapeKind::Polygon(vec![corners.into_iter().chain([end]).collect()]);
        shapes.truncate(from + 1);
    }
}

fn page_name(path: Node) -> Option<Arc<str>> {
    path.get("page").map(first_str)
}

fn whole(node: Option<Node>, usual: u32) -> u32 {
    let value = node.and_then(|n| n.arg(0)?.integer());
    value.and_then(|v| v.try_into().ok()).unwrap_or(usual)
}

/// Some files write the slash in a name in another way.
pub(crate) fn slashed(name: &str) -> Arc<str> {
    name.replace("{slash}", "/").into()
}

fn hides(c: Node) -> bool {
    c.args().any(|h| h.word() == b"hide" && h.is_on())
}

/// Text on a sheet is never drawn as in a mirror, whatever the file says.
fn plain(style: TextStyle) -> TextStyle {
    TextStyle {
        mirrored: false,
        ..style
    }
}

/// Sheets only have level text and text that runs up. Its alignment says which side of its place it is on.
fn upright(angle: f64) -> f64 {
    match angle.rem_euclid(360.0) {
        a if a <= 45.0 || a >= 315.0 || (a > 135.0 && a <= 225.0) => 0.0,
        _ => 90.0,
    }
}

/// How a text that turns with its symbol is drawn, since KiCad keeps it readable.
fn as_drawn(text: &SchText, turn: impl Fn(Point) -> Point) -> (f64, HAlign, VAlign) {
    const FAR: Nm = 1_000_000;
    let steps = (text.angle / 90.0).round() * 90.0;
    let along = turn(Point::new(FAR, 0).rotated(steps));
    let down = turn(Point::new(0, FAR).rotated(steps));
    let upward = along.x == 0;
    let backwards = if upward { along.y > 0 } else { along.x < 0 };
    let over = if upward { down.x < 0 } else { down.y < 0 };
    let h = match text.style.h {
        HAlign::Left if backwards => HAlign::Right,
        HAlign::Right if backwards => HAlign::Left,
        h => h,
    };
    let v = match text.style.v {
        VAlign::Top if over => VAlign::Bottom,
        VAlign::Bottom if over => VAlign::Top,
        v => v,
    };
    (if upward { 90.0 } else { 0.0 }, h, v)
}
