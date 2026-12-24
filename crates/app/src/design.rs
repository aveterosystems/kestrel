//! The open design, with the figures its panels show worked out once.

use std::{
    cmp::Ordering,
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    sync::Arc,
    thread,
};

use ecad_model::{
    Board, CopperUse, Footprint, FootprintFlags, LayerId, LayerKind, LayerSet, Net, NetId, Nm, Pad, PadKind, PadShape,
    Placement, Point, Property, Rect, Schematic, ShapeKind, Side, StackKind, Symbol, Track, TrackShape, WireKind,
};
use ecad_nets::{Item, Nets, Page, pins, property, stacked};
use ecad_render::{Scene, SheetScene, three::Library};
use ecad_sim::Setup;
use rayon::prelude::*;

/// Copper resistivity at 20 °C, in ohm metres.
const COPPER: f64 = 1.72e-8;
/// One ounce, for boards whose file gives no copper thickness.
const OUNCE: Nm = 35_000;

#[derive(Clone)]
pub struct Design {
    pub name: String,
    /// The board, with the nets that are only on the schematic so far. Without a board file it holds the schematic's
    /// parts as well, so that lists, tables and selection work the same for both.
    pub board: Board,
    /// There is a board to look at.
    pub has_board: bool,
    pub schematic: Schematic,
    /// The nets of the schematic. Those of the board go by the same names.
    pub nets: Arc<Nets>,
    pub facts: Facts,
    /// The board ready to draw.
    pub scene: Arc<Scene>,
    /// Every use of a sheet ready to draw.
    pub sheets: Vec<Option<Arc<SheetScene>>>,
    /// What the user said about power and heat, and where that is kept. Without a place it is not kept.
    pub setup: Setup,
    pub setup_file: Option<PathBuf>,
    /// Where the board's 3D models are.
    pub library: Library,
    /// Something to tell the user once it is open, such as that a file was damaged.
    pub note: Option<String>,
}

/// Reads a KiCad project from any one of its files. This is the one place files come in: it runs off
/// the interface thread, and an error is shown to the user as it stands.
pub fn open_design(path: &Path) -> Result<Design, String> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    if !path.exists() {
        return Err(format!("{name} is not there any more."));
    }
    let kind = path.extension().unwrap_or_default().to_string_lossy();
    if !["kicad_pro", "kicad_pcb", "kicad_sch"].contains(&&*kind) {
        return Err(format!("{name} is not a KiCad project, board or schematic."));
    }
    let beside = |kind: &str| Some(path.with_extension(kind)).filter(|p| p.exists());
    let (board, sheets) = thread::scope(|s| {
        let sheets = s.spawn(|| beside("kicad_sch").map(|p| ecad_kicad::load_schematic(&p)));
        let board = beside("kicad_pcb").map(|p| ecad_kicad::load_board(&p));
        (board, sheets.join())
    });
    let Ok(sheets) = sheets else {
        return Err(format!("The schematic of {name} could not be read."));
    };
    let mut notes = vec![];
    let (mut repairs, mut newer) = (0, false);
    // The file that was asked for has to open. The one beside it may fail.
    let mut part = |asked: bool, what: &str, e: ecad_kicad::Error| {
        if asked {
            return Err(e.to_string());
        }
        notes.push(format!("The {what} could not be read. {e}"));
        Ok(())
    };
    let mut models = Default::default();
    let board = match board {
        Some(Ok(b)) => {
            repairs += b.tree.repairs().len();
            newer |= b.tree.version() > ecad_kicad::BOARD_VERSION;
            models = b.models();
            Some(b.board)
        }
        Some(Err(e)) => part(kind == "kicad_pcb" || sheets.is_none(), "board", e).map(|()| None)?,
        None => None,
    };
    let schematic = match sheets {
        Some(Ok(s)) => {
            repairs += s.files.iter().map(|f| f.tree.repairs().len()).sum::<usize>();
            newer |= s.files.iter().any(|f| f.tree.version() > ecad_kicad::SCHEMATIC_VERSION);
            Some(s.schematic)
        }
        Some(Err(e)) => part(kind == "kicad_sch" || board.is_none(), "schematic", e).map(|()| None)?,
        None => None,
    };
    if board.is_none() && schematic.is_none() {
        return Err(format!("There is no board or schematic beside {name}."));
    }
    if repairs > 0 {
        let places = if repairs == 1 { "place" } else { "places" };
        notes.push(format!(
            "Damaged in {repairs} {places}, which were put right to show it. The file is as it was."
        ));
    }
    if newer {
        notes.push("Made by a newer KiCad, so some of it may be missing here.".into());
    }
    let setup_file = path.with_extension("simulation.json");
    let setup = match std::fs::read_to_string(&setup_file) {
        Ok(text) => Setup::from_json(&text).map(Some),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("The simulation setup cannot be read: {e}.")),
    };
    let kept = setup.is_ok();
    let setup = setup.unwrap_or_else(|e| {
        notes.push(format!(
            "{e} Its file is left as it is, and changes to the setup are not kept."
        ));
        None
    });
    let mut design = Design::new(board.unwrap_or_default(), schematic.unwrap_or_default());
    design.setup = setup.unwrap_or_default();
    design.setup_file = kept.then_some(setup_file);
    design.library = Library {
        project: path.parent().unwrap_or(Path::new("")).to_owned(),
        inside: models,
        cache: crate::settings::cache(),
        ..Default::default()
    };
    design.name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    design.note = (!notes.is_empty()).then(|| notes.join(" "));
    Ok(design)
}

#[derive(Clone, Debug, Default)]
pub struct NetFacts {
    pub length: f64,
    pub tracks: usize,
    pub vias: usize,
    pub width: (Nm, Nm),
    /// Length and number of tracks on each copper layer, from the top.
    pub by: Vec<(f64, usize)>,
    /// The part and pad behind each pin, one per pad number.
    pub pins: Vec<(usize, usize)>,
    /// The least any of its tracks can carry for a 10 °C rise.
    pub amps: Option<f64>,
}

/// Parts that share a value and a footprint.
#[derive(Clone, Debug, PartialEq)]
pub struct Bom {
    pub parts: Vec<usize>,
    pub refs: String,
    pub value: String,
    pub footprint: String,
    pub about: String,
}

/// A use of a sheet, as a tree of them is written down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SheetLine {
    /// A place in [`Schematic::instances`].
    pub at: usize,
    pub deep: usize,
    pub parts: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub copper: Vec<LayerId>,
    /// What each copper layer is for, in a word.
    pub role: Vec<String>,
    pub nets: Vec<NetFacts>,
    /// The nets worth listing, in name order: no loose pins.
    pub net_list: Vec<NetId>,
    /// Footprints that are parts, in reference order.
    pub part_list: Vec<usize>,
    pub bom: Vec<Bom>,
    /// The symbols of each reference: the use of the sheet, and the symbol's place on it.
    pub symbols: HashMap<Arc<str>, Vec<(usize, u32)>>,
    /// The first part of each reference.
    pub part_of: HashMap<Arc<str>, usize>,
    /// Every use of a sheet under its parent, in page order.
    pub sheet_list: Vec<SheetLine>,
    /// The sheets each net is on.
    pub sheets_of: HashMap<NetId, Vec<usize>>,
    /// The board's name for each net of the schematic, by its number there.
    pub net_of: Vec<NetId>,
    /// Width and height of the outline.
    pub size: Option<(Nm, Nm)>,
}

impl Design {
    pub fn new(board: Board, schematic: Schematic) -> Self {
        let name = if board.title.title.is_empty() {
            "Untitled"
        } else {
            &board.title.title
        };
        let name = name.to_owned();
        let has_board = board.is_drawn();
        let nets = Arc::new(Nets::build(&schematic));
        let board = joined(board, &schematic, &nets);
        let one = |i| SheetScene::build(&schematic, i, &nets).map(Arc::new);
        let (scene, sheets) = rayon::join(
            || Arc::new(Scene::build(&board)),
            || (0..schematic.instances.len()).into_par_iter().map(one).collect(),
        );
        Self {
            name,
            facts: Facts::new(&board, &schematic, &nets),
            scene,
            sheets,
            board,
            has_board,
            schematic,
            nets,
            setup: Setup::default(),
            setup_file: None,
            library: Library::default(),
            note: None,
        }
    }

    pub fn net_name(&self, n: NetId) -> String {
        self.board
            .nets
            .get(n.0 as usize)
            .filter(|_| n != NetId::NONE)
            .map_or_else(|| "No net".to_owned(), |net| net_short(&net.name))
    }

    pub fn class_name(&self, n: NetId) -> String {
        let class = self.board.nets.get(n.0 as usize).map_or(0, |n| n.class);
        self.board
            .classes
            .get(class as usize)
            .map_or("Default".to_owned(), |c| c.name.to_string())
    }

    pub fn net(&self, n: NetId) -> &NetFacts {
        const NONE: &NetFacts = &NetFacts {
            length: 0.,
            tracks: 0,
            vias: 0,
            width: (0, 0),
            by: vec![],
            pins: vec![],
            amps: None,
        };
        self.facts.nets.get(n.0 as usize).unwrap_or(NONE)
    }

    pub fn layer_name(&self, l: LayerId) -> &str {
        self.board.layers.get(l.0 as usize).map_or("", |l| &l.name)
    }

    /// Where a layer sits among the copper ones.
    pub fn copper_at(&self, l: LayerId) -> Option<usize> {
        self.facts.copper.iter().position(|c| *c == l)
    }

    /// Thickness of a copper layer.
    pub fn foil(&self, l: LayerId) -> Nm {
        foil(&self.board, l)
    }

    pub fn amps(&self, t: &Track) -> f64 {
        ampacity(t.width, self.foil(t.layer), self.outer(t.layer))
    }

    pub fn outer(&self, l: LayerId) -> bool {
        self.facts.copper.first() == Some(&l) || self.facts.copper.last() == Some(&l)
    }

    /// The width that gives a surface track this impedance over the next copper layer, or `None`
    /// on inner layers and where the file does not say enough.
    pub fn width_for(&self, ohms: f64, l: LayerId) -> Option<Nm> {
        if !self.outer(l) || self.facts.copper.len() < 2 {
            return None;
        }
        let stack = &self.board.stackup;
        let at = stack.iter().position(|s| s.kind == StackKind::Copper(l))?;
        let is_copper = |k: StackKind| matches!(k, StackKind::Copper(_));
        let walk: Vec<usize> = if self.facts.copper.first() == Some(&l) {
            (at + 1..stack.len()).collect()
        } else {
            (0..at).rev().collect()
        };
        let between: Vec<_> = walk
            .into_iter()
            .map(|i| &stack[i])
            .take_while(|s| !is_copper(s.kind))
            .collect();
        let height: Nm = between.iter().map(|s| s.thickness).sum();
        let er = between.iter().find_map(|s| s.permittivity)?;
        let z = |w: f64| microstrip(w, height as f64, self.foil(l) as f64, er);
        let (mut lo, mut hi) = (30_000f64, 3_000_000f64);
        if height == 0 || z(lo) <= ohms {
            return None;
        }
        for _ in 0..40 {
            let m = (lo + hi) / 2.;
            if z(m) > ohms { lo = m } else { hi = m }
        }
        Some(lo as Nm)
    }

    /// The first sheet a part is drawn on.
    pub fn sheet_of(&self, reference: &str) -> Option<usize> {
        self.facts.symbols.get(reference).map(|l| l[0].0)
    }

    /// The use of a sheet that a child sheet stands for.
    pub fn child(&self, at: usize, child: u32) -> Option<usize> {
        let all = &self.schematic.instances;
        let here = all.get(at)?;
        let c = self.schematic.sheets.get(here.sheet)?.children.get(child as usize)?;
        let path = format!("{}/{}", here.path, c.uuid);
        all.iter().position(|i| *i.path == *path)
    }

    pub fn sheet_name(&self, i: usize) -> &str {
        self.schematic.instances.get(i).map_or("", |s| &s.name)
    }
}

/// Adds the nets that the board does not have yet, and the parts as well if there is no board.
fn joined(mut board: Board, s: &Schematic, nets: &Nets) -> Board {
    let all = Arc::make_mut(&mut board.nets);
    if all.is_empty() {
        all.push(Net::default());
    }
    let mut known: HashMap<Arc<str>, NetId> = (0..).map(NetId).zip(&*all).map(|(i, n)| (n.name.clone(), i)).collect();
    for n in nets.all().filter(|n| !nets.name(*n).is_empty() && !is_bus(s, nets, *n)) {
        let name: Arc<str> = nets.name(n).into();
        known.entry(name.clone()).or_insert_with(|| {
            all.push(Net { name, class: 0 });
            NetId(all.len() as u32 - 1)
        });
    }
    if !board.is_drawn() {
        let mut parts: Vec<Footprint> = vec![];
        let mut at: HashMap<&str, usize> = HashMap::new();
        for page in (0..s.instances.len()).filter_map(|i| Page::new(s, i)) {
            for (i, y) in (0..).zip(page.sheet().symbols.iter()) {
                let name = page.reference(y);
                if name.starts_with('#') {
                    continue;
                }
                let k = *at.entry(name).or_insert_with(|| {
                    parts.push(part(name, y));
                    parts.len() - 1
                });
                for (k2, pin) in (0..).zip(pins(page.sheet(), y, page.unit(y))) {
                    let net = nets.net(page.instance, Item::Pin(i, k2)).map(|n| nets.name(n));
                    let net = net.and_then(|n| known.get(n)).copied().unwrap_or(NetId::NONE);
                    let numbers = stacked(&pin.number).unwrap_or_else(|| vec![pin.number.to_string()]);
                    parts[k].pads.extend(numbers.iter().map(|n| pad(n, &pin.name, net)));
                }
            }
        }
        board.footprints = Arc::new(parts.into_iter().map(Arc::new).collect());
    }
    board
}

fn is_bus(s: &Schematic, nets: &Nets, n: ecad_nets::Net) -> bool {
    let bus = |&(at, item): &(u32, Item)| {
        let Item::Wire(i) = item else { return false };
        let sheet = s.instances.get(at as usize).and_then(|p| s.sheets.get(p.sheet));
        sheet
            .and_then(|s| s.wires.get(i as usize))
            .is_some_and(|w| w.kind == WireKind::Bus)
    };
    !nets.members(n).is_empty() || nets.items(n).iter().any(bus)
}

/// A part known only from its symbol, without a place on a board.
fn part(reference: &str, y: &Symbol) -> Footprint {
    let text = |name| property(&y.properties, name).unwrap_or("");
    let property = |name: &str, value: &str| Property {
        name: name.into(),
        value: value.into(),
        text: None,
    };
    Footprint {
        library: text("Footprint").into(),
        uuid: y.uuid.clone(),
        place: Placement {
            at: Point::ZERO,
            angle: 0.,
        },
        side: Side::Top,
        locked: false,
        properties: vec![property("Reference", reference), property("Value", text("Value"))],
        description: Some(text("Description").into()),
        path: None,
        flags: FootprintFlags {
            not_in_bom: !y.in_bom,
            do_not_fit: y.do_not_fit,
            ..Default::default()
        },
        pads: vec![],
        shapes: vec![],
        texts: vec![],
        zones: vec![],
        models: vec![],
        net_ties: vec![],
        clearance: None,
        src: None,
    }
}

fn pad(number: &str, name: &Arc<str>, net: NetId) -> Pad {
    Pad {
        number: number.into(),
        kind: PadKind::Smd,
        shape: PadShape::Rect,
        at: Point::ZERO,
        angle: 0.,
        size: (0, 0),
        offset: Point::ZERO,
        drill: None,
        layers: LayerSet::default(),
        net,
        function: Some(name.clone()),
        mask_margin: None,
        paste_margin: None,
        paste_ratio: None,
        clearance: None,
        src: None,
    }
}

/// IPC-2141 for a track on the surface.
fn microstrip(w: f64, h: f64, t: f64, er: f64) -> f64 {
    87. / (er + 1.41).sqrt() * (5.98 * h / (0.8 * w + t)).ln()
}

/// IPC-2221: the current that warms a track by 10 °C. Outer layers cool better than inner ones.
pub fn ampacity(width: Nm, thick: Nm, outer: bool) -> f64 {
    let mil = |v: Nm| v as f64 / 25_400.;
    let k = if outer { 0.048 } else { 0.024 };
    k * 10f64.powf(0.44) * (mil(width) * mil(thick)).max(0.).powf(0.725)
}

pub fn ohms(length: f64, width: Nm, thick: Nm) -> f64 {
    let area = width as f64 * thick as f64 * 1e-18;
    if area > 0. {
        COPPER * length * 1e-9 / area
    } else {
        f64::INFINITY
    }
}

fn foil(board: &Board, l: LayerId) -> Nm {
    let found = board
        .stackup
        .iter()
        .find(|s| s.kind == StackKind::Copper(l))
        .map(|s| s.thickness);
    found.filter(|t| *t > 0).unwrap_or(OUNCE)
}

pub fn length(t: &Track) -> f64 {
    match &t.shape {
        TrackShape::Line { start, end } => start.distance(*end),
        TrackShape::Arc(a) => a.length(),
    }
}

/// A name as people write it: no sheet path, and KiCad's marks taken out.
pub fn net_short(n: &str) -> String {
    if n.starts_with("unconnected-(") {
        return "Not connected".to_owned();
    }
    let n = n
        .strip_prefix('/')
        .map_or(n, |r| r.split_once('/').map_or(r, |(_, r)| r));
    unbarred(&n.replace("{slash}", "/"))
}

/// KiCad writes a bar over RESET as ~{RESET}. This leaves only the name.
pub fn unbarred(n: &str) -> String {
    let mut out = String::with_capacity(n.len());
    let mut rest = n.to_owned();
    while let Some(i) = rest.find("~{") {
        out += &rest[..i];
        let tail = rest.split_off(i + 2);
        match tail.split_once('}') {
            Some((name, more)) => {
                out += name;
                rest = more.to_owned();
            }
            None => rest = tail,
        }
    }
    out + &rest
}

/// Orders names the way people do, with C2 before C10.
pub fn by_name(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a, b);
    loop {
        let (Some(c), Some(d)) = (x.chars().next(), y.chars().next()) else {
            return x.len().cmp(&y.len()).then_with(|| a.cmp(b));
        };
        if c.is_ascii_digit() && d.is_ascii_digit() {
            let run = |s: &str| s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
            let ((p, x2), (q, y2)) = (x.split_at(run(x)), y.split_at(run(y)));
            let (p, q) = (p.trim_start_matches('0'), q.trim_start_matches('0'));
            let order = p.len().cmp(&q.len()).then_with(|| p.cmp(q));
            if order.is_ne() {
                return order;
            }
            (x, y) = (x2, y2);
        } else {
            let order = c.to_lowercase().cmp(d.to_lowercase());
            if order.is_ne() {
                return order;
            }
            (x, y) = (&x[c.len_utf8()..], &y[d.len_utf8()..]);
        }
    }
}

pub fn footprint_name(library: &str) -> &str {
    library.split_once(':').map_or(library, |(_, n)| n)
}

impl Facts {
    pub fn new(b: &Board, s: &Schematic, drawn: &Nets) -> Self {
        // KiCad numbers its copper from the front, the back, then inwards, so the order to show
        // comes from the stack where there is one.
        let mut copper: Vec<LayerId> = b
            .stackup
            .iter()
            .filter_map(|s| {
                if let StackKind::Copper(l) = s.kind {
                    Some(l)
                } else {
                    None
                }
            })
            .collect();
        if copper.is_empty() {
            copper = b.copper().collect();
            copper.sort_by_key(|l| (b.layers[l.0 as usize].side as u8, l.0));
        }

        let mut nets = vec![
            NetFacts {
                by: vec![(0., 0); copper.len()],
                ..Default::default()
            };
            b.nets.len()
        ];
        for t in b.tracks.iter() {
            let Some(n) = nets.get_mut(t.net.0 as usize) else {
                continue;
            };
            let long = length(t);
            let outer = copper.first() == Some(&t.layer) || copper.last() == Some(&t.layer);
            let amps = ampacity(t.width, foil(b, t.layer), outer);
            n.width = if n.tracks == 0 {
                (t.width, t.width)
            } else {
                (n.width.0.min(t.width), n.width.1.max(t.width))
            };
            n.length += long;
            n.tracks += 1;
            n.amps = Some(n.amps.map_or(amps, |a| a.min(amps)));
            if let Some(i) = copper.iter().position(|c| *c == t.layer) {
                n.by[i].0 += long;
                n.by[i].1 += 1;
            }
        }
        for v in b.vias.iter() {
            if let Some(n) = nets.get_mut(v.net.0 as usize) {
                n.vias += 1;
            }
        }
        for (i, f) in b.footprints.iter().enumerate() {
            let mut seen: Vec<(&str, NetId)> = vec![];
            for (k, p) in f.pads.iter().enumerate() {
                if p.net != NetId::NONE && !seen.contains(&(&*p.number, p.net)) {
                    seen.push((&p.number, p.net));
                    if let Some(n) = nets.get_mut(p.net.0 as usize) {
                        n.pins.push((i, k));
                    }
                }
            }
        }

        let short: Vec<String> = b.nets.iter().map(|n| net_short(&n.name)).collect();
        let mut net_list: Vec<NetId> = (1..b.nets.len() as u32)
            .map(NetId)
            .filter(|n| !b.nets[n.0 as usize].name.starts_with("unconnected-"))
            .collect();
        net_list.sort_by(|x, y| by_name(&short[x.0 as usize], &short[y.0 as usize]));

        let mut part_list: Vec<usize> = (0..b.footprints.len())
            .filter(|&i| !b.footprints[i].pads.is_empty() && !b.footprints[i].reference().is_empty())
            .collect();
        part_list.sort_by(|x, y| by_name(b.footprints[*x].reference(), b.footprints[*y].reference()));

        let mut groups: BTreeMap<(&str, &str), Vec<usize>> = BTreeMap::new();
        for &i in part_list.iter().filter(|&&i| !b.footprints[i].flags.not_in_bom) {
            groups
                .entry((b.footprints[i].value(), &b.footprints[i].library))
                .or_default()
                .push(i);
        }
        let mut bom: Vec<Bom> = groups
            .into_iter()
            .map(|((value, library), parts)| Bom {
                refs: parts
                    .iter()
                    .map(|i| b.footprints[*i].reference())
                    .collect::<Vec<_>>()
                    .join(" "),
                value: value.to_owned(),
                footprint: footprint_name(library).to_owned(),
                about: b.footprints[parts[0]].description.as_deref().unwrap_or("").to_owned(),
                parts,
            })
            .collect();
        bom.sort_by(|x, y| by_name(&x.refs, &y.refs));

        let mut symbols: HashMap<Arc<str>, Vec<(usize, u32)>> = HashMap::new();
        for page in (0..s.instances.len()).filter_map(|i| Page::new(s, i)) {
            for (i, y) in (0..).zip(page.sheet().symbols.iter()) {
                let name = page.reference(y);
                // Power symbols and the like are not parts.
                if !name.starts_with('#') {
                    symbols.entry(name.into()).or_default().push((page.instance, i));
                }
            }
        }
        let mut parts = vec![0; s.instances.len()];
        for uses in symbols.values() {
            let mut on: Vec<usize> = uses.iter().map(|u| u.0).collect();
            on.dedup();
            on.into_iter().for_each(|i| parts[i] += 1);
        }
        let mut below: HashMap<Option<usize>, Vec<usize>> = HashMap::new();
        for (i, p) in s.instances.iter().enumerate() {
            below.entry(p.parent).or_default().push(i);
        }
        let mut sheet_list = vec![];
        let mut todo = vec![(None, 0)];
        while let Some((at, deep)) = todo.pop() {
            if let Some(at) = at {
                sheet_list.push(SheetLine {
                    at,
                    deep: deep - 1,
                    parts: parts[at],
                });
            }
            let mut next = below.remove(&at).unwrap_or_default();
            next.sort_by(|a, b| by_name(&s.instances[*a].page, &s.instances[*b].page));
            todo.extend(next.into_iter().rev().map(|i| (Some(i), deep + 1)));
        }
        let mut part_of = HashMap::new();
        for (i, f) in b.footprints.iter().enumerate() {
            part_of.entry(f.reference().into()).or_insert(i);
        }
        let by_name: HashMap<&str, NetId> = (1..)
            .map(NetId)
            .zip(b.nets.iter().skip(1))
            .map(|(i, n)| (&*n.name, i))
            .collect();
        let net_of: Vec<NetId> = drawn
            .all()
            .map(|n| by_name.get(drawn.name(n)).copied().unwrap_or(NetId::NONE))
            .collect();
        let mut sheets_of = HashMap::new();
        for (n, &net) in drawn.all().zip(&net_of).filter(|(_, net)| **net != NetId::NONE) {
            let mut on: Vec<usize> = drawn.items(n).iter().map(|i| i.0 as usize).collect();
            on.sort_unstable();
            on.dedup();
            sheets_of.insert(net, on);
        }

        let mut edge = Rect::EMPTY;
        for x in b.shapes.iter() {
            let on = b
                .layers
                .get(x.layer.0 as usize)
                .is_some_and(|l| l.kind == LayerKind::Edge);
            if on {
                corners(&x.kind).into_iter().for_each(|p| edge.add(p));
            }
        }
        let size = (!edge.is_empty()).then(|| (edge.max.x - edge.min.x, edge.max.y - edge.min.y));
        let role = roles(b, &copper);
        Self {
            copper,
            role,
            nets,
            net_list,
            part_list,
            bom,
            symbols,
            part_of,
            sheet_list,
            sheets_of,
            net_of,
            size,
        }
    }
}

fn corners(k: &ShapeKind) -> Vec<Point> {
    match k {
        ShapeKind::Line { start, end } => vec![*start, *end],
        ShapeKind::Arc(a) => a.flatten(10_000),
        ShapeKind::Circle { centre: c, radius: r } => {
            vec![Point::new(c.x - r, c.y - r), Point::new(c.x + r, c.y + r)]
        }
        ShapeKind::Rect { a, b, .. } => vec![*a, *b],
        ShapeKind::Polygon(p) => p.concat(),
        ShapeKind::Bezier(p) => p.to_vec(),
    }
}

/// The outer layers are named for where they are, and the inner ones for what they carry: the
/// user's own title, else ground or power by the areas poured there.
fn roles(b: &Board, copper: &[LayerId]) -> Vec<String> {
    let one = |(i, l): (usize, &LayerId)| {
        if i == 0 {
            return "Top".to_owned();
        }
        if i + 1 == copper.len() {
            return "Bottom".to_owned();
        }
        let Some(layer) = b.layers.get(l.0 as usize) else {
            return String::new();
        };
        if let Some(t) = &layer.title {
            return t.to_string();
        }
        let poured = |ground: bool| {
            b.zones.iter().any(|z| {
                let name = b
                    .nets
                    .get(z.net.0 as usize)
                    .map_or(String::new(), |n| n.name.to_uppercase());
                z.keepout.is_none()
                    && z.net != NetId::NONE
                    && z.layers.contains(*l)
                    && (name.contains("GND") || name.contains("VSS")) == ground
            })
        };
        let word = if poured(true) {
            "Ground"
        } else if poured(false) || layer.kind == LayerKind::Copper(CopperUse::Power) {
            "Power"
        } else {
            "Signal"
        };
        word.to_owned()
    };
    copper.iter().enumerate().map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecad_model::mm;

    #[test]
    fn current_matches_the_ipc_2221_chart() {
        // 10 mil of 35 µm copper on an outer layer carries 0.885 A for a 10 °C rise.
        assert!((ampacity(254_000, 35_000, true) - 0.885).abs() < 0.01);
        assert!((ampacity(254_000, 35_000, false) - 0.4425).abs() < 0.005);
        // A square of one ounce copper is about half a milliohm.
        assert!((ohms(1e6, 1_000_000, 35_000) - 0.000491).abs() < 1e-5);
    }

    #[test]
    fn widths_for_an_impedance_solve_the_formula() {
        let d = crate::example::design();
        let top = d.facts.copper[0];
        let w = d.width_for(50., top).expect("the top layer has a plane under it");
        assert!((microstrip(w as f64, 100_000., d.foil(top) as f64, 4.5) - 50.).abs() < 0.01);
        assert_eq!(d.width_for(50., d.facts.copper[1]), None);
        assert_eq!(d.width_for(5000., top), None);
    }

    #[test]
    fn names_sort_and_read_the_way_people_write_them() {
        let mut v = vec!["C10", "c2", "C1", "C02", "R1", "+3V3", "C", ""];
        v.sort_by(|a, b| by_name(a, b));
        assert_eq!(v, ["", "+3V3", "C", "C1", "C02", "c2", "C10", "R1"]);
        assert_eq!(net_short("/Debugger/~{RESET}{slash}EN"), "RESET/EN");
        assert_eq!(net_short("/VBUS"), "VBUS");
        assert_eq!(net_short("~{OPEN"), "OPEN");
        assert_eq!(net_short("unconnected-(U5-P3-Pad15)"), "Not connected");
    }

    #[test]
    fn figures_add_up() {
        let d = crate::example::design();
        let all: f64 = d.facts.nets.iter().map(|n| n.length).sum();
        let direct: f64 = d.board.tracks.iter().map(length).sum();
        assert!((all - direct).abs() < 1.);
        assert_eq!(d.facts.nets.iter().map(|n| n.vias).sum::<usize>(), d.board.vias.len());
        assert_eq!(
            d.facts.bom.iter().map(|g| g.parts.len()).sum::<usize>(),
            d.facts.part_list.len()
        );
        assert_eq!(d.facts.size, Some((mm(58.4), mm(22.9))));
        assert_eq!(d.facts.role[..3], ["Top", "Ground", "Power"]);
    }

    #[test]
    fn sheets_are_listed_under_their_parents_in_page_order() {
        let place = |parent, page: &str| ecad_model::SheetInstance {
            sheet: 0,
            parent,
            name: page.into(),
            path: page.into(),
            page: page.into(),
        };
        let s = Schematic {
            sheets: Arc::new(vec![Arc::default()]),
            // In the order files are read: everything on one level before the next.
            instances: Arc::new(vec![
                place(None, "1"),
                place(Some(0), "10"),
                place(Some(0), "2"),
                place(Some(2), "4"),
                place(Some(1), "11"),
                place(Some(2), "3"),
            ]),
        };
        let list = Design::new(Board::default(), s).facts.sheet_list;
        let list: Vec<_> = list.iter().map(|l| (l.at, l.deep)).collect();
        assert_eq!(list, [(0, 0), (2, 1), (5, 2), (3, 2), (1, 1), (4, 2)]);
    }

    #[test]
    fn an_empty_or_odd_board_is_no_trouble() {
        let d = Design::new(Board::default(), Schematic::default());
        assert_eq!((d.facts.copper.len(), d.net_name(NetId(9)).as_str()), (0, "No net"));
        // A track on a net and a layer that do not exist.
        let mut b = crate::example::design().board;
        let tracks = Arc::make_mut(&mut b.tracks);
        tracks[0].net = NetId(9999);
        tracks[1].layer = LayerId(120);
        assert_eq!(Design::new(b, Schematic::default()).facts.role.len(), 8);
    }

    /// Opens KiCad's own demos the way the app does. They come from `scripts/corpus.sh`.
    #[test]
    #[ignore]
    fn kicads_demos_open_from_any_of_their_files() {
        let home = std::env::var("HOME").unwrap();
        let root = std::env::var("ECAD_CORPUS").unwrap_or(format!("{home}/.cache/ecad-corpus"));
        let demos = std::path::Path::new(&root).join("kicad/demos");
        let feather = demos.join("royalblue54L_feather/RoyalBlue54L-Feather.kicad_sch");
        for kind in ["kicad_pro", "kicad_pcb", "kicad_sch"] {
            let start = std::time::Instant::now();
            let d = crate::design::open_design(&feather.with_extension(kind)).unwrap();
            println!("{kind} in {:.0} ms", start.elapsed().as_secs_f64() * 1000.);
            assert_eq!(d.name, "RoyalBlue54L-Feather");
            assert!(!d.facts.part_list.is_empty() && !d.schematic.instances.is_empty());
            assert_eq!(d.note, None);
        }
        // The schematic alone has the parts and nets of the board, whose nets go by the same names.
        let full = crate::design::open_design(&feather).unwrap();
        let alone = crate::design::Design::new(ecad_model::Board::default(), full.schematic.clone());
        let names = |d: &crate::design::Design| -> std::collections::BTreeSet<String> {
            d.facts
                .net_list
                .iter()
                .map(|n| d.board.nets[n.0 as usize].name.to_string())
                .collect()
        };
        assert_eq!(names(&alone), names(&full));
        println!(
            "{} parts on the schematic, {} on the board",
            alone.facts.part_list.len(),
            full.facts.part_list.len()
        );
        // One with its end cut off still opens, and says so.
        let cut = std::env::temp_dir().join(format!("ecad-cut-{}.kicad_pcb", std::process::id()));
        let text = std::fs::read(feather.with_extension("kicad_pcb")).unwrap();
        std::fs::write(&cut, &text[..text.len() / 2]).unwrap();
        let d = crate::design::open_design(&cut);
        std::fs::remove_file(&cut).unwrap();
        let note = d.unwrap().note.unwrap();
        assert!(note.starts_with("Damaged in "), "{note}");
        for big in ["jetson-agx-thor-baseboard", "vme-wren"] {
            let folder = std::fs::read_dir(demos.join(big)).unwrap();
            let board = folder
                .filter_map(|f| Some(f.ok()?.path()))
                .find(|p| p.extension().is_some_and(|e| e == "kicad_pcb"))
                .unwrap();
            let start = std::time::Instant::now();
            let d = crate::design::open_design(&board).unwrap();
            println!(
                "{big} in {:.0} ms, {} tracks, {} sheets",
                start.elapsed().as_secs_f64() * 1000.,
                d.board.tracks.len(),
                d.sheets.len()
            );
        }
        let missing = demos.join("royalblue54L_feather/nothing.kicad_pcb");
        assert!(crate::design::open_design(&missing).is_err());
        assert!(crate::design::open_design(&demos.join("CMakeLists.txt")).is_err());
    }
}
