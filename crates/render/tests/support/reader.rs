//! THROWAWAY. Reads just enough of a `.kicad_pcb` to try the canvas on real boards.
//!
//! `crates/kicad` holds the real reader. Delete this file and call that one instead.
//! Left out: dimensions, tables, images, barcodes, per-layer pad and via shapes.

use std::{collections::HashMap, sync::Arc};

use ecad_model::*;

enum Node<'a> {
    List(Vec<Node<'a>>),
    Atom(&'a str),
}

/// Things that only ever sit directly in the board, so one inside something else means a bracket is missing.
const TOP: [&str; 3] = ["segment", "via", "footprint"];

fn parse(text: &str) -> Vec<Node<'_>> {
    let bytes = text.as_bytes();
    let mut stack: Vec<Vec<Node>> = vec![vec![]];
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'(' => {
                let word = &text[i + 1..text.len().min(i + 20)];
                let word = word.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).next();
                if stack.len() > 2 && word.is_some_and(|w| TOP.contains(&w)) {
                    while stack.len() > 2 {
                        let done = stack.pop().unwrap();
                        stack.last_mut().unwrap().push(Node::List(done));
                    }
                }
                stack.push(vec![]);
                i += 1;
            }
            b')' => {
                if stack.len() > 1 {
                    let done = stack.pop().unwrap();
                    stack.last_mut().unwrap().push(Node::List(done));
                }
                i += 1;
            }
            b'"' => {
                let from = i;
                i += 1;
                while i < bytes.len() && bytes[i] != b'"' {
                    i += if bytes[i] == b'\\' { 2 } else { 1 };
                }
                i += 1;
                stack.last_mut().unwrap().push(Node::Atom(&text[from..i]));
            }
            c if c.is_ascii_whitespace() => i += 1,
            _ => {
                let from = i;
                while i < bytes.len() && !matches!(bytes[i], b'(' | b')' | b'"') && !bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                stack.last_mut().unwrap().push(Node::Atom(&text[from..i]));
            }
        }
    }
    while stack.len() > 1 {
        let done = stack.pop().unwrap();
        stack.last_mut().unwrap().push(Node::List(done));
    }
    stack.pop().unwrap()
}

impl<'a> Node<'a> {
    fn kids(&self) -> &[Node<'a>] {
        match self {
            Node::List(v) => v,
            Node::Atom(_) => &[],
        }
    }
    fn name(&self) -> &str {
        self.kids().first().map_or("", |n| n.raw())
    }
    fn raw(&self) -> &str {
        match self {
            Node::Atom(s) => s,
            Node::List(_) => "",
        }
    }
    fn get(&self, key: &str) -> Option<&Node<'a>> {
        self.kids().iter().find(|n| n.name() == key)
    }
    /// Looks inside nested lists too, for files with a bracket missing.
    fn dig(&self, key: &str) -> Option<&Node<'a>> {
        self.get(key).or_else(|| self.kids().iter().find_map(|n| n.dig(key)))
    }
    fn str(&self, i: usize) -> String {
        let s = self.kids().get(i).map_or("", |n| n.raw());
        match s.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
            Some(s) if s.contains('\\') => {
                let mut out = String::new();
                let mut it = s.chars();
                while let Some(c) = it.next() {
                    match (c, c == '\\') {
                        (_, true) => match it.next() {
                            Some('n') => out.push('\n'),
                            Some('t') => out.push('\t'),
                            Some(c) => out.push(c),
                            None => {}
                        },
                        (c, _) => out.push(c),
                    }
                }
                out
            }
            Some(s) => s.into(),
            None => s.into(),
        }
    }
    fn f(&self, i: usize) -> f64 {
        self.kids().get(i).and_then(|n| n.raw().parse().ok()).unwrap_or(0.0)
    }
    fn nm(&self, i: usize) -> Nm {
        mm(self.f(i))
    }
    fn point(&self) -> Point {
        Point::new(self.nm(1), self.nm(2))
    }
    fn at(&self, key: &str) -> Point {
        self.get(key).map_or(Point::ZERO, |n| n.point())
    }
    fn len(&self, key: &str) -> Option<Nm> {
        self.get(key).map(|n| n.nm(1))
    }
    fn yes(&self, key: &str) -> bool {
        self.kids().iter().any(|n| n.raw() == key)
            || self
                .get(key)
                .is_some_and(|n| n.kids().get(1).is_none_or(|v| v.raw() == "yes"))
    }
    fn arc(&self) -> Arc3 {
        Arc3 {
            start: self.at("start"),
            mid: self.at("mid"),
            end: self.at("end"),
        }
    }
    fn points(&self) -> Vec<Point> {
        let mut out = vec![];
        for n in self.get("pts").map_or(&[][..], |n| n.kids()) {
            match n.name() {
                "xy" => out.push(n.point()),
                "arc" => out.extend(n.arc().flatten(1000)),
                _ => {}
            }
        }
        out
    }
}

struct Reader {
    layers: Vec<Layer>,
    ids: HashMap<String, LayerId>,
    nets: Vec<Net>,
    by_code: HashMap<String, NetId>,
}

impl Reader {
    fn layer(&self, n: &Node) -> Option<LayerId> {
        self.ids.get(&n.get("layer")?.str(1)).copied()
    }

    fn layers(&self, n: &Node) -> LayerSet {
        let mut set = LayerSet::default();
        for i in 1..n.kids().len() {
            let s = n.str(i);
            match (s.strip_prefix("*."), s.strip_prefix("F&B.")) {
                (Some(rest), _) => self
                    .layers
                    .iter()
                    .enumerate()
                    .filter(|(_, l)| l.name.ends_with(&format!(".{rest}")))
                    .for_each(|(i, _)| set.insert(LayerId(i as u8))),
                (_, Some(rest)) => ["F", "B"]
                    .iter()
                    .filter_map(|f| self.ids.get(&format!("{f}.{rest}")))
                    .for_each(|&l| set.insert(l)),
                _ => self.ids.get(&s).into_iter().for_each(|&l| set.insert(l)),
            }
        }
        set
    }

    fn net(&mut self, n: &Node) -> NetId {
        let Some(n) = n.dig("net") else { return NetId::NONE };
        let key = n.str(1);
        if let Some(&id) = self.by_code.get(&key) {
            return id;
        }
        let id = NetId(self.nets.len() as u32);
        self.nets.push(Net {
            name: key.as_str().into(),
            class: 0,
        });
        self.by_code.insert(key, id);
        id
    }

    fn shape(&mut self, n: &Node) -> Option<Shape> {
        let name = n.name().split_once('_')?.1;
        let kind = match name {
            "line" => ShapeKind::Line {
                start: n.at("start"),
                end: n.at("end"),
            },
            "arc" if n.get("mid").is_some() => ShapeKind::Arc(n.arc()),
            "circle" => {
                let centre = n.at("center");
                ShapeKind::Circle {
                    centre,
                    radius: centre.distance(n.at("end")).round() as Nm,
                }
            }
            "rect" => ShapeKind::Rect {
                a: n.at("start"),
                b: n.at("end"),
                radius: n.len("radius").unwrap_or(0),
            },
            "poly" => ShapeKind::Polygon(vec![n.points()]),
            "curve" | "bezier" => ShapeKind::Bezier(n.points().try_into().ok()?),
            _ => return None,
        };
        let stroke = n.get("stroke");
        let style = match stroke.and_then(|s| s.get("type")).map(|t| t.str(1)).as_deref() {
            Some("dash") => LineStyle::Dash,
            Some("dot") => LineStyle::Dot,
            Some("dash_dot") => LineStyle::DashDot,
            Some("dash_dot_dot") => LineStyle::DashDotDot,
            _ => LineStyle::Solid,
        };
        let fill = match n
            .get("fill")
            .map(|f| f.get("type").map_or_else(|| f.str(1), |t| t.str(1)))
            .as_deref()
        {
            Some("solid" | "yes") => Fill::Solid,
            Some("hatch") => Fill::Hatch,
            Some("reverse_hatch") => Fill::ReverseHatch,
            Some("cross_hatch") => Fill::CrossHatch,
            _ => Fill::None,
        };
        Some(Shape {
            kind,
            width: stroke.unwrap_or(n).len("width").unwrap_or(0),
            style,
            fill,
            layer: self
                .layer(n)
                .or_else(|| n.get("layers").and_then(|l| self.layers(l).iter().next()))
                .unwrap_or(LayerId(0)),
            net: self.net(n),
            src: None,
        })
    }

    fn text(&self, n: &Node, value: usize, in_footprint: bool) -> Option<Text> {
        let layer = self.layer(n)?;
        let effects = n.get("effects");
        let font = effects.and_then(|e| e.get("font"));
        let justify: Vec<String> = effects
            .and_then(|e| e.get("justify"))
            .map_or(vec![], |j| (1..j.kids().len()).map(|i| j.str(i)).collect());
        let has = |s: &str| justify.iter().any(|j| j == s);
        let mut angle = n.get("at").map_or(0.0, |a| a.f(3)).rem_euclid(360.0);
        // KiCad keeps a footprint's text readable unless it is marked as unlocked.
        if in_footprint
            && !n.yes("unlocked")
            && !n.get("at").is_some_and(|a| a.yes("unlocked"))
            && angle > 90.0
            && angle <= 270.0
        {
            angle -= 180.0;
        }
        let outlines = n.get("render_cache").map(|c| {
            let polys = c.kids().iter().filter(|p| p.name() == "polygon");
            Arc::new(
                polys
                    .map(|p| {
                        p.kids()
                            .iter()
                            .filter(|r| r.name() == "pts")
                            .map(|r| {
                                r.kids()
                                    .iter()
                                    .filter(|n| n.name() == "xy")
                                    .map(|n| n.point())
                                    .collect()
                            })
                            .collect()
                    })
                    .collect(),
            )
        });
        Some(Text {
            text: n.str(value).into(),
            at: n.at("at"),
            angle,
            style: TextStyle {
                size: font
                    .and_then(|f| f.get("size"))
                    .map_or((MM, MM), |s| (s.nm(2), s.nm(1))),
                thickness: font.and_then(|f| f.len("thickness")),
                bold: font.is_some_and(|f| f.yes("bold")),
                italic: font.is_some_and(|f| f.yes("italic")),
                mirrored: has("mirror"),
                h: if has("left") {
                    HAlign::Left
                } else if has("right") {
                    HAlign::Right
                } else {
                    HAlign::Centre
                },
                v: if has("top") {
                    VAlign::Top
                } else if has("bottom") {
                    VAlign::Bottom
                } else {
                    VAlign::Middle
                },
                face: font.and_then(|f| f.get("face")).map(|f| f.str(1).into()),
            },
            layer,
            knockout: n.get("layer").is_some_and(|l| l.yes("knockout")),
            outlines,
            visible: !(n.yes("hide") || effects.is_some_and(|e| e.yes("hide"))),
            src: None,
        })
    }

    fn pad(&mut self, n: &Node) -> Pad {
        let size = n.get("size").map_or((0, 0), |s| (s.nm(1), s.nm(2)));
        let ratio = n.get("roundrect_rratio").map_or(0.0, |r| r.f(1));
        let shape = match n.str(3).as_str() {
            "circle" => PadShape::Circle,
            "oval" => PadShape::Oval,
            "trapezoid" => PadShape::Trapezoid {
                // The file has height first, the model width first.
                delta: n
                    .get("rect_delta")
                    .map_or(Point::ZERO, |d| Point::new(d.nm(2), d.nm(1))),
            },
            "roundrect" => match n.get("chamfer") {
                Some(c) => PadShape::Chamfered {
                    ratio: n.get("chamfer_ratio").map_or(0.0, |r| r.f(1)),
                    round: ratio,
                    corners: ["top_left", "top_right", "bottom_right", "bottom_left"].map(|k| c.yes(k)),
                },
                None => PadShape::RoundRect { ratio },
            },
            "custom" => PadShape::Custom {
                rect: n
                    .get("options")
                    .and_then(|o| o.get("anchor"))
                    .is_some_and(|a| a.str(1) == "rect"),
                parts: n
                    .get("primitives")
                    .map_or(vec![], |p| p.kids().iter().filter_map(|s| self.shape(s)).collect()),
            },
            _ => PadShape::Rect,
        };
        let drill = n.get("drill");
        Pad {
            number: n.str(1).into(),
            kind: match n.str(2).as_str() {
                "smd" => PadKind::Smd,
                "connect" => PadKind::Edge,
                "np_thru_hole" => PadKind::Unplated,
                _ => PadKind::Through,
            },
            shape,
            at: n.at("at"),
            angle: n.get("at").map_or(0.0, |a| a.f(3)),
            size,
            offset: drill.map_or(Point::ZERO, |d| d.at("offset")),
            drill: drill.filter(|d| d.kids().len() > 1).and_then(|d| {
                let i = if d.str(1) == "oval" { 2 } else { 1 };
                let w = d.nm(i);
                (w > 0).then(|| (w, if d.nm(i + 1) > 0 { d.nm(i + 1) } else { w }))
            }),
            layers: n.get("layers").map_or(LayerSet::default(), |l| self.layers(l)),
            net: self.net(n),
            function: n.get("pinfunction").map(|f| f.str(1).into()),
            mask_margin: n.len("solder_mask_margin"),
            paste_margin: n.len("solder_paste_margin"),
            paste_ratio: n.get("solder_paste_margin_ratio").map(|r| r.f(1)),
            clearance: n.len("clearance"),
            src: None,
        }
    }

    fn zone(&mut self, n: &Node) -> Zone {
        let layers = n
            .get("layers")
            .or(n.get("layer"))
            .map_or(LayerSet::default(), |l| self.layers(l));
        let first = layers.iter().next().unwrap_or(LayerId(0));
        Zone {
            name: n.get("name").map(|n| n.str(1).into()),
            net: self.net(n),
            layers,
            outline: n
                .kids()
                .iter()
                .filter(|p| p.name() == "polygon")
                .map(|p| p.points())
                .collect(),
            fills: n
                .kids()
                .iter()
                .filter(|p| p.name() == "filled_polygon")
                .map(|p| ZoneFill {
                    layer: self.layer(p).unwrap_or(first),
                    outline: p.points(),
                    island: p.yes("island"),
                })
                .collect(),
            priority: 0,
            clearance: 0,
            min_width: n.len("min_thickness").unwrap_or(0),
            join: PadJoin::Spokes,
            spoke_gap: 0,
            spoke_width: 0,
            keepout: n.get("keepout").map(|_| Keepout::default()),
            teardrop: n.get("attr").is_some_and(|a| a.get("teardrop").is_some()),
            locked: false,
            src: None,
        }
    }

    fn footprint(&mut self, n: &Node) -> Footprint {
        let mut f = Footprint {
            library: n.str(1).into(),
            uuid: "".into(),
            place: Placement {
                at: n.at("at"),
                angle: n.get("at").map_or(0.0, |a| a.f(3)),
            },
            side: if n.get("layer").is_some_and(|l| l.str(1) == "B.Cu") {
                Side::Bottom
            } else {
                Side::Top
            },
            locked: false,
            properties: vec![],
            description: None,
            path: None,
            flags: FootprintFlags::default(),
            pads: vec![],
            shapes: vec![],
            texts: vec![],
            zones: vec![],
            models: vec![],
            net_ties: vec![],
            clearance: None,
            src: None,
        };
        for c in n.kids() {
            match c.name() {
                "pad" => f.pads.push(self.pad(c)),
                "property" => f.properties.push(Property {
                    name: c.str(1).into(),
                    value: c.str(2).into(),
                    text: self.text(c, 2, true),
                }),
                "fp_text" => match c.str(1).as_str() {
                    kind @ ("reference" | "value") => f.properties.push(Property {
                        name: if kind == "value" { "Value" } else { "Reference" }.into(),
                        value: c.str(2).into(),
                        text: self.text(c, 2, true),
                    }),
                    _ => f.texts.extend(self.text(c, 2, true)),
                },
                "zone" => f.zones.push(Arc::new(self.zone(c))),
                k if k.starts_with("fp_") => f.shapes.extend(self.shape(c)),
                _ => {}
            }
        }
        f
    }
}

pub fn read(path: &std::path::Path) -> Board {
    parse_board(&std::fs::read_to_string(path).unwrap())
}

pub fn parse_board(text: &str) -> Board {
    let tree = parse(text);
    let root = &tree[0];
    let mut r = Reader {
        layers: vec![],
        ids: HashMap::new(),
        nets: vec![Net::default()],
        by_code: HashMap::from([("0".into(), NetId::NONE), ("".into(), NetId::NONE)]),
    };
    for l in root.get("layers").map_or(&[][..], |n| n.kids()).iter().skip(1) {
        let name = l.str(1);
        let kind = match (name.rsplit('.').next().unwrap_or(""), &name) {
            ("Cu", _) => LayerKind::Copper(CopperUse::Signal),
            ("SilkS", _) => LayerKind::Silk,
            ("Mask", _) => LayerKind::Mask,
            ("Paste", _) => LayerKind::Paste,
            ("Adhes", _) => LayerKind::Adhesive,
            ("CrtYd", _) => LayerKind::Courtyard,
            ("Fab", _) => LayerKind::Fab,
            ("Cuts", _) => LayerKind::Edge,
            ("Margin", _) => LayerKind::Margin,
            _ => LayerKind::User,
        };
        let side = if name.starts_with("F.") {
            Side::Top
        } else if name.starts_with("B.") {
            Side::Bottom
        } else {
            Side::Inner
        };
        r.ids.insert(name.clone(), LayerId(r.layers.len() as u8));
        r.layers.push(Layer {
            name: name.into(),
            title: (l.kids().len() > 3).then(|| l.str(3).into()),
            kind,
            side,
        });
    }
    let mut board = Board {
        thickness: mm(1.6),
        ..Default::default()
    };
    let mut thinned = vec![];
    let (mut tracks, mut vias, mut zones, mut footprints, mut shapes, mut texts) =
        (vec![], vec![], vec![], vec![], vec![], vec![]);
    if let Some(t) = root.get("title_block") {
        let s = |k: &str| t.get(k).map_or("".into(), |n| n.str(1).into());
        board.title = Title {
            title: s("title"),
            date: s("date"),
            revision: s("rev"),
            company: s("company"),
            comments: vec![],
            paper: "".into(),
        };
    }
    let setup = root.get("setup");
    board.limits = Arc::new(Limits {
        mask_margin: setup.and_then(|s| s.len("pad_to_mask_clearance")).unwrap_or(0),
        paste_margin: setup.and_then(|s| s.len("pad_to_paste_clearance")).unwrap_or(0),
        paste_ratio: setup
            .and_then(|s| s.get("pad_to_paste_clearance_ratio"))
            .map_or(0.0, |n| n.f(1)),
        ..Default::default()
    });
    for n in root.kids() {
        match n.name() {
            "net" => {
                r.by_code.insert(n.str(1), NetId(r.nets.len() as u32));
                if n.str(1) == "0" {
                    r.by_code.insert("0".into(), NetId::NONE);
                } else {
                    r.nets.push(Net {
                        name: n.str(2).into(),
                        class: 0,
                    });
                }
            }
            "segment" | "arc" => {
                let shape = if n.name() == "arc" {
                    TrackShape::Arc(n.arc())
                } else {
                    TrackShape::Line {
                        start: n.at("start"),
                        end: n.at("end"),
                    }
                };
                let Some(layer) = r.layer(n) else { continue };
                tracks.push(Track {
                    shape,
                    width: n.len("width").unwrap_or(0),
                    layer,
                    net: r.net(n),
                    locked: false,
                    src: None,
                });
            }
            "via" => {
                let on = n.get("layers").map_or(LayerSet::default(), |l| r.layers(l));
                let (Some(a), Some(b)) = (on.iter().next(), on.iter().last()) else {
                    continue;
                };
                let copper: Vec<_> = (0..r.layers.len())
                    .filter(|&i| matches!(r.layers[i].kind, LayerKind::Copper(_)))
                    .map(|i| LayerId(i as u8))
                    .collect();
                let whole = Some(&a) == copper.first() && Some(&b) == copper.last();
                if n.yes("remove_unused_layers") {
                    // Kept where a zone joins it. Track ends are added once all of them are known.
                    let mut kept = n
                        .get("zone_layer_connections")
                        .map_or(LayerSet::default(), |l| r.layers(l));
                    if n.yes("keep_end_layers") {
                        kept.insert(a);
                        kept.insert(b);
                    }
                    thinned.push((vias.len(), kept));
                }
                vias.push(Via {
                    at: n.at("at"),
                    size: n.len("size").unwrap_or(0),
                    drill: n.len("drill").unwrap_or(0),
                    kind: match n.str(1).as_str() {
                        "blind" if !whole => ViaKind::Blind,
                        "buried" => ViaKind::Buried,
                        "micro" => ViaKind::Micro,
                        _ => ViaKind::Through,
                    },
                    span: (a, b),
                    pads: copper.into_iter().filter(|&l| l >= a && l <= b).collect(),
                    net: r.net(n),
                    locked: false,
                    src: None,
                });
            }
            "zone" => zones.push(Arc::new(r.zone(n))),
            "footprint" | "module" => footprints.push(Arc::new(r.footprint(n))),
            "gr_text" => texts.extend(r.text(n, 1, false)),
            k if k.starts_with("gr_") => shapes.extend(r.shape(n)),
            _ => {}
        }
    }
    let ends: std::collections::HashSet<(Point, LayerId)> = tracks
        .iter()
        .flat_map(|t| {
            let ends = match t.shape {
                TrackShape::Line { start, end } => [start, end],
                TrackShape::Arc(a) => [a.start, a.end],
            };
            ends.map(|p| (p, t.layer))
        })
        .collect();
    for (i, kept) in thinned {
        let at = vias[i].at;
        let used = |l: &LayerId| kept.contains(*l) || ends.contains(&(at, *l));
        vias[i].pads = vias[i].pads.iter().filter(used).collect();
    }
    Board {
        layers: Arc::new(r.layers),
        nets: Arc::new(r.nets),
        tracks: Arc::new(tracks),
        vias: Arc::new(vias),
        zones: Arc::new(zones),
        footprints: Arc::new(footprints),
        shapes: Arc::new(shapes),
        texts: Arc::new(texts),
        ..board
    }
}
