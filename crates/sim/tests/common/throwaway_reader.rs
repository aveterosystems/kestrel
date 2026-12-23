//! THROWAWAY. Reads just enough of a KiCad board to test the solvers on real copper, until the real
//! reader in `crates/kicad` lands. It panics on anything odd. Do not build on it.
#![allow(dead_code)]

use std::collections::HashMap;
use std::sync::Arc;

use ecad_model::*;

enum Node<'a> {
    Atom(&'a str),
    List(Vec<Node<'a>>),
}

impl<'a> Node<'a> {
    fn list(&self) -> &[Node<'a>] {
        match self {
            Node::List(v) => v,
            Node::Atom(_) => &[],
        }
    }
    fn text(&self) -> &'a str {
        match self {
            Node::Atom(s) => s,
            Node::List(_) => "",
        }
    }
    fn name(&self) -> &'a str {
        self.list().first().map_or("", |n| n.text())
    }
    fn get(&self, name: &str) -> Option<&Node<'a>> {
        self.list().iter().find(|n| n.name() == name)
    }
    fn all<'b>(&'b self, name: &'b str) -> impl Iterator<Item = &'b Node<'a>> {
        self.list().iter().filter(move |n| n.name() == name)
    }
    fn arg(&self, i: usize) -> &'a str {
        self.list().get(i).map_or("", |n| n.text())
    }
    fn num(&self, i: usize) -> f64 {
        self.arg(i).parse().unwrap_or(0.0)
    }
    fn has(&self, word: &str) -> bool {
        self.list().iter().any(|n| n.text() == word)
    }
    fn point(&self) -> Point {
        Point::mm(self.num(1), self.num(2))
    }
    fn at(&self, name: &str) -> Point {
        self.get(name).map_or(Point::ZERO, |n| n.point())
    }
    fn value(&self, name: &str) -> f64 {
        self.get(name).map_or(0.0, |n| n.num(1))
    }
}

fn parse(text: &str) -> Node<'_> {
    let b = text.as_bytes();
    let mut stack: Vec<Vec<Node>> = vec![vec![]];
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'(' => stack.push(vec![]),
            b')' => {
                let done = Node::List(stack.pop().unwrap());
                match stack.last_mut() {
                    Some(up) => up.push(done),
                    None => return done,
                }
            }
            b'"' => {
                let from = i + 1;
                i = from;
                while b[i] != b'"' {
                    i += 1 + (b[i] == b'\\') as usize;
                }
                stack.last_mut().unwrap().push(Node::Atom(&text[from..i]));
            }
            c if c.is_ascii_whitespace() => {}
            _ => {
                let from = i;
                while !matches!(b[i], b')' | b'(') && !b[i].is_ascii_whitespace() {
                    i += 1;
                }
                stack.last_mut().unwrap().push(Node::Atom(&text[from..i]));
                continue;
            }
        }
        i += 1;
    }
    // A damaged file, such as the RoyalBlue demo: close what was left open.
    while stack.len() > 1 {
        let done = Node::List(stack.pop().unwrap());
        stack.last_mut().unwrap().push(done);
    }
    stack.pop().unwrap().into_iter().next().unwrap()
}

struct Names {
    layers: HashMap<String, LayerId>,
    copper: LayerSet,
    nets: HashMap<String, NetId>,
    numbers: HashMap<String, NetId>,
}

impl Names {
    fn net(&self, n: &Node) -> NetId {
        let Some(n) = n.get("net") else { return NetId::NONE };
        // Older files give a number and newer ones the name.
        let last = n.list().last().map_or("", |n| n.text());
        self.numbers
            .get(n.arg(1))
            .or_else(|| self.nets.get(last))
            .copied()
            .unwrap_or(NetId::NONE)
    }
    fn layer(&self, n: &Node) -> LayerId {
        n.get("layer")
            .and_then(|l| self.layers.get(l.arg(1)))
            .copied()
            .unwrap_or(LayerId(127))
    }
    fn set(&self, n: &Node) -> LayerSet {
        let mut out = LayerSet::default();
        let Some(list) = n.get("layers").or_else(|| n.get("layer")) else {
            return out;
        };
        for l in &list.list()[1..] {
            match l.text() {
                "*.Cu" => self.copper.iter().for_each(|l| out.insert(l)),
                "F&B.Cu" => ["F.Cu", "B.Cu"].iter().for_each(|l| out.insert(self.layers[*l])),
                name => {
                    if let Some(&l) = self.layers.get(name) {
                        out.insert(l);
                    }
                }
            }
        }
        out
    }
    fn width(n: &Node) -> Nm {
        mm(n.get("stroke").map_or_else(|| n.value("width"), |s| s.value("width")))
    }
    fn points(n: &Node) -> Vec<Point> {
        let mut out = vec![];
        for p in n.get("pts").map_or(&[][..], |p| p.list()) {
            match p.name() {
                "xy" => out.push(p.point()),
                "arc" => out.extend(arc(p).flatten(2000)),
                _ => {}
            }
        }
        out
    }
    fn shape(&self, n: &Node, kind: &str) -> Option<Shape> {
        let kind = match kind {
            "line" => ShapeKind::Line {
                start: n.at("start"),
                end: n.at("end"),
            },
            "arc" => ShapeKind::Arc(arc(n)),
            "circle" => ShapeKind::Circle {
                centre: n.at("center"),
                radius: n.at("center").distance(n.at("end")) as Nm,
            },
            "rect" => ShapeKind::Rect {
                a: n.at("start"),
                b: n.at("end"),
                radius: 0,
            },
            "poly" => ShapeKind::Polygon(vec![Self::points(n)]),
            _ => return None,
        };
        let fill = n.get("fill").map_or("", |f| f.arg(1));
        // A polygon without a fill entry inside a pad is solid.
        let bare = n.get("fill").is_none() && matches!(kind, ShapeKind::Polygon(_));
        let solid = matches!(fill, "yes" | "solid")
            || n.get("fill")
                .is_some_and(|f| f.get("type").is_some_and(|t| t.arg(1) == "solid"));
        Some(Shape {
            kind,
            width: Self::width(n),
            style: LineStyle::Solid,
            fill: if solid || bare { Fill::Solid } else { Fill::None },
            layer: self.layer(n),
            net: self.net(n),
            src: None,
        })
    }
    fn zone(&self, z: &Node) -> Zone {
        let fills = z.all("filled_polygon").map(|f| ZoneFill {
            layer: self.layer(f),
            outline: Self::points(f),
            island: f.get("island").is_some(),
        });
        let mut fills: Vec<ZoneFill> = fills.collect();
        let layers = self.set(z);
        for f in &mut fills {
            if f.layer == LayerId(127) {
                f.layer = layers.iter().next().unwrap();
            }
        }
        Zone {
            name: z.get("name").map(|n| n.arg(1).into()),
            net: self.net(z),
            layers,
            outline: z.all("polygon").map(Self::points).collect(),
            fills,
            priority: 0,
            clearance: 0,
            min_width: 0,
            join: PadJoin::Spokes,
            spoke_gap: 0,
            spoke_width: 0,
            keepout: z.get("keepout").map(|_| Keepout::default()),
            teardrop: false,
            locked: false,
            src: None,
        }
    }
    fn pad(&self, p: &Node) -> Pad {
        let at = p.get("at").unwrap();
        let size = p.get("size").unwrap();
        let drill = p.get("drill");
        let hole = drill.map(|d| {
            if d.arg(1) == "oval" {
                let w = d.num(2);
                (mm(w), mm(if d.arg(3).is_empty() { w } else { d.num(3) }))
            } else {
                (mm(d.num(1)), mm(d.num(1)))
            }
        });
        let ratio = p.value("roundrect_rratio");
        let shape = match p.arg(3) {
            "circle" => PadShape::Circle,
            "oval" => PadShape::Oval,
            "roundrect" => match p.get("chamfer") {
                Some(c) => PadShape::Chamfered {
                    ratio: p.value("chamfer_ratio"),
                    round: ratio,
                    corners: ["top_left", "top_right", "bottom_right", "bottom_left"].map(|k| c.has(k)),
                },
                None => PadShape::RoundRect { ratio },
            },
            "trapezoid" => PadShape::Trapezoid {
                delta: p
                    .get("rect_delta")
                    .map_or(Point::ZERO, |d| Point::mm(d.num(2), d.num(1))),
            },
            "custom" => PadShape::Custom {
                rect: p
                    .get("options")
                    .and_then(|o| o.get("anchor"))
                    .is_some_and(|a| a.arg(1) == "rect"),
                parts: p
                    .get("primitives")
                    .map_or(&[][..], |n| n.list())
                    .iter()
                    .filter_map(|s| self.shape(s, s.name().strip_prefix("gr_")?))
                    .collect(),
            },
            _ => PadShape::Rect,
        };
        Pad {
            number: p.arg(1).into(),
            kind: match p.arg(2) {
                "thru_hole" => PadKind::Through,
                "np_thru_hole" => PadKind::Unplated,
                "connect" => PadKind::Edge,
                _ => PadKind::Smd,
            },
            shape,
            at: at.point(),
            angle: at.num(3),
            size: (mm(size.num(1)), mm(size.num(2))),
            offset: drill.map_or(Point::ZERO, |d| d.at("offset")),
            drill: hole.filter(|h| h.0 > 0),
            layers: self.set(p),
            net: self.net(p),
            function: None,
            mask_margin: None,
            paste_margin: None,
            paste_ratio: None,
            clearance: None,
            src: None,
        }
    }
}

fn arc(n: &Node) -> Arc3 {
    Arc3 {
        start: n.at("start"),
        mid: n.at("mid"),
        end: n.at("end"),
    }
}

/// Reads a board. A file without a stackup gets an ordinary one, which the crate itself never does.
pub fn read(path: &std::path::Path) -> Board {
    let text = std::fs::read_to_string(path).unwrap();
    let root = parse(&text);
    let mut names = Names {
        layers: HashMap::new(),
        copper: LayerSet::default(),
        nets: HashMap::new(),
        numbers: HashMap::new(),
    };
    let mut layers = vec![];
    for l in &root.get("layers").unwrap().list()[1..] {
        let name = l.arg(1);
        let id = LayerId(layers.len() as u8);
        let copper = name.ends_with(".Cu");
        names.layers.insert(name.into(), id);
        if copper {
            names.copper.insert(id);
        }
        layers.push(Layer {
            name: name.into(),
            title: None,
            kind: match name {
                _ if copper => LayerKind::Copper(CopperUse::Signal),
                "Edge.Cuts" => LayerKind::Edge,
                _ => LayerKind::User,
            },
            side: if name.starts_with("F.") {
                Side::Top
            } else if name.starts_with("B.") {
                Side::Bottom
            } else {
                Side::Inner
            },
        });
    }
    let mut nets = vec![Net::default()];
    for n in root.all("net").filter(|n| !n.arg(2).is_empty()) {
        names.numbers.insert(n.arg(1).into(), NetId(nets.len() as u32));
        names.nets.insert(n.arg(2).into(), NetId(nets.len() as u32));
        nets.push(Net {
            name: n.arg(2).into(),
            class: 0,
        });
    }
    if nets.len() == 1 {
        // Newest files only name nets where they are used.
        fn walk<'a>(n: &Node<'a>, out: &mut Vec<&'a str>) {
            if n.name() == "net" {
                out.push(n.arg(1));
            }
            n.list().iter().for_each(|n| walk(n, out));
        }
        let mut found = vec![];
        walk(&root, &mut found);
        for name in found.into_iter().filter(|n| !n.is_empty()) {
            if !names.nets.contains_key(name) {
                names.nets.insert(name.into(), NetId(nets.len() as u32));
                nets.push(Net {
                    name: name.into(),
                    class: 0,
                });
            }
        }
    }
    let mut stackup = vec![];
    let sheet = |name: &str, kind, thickness| StackLayer {
        name: name.into(),
        kind,
        thickness,
        material: None,
        colour: None,
        permittivity: None,
        loss_tangent: None,
        roughness: None,
    };
    if let Some(s) = root.get("setup").and_then(|s| s.get("stackup")) {
        for l in s.all("layer") {
            let name = l.arg(1);
            let thickness = l.all("thickness").map(|t| t.num(1)).sum::<f64>();
            let kind = match names.layers.get(name) {
                Some(&id) if name.ends_with(".Cu") => StackKind::Copper(id),
                _ if name.starts_with("dielectric") => StackKind::Core,
                _ => StackKind::Finish,
            };
            stackup.push(sheet(name, kind, mm(thickness)));
        }
    } else {
        let n = names.copper.iter().count();
        for (i, id) in names.copper.iter().enumerate() {
            if i > 0 {
                stackup.push(sheet(
                    "dielectric",
                    StackKind::Core,
                    mm((1.6 - 0.035 * n as f64) / (n - 1) as f64),
                ));
            }
            stackup.push(sheet(
                &layers[id.0 as usize].name.clone(),
                StackKind::Copper(id),
                35_000,
            ));
        }
    }
    let tracks = root.list().iter().filter_map(|t| {
        let shape = match t.name() {
            "segment" => TrackShape::Line {
                start: t.at("start"),
                end: t.at("end"),
            },
            "arc" => TrackShape::Arc(arc(t)),
            _ => return None,
        };
        Some(Track {
            shape,
            width: mm(t.value("width")),
            layer: names.layer(t),
            net: names.net(t),
            locked: false,
            src: None,
        })
    });
    let vias = root.all("via").map(|v| {
        let span = v.get("layers").unwrap();
        Via {
            at: v.at("at"),
            size: mm(v.value("size")),
            // RoyalBlue54L-Feather holds 0.00001 mm for its vias. Taken as 0.2 mm, a guess.
            drill: mm(Some(v.value("drill")).filter(|&d| d > 0.01).unwrap_or(0.2)),
            kind: ViaKind::Through,
            span: (names.layers[span.arg(1)], names.layers[span.arg(2)]),
            pads: {
                let (a, b) = (names.layers[span.arg(1)], names.layers[span.arg(2)]);
                names
                    .copper
                    .iter()
                    .filter(|l| (a.min(b)..=a.max(b)).contains(l))
                    .collect()
            },
            net: names.net(v),
            locked: false,
            src: None,
        }
    });
    let footprints = root.all("footprint").map(|f| {
        let at = f.get("at").unwrap();
        let text = |name: &str| {
            let new = f.all("property").find(|p| p.arg(1) == name).map(|p| p.arg(2));
            new.or_else(|| {
                f.all("fp_text")
                    .find(|t| t.arg(1) == name.to_lowercase())
                    .map(|t| t.arg(2))
            })
            .unwrap_or("")
        };
        Arc::new(Footprint {
            library: f.arg(1).into(),
            uuid: "".into(),
            place: Placement {
                at: at.point(),
                angle: at.num(3),
            },
            side: Side::Top,
            locked: false,
            properties: ["Reference", "Value"]
                .map(|n| Property {
                    name: n.into(),
                    value: text(n).into(),
                    text: None,
                })
                .to_vec(),
            description: None,
            path: None,
            flags: FootprintFlags::default(),
            pads: f.all("pad").map(|p| names.pad(p)).collect(),
            shapes: f
                .list()
                .iter()
                .filter_map(|s| names.shape(s, s.name().strip_prefix("fp_")?))
                .collect(),
            texts: vec![],
            zones: f.all("zone").map(|z| Arc::new(names.zone(z))).collect(),
            models: vec![],
            net_ties: vec![],
            clearance: None,
            src: None,
        })
    });
    Board {
        tracks: Arc::new(tracks.collect()),
        vias: Arc::new(vias.collect()),
        footprints: Arc::new(footprints.collect()),
        zones: Arc::new(root.all("zone").map(|z| Arc::new(names.zone(z))).collect()),
        shapes: Arc::new(
            root.list()
                .iter()
                .filter_map(|s| names.shape(s, s.name().strip_prefix("gr_")?))
                .collect(),
        ),
        layers: layers.into(),
        nets: nets.into(),
        stackup: stackup.into(),
        ..Default::default()
    }
}

pub fn demo(name: &str) -> std::path::PathBuf {
    let base = std::env::var_os("ECAD_CORPUS").map(std::path::PathBuf::from);
    let base =
        base.unwrap_or_else(|| std::path::PathBuf::from(std::env::var_os("HOME").unwrap()).join(".cache/ecad-corpus"));
    base.join("kicad/demos").join(name)
}
