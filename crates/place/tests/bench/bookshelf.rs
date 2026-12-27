//! Reads the open benchmark of the paper on Cypress (N. Zhang et al., "Cypress: VLSI-inspired PCB placement with GPU
//! acceleration", ISPD 2025), which is in the Bookshelf format, and makes boards of it.
//!
//! One unit of it is 0.1 mm. Parts on the bottom have a turn that begins with F, and all places and sizes are as seen
//! from above.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ecad_model::*;

/// One unit.
pub const UNIT: Nm = 100_000;

pub struct Node {
    pub name: String,
    pub size: (Nm, Nm),
    pub at: (f64, f64),
    pub is_below: bool,
}

pub struct Design {
    pub nodes: Vec<Node>,
    /// The node of each pin and how far the pin is from its middle.
    pub nets: Vec<Vec<(usize, f64, f64)>>,
    pub size: (Nm, Nm),
}

/// Where `git clone https://github.com/NVlabs/Cypress` went.
pub fn folder() -> PathBuf {
    let home = PathBuf::from(std::env::var("HOME").expect("a home"));
    std::env::var("CYPRESS").map_or_else(|_| home.join(".cache/ecad-placement/cypress"), PathBuf::from)
}

/// The lines of a file without its first one and its comments.
fn lines(path: &Path) -> Vec<Vec<String>> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let words = |line: &str| {
        line.replace(':', " ")
            .split_whitespace()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let lines = text.lines().map(|line| words(line.split('#').next().unwrap_or("")));
    lines.filter(|words| !words.is_empty() && words[0] != "UCLA").collect()
}

fn with_ending(folder: &Path, ending: &str) -> PathBuf {
    let files = std::fs::read_dir(folder)
        .expect("the benchmark")
        .map(|entry| entry.unwrap().path());
    files
        .into_iter()
        .find(|path| path.extension().is_some_and(|e| e == ending))
        .expect("a file")
}

/// Which side the parts are on where the paper's own runs had them, for the two designs it turned some over in.
fn bookshelf(number: usize) -> PathBuf {
    let of_design = folder().join(format!("artifacts/benchmarks/small-{number}"));
    let turned_over = of_design.join("bookshelf-flip");
    if turned_over.is_dir() {
        turned_over
    } else {
        of_design.join("bookshelf")
    }
}

pub fn read(number: usize) -> Design {
    let folder = bookshelf(number);
    let num = |word: &str| word.parse::<f64>().expect("a number");
    let mut nodes: Vec<Node> = lines(&with_ending(&folder, "nodes"))
        .into_iter()
        .filter(|words| !words[0].starts_with("Num"))
        .map(|words| Node {
            size: (num(&words[1]) as Nm, num(&words[2]) as Nm),
            name: words[0].clone(),
            at: (0.0, 0.0),
            is_below: false,
        })
        .collect();
    let places: HashMap<String, usize> = nodes
        .iter()
        .enumerate()
        .map(|(n, node)| (node.name.clone(), n))
        .collect();
    put(&mut nodes, &places, &with_ending(&folder, "pl"));
    let mut nets: Vec<Vec<(usize, f64, f64)>> = Vec::new();
    for words in lines(&with_ending(&folder, "nets")) {
        match words[0].as_str() {
            "NetDegree" => nets.push(Vec::new()),
            word if word.starts_with("Num") => {}
            name => nets.last_mut().expect("a net").push((
                places[name],
                num(&words[words.len() - 2]),
                num(&words[words.len() - 1]),
            )),
        }
    }
    let rows = lines(&with_ending(&folder, "scl"));
    let after = |word: &str| {
        let row = rows.iter().find(|row| row.contains(&word.to_owned())).expect("a row");
        num(&row[row.iter().position(|w| w == word).unwrap() + 1]) as Nm
    };
    Design {
        nodes,
        nets,
        size: (after("NumSites"), after("NumRows")),
    }
}

fn put(nodes: &mut [Node], places: &HashMap<String, usize>, path: &Path) {
    for words in lines(path) {
        if let Some(&n) = places.get(&words[0]) {
            nodes[n].at = (words[1].parse().unwrap(), words[2].parse().unwrap());
            nodes[n].is_below = words.get(3).is_some_and(|turn| turn.starts_with('F'));
        }
    }
}

/// The layout that the authors of the paper publish as theirs, for the same design.
pub fn published(number: usize) -> Option<Design> {
    let mut design = read(number);
    let mut open = vec![folder().join(format!("artifacts/results/small-{number}"))];
    while let Some(path) = open.pop() {
        if path.is_dir() {
            open.extend(std::fs::read_dir(&path).ok()?.map(|entry| entry.unwrap().path()));
        } else if path.extension().is_some_and(|e| e == "pl") {
            let places = design
                .nodes
                .iter()
                .enumerate()
                .map(|(n, node)| (node.name.clone(), n))
                .collect();
            put(&mut design.nodes, &places, &path);
            return Some(design);
        }
    }
    None
}

/// The room, in whole units, that nine tenths of the parts of a design keep to the next one on their side.
pub fn room_kept(design: &Design) -> Nm {
    let reach = |n: &Node| (n.at.0, n.at.1, n.at.0 + n.size.0 as f64, n.at.1 + n.size.1 as f64);
    let gap = |a: &Node, b: &Node| {
        let (a, b) = (reach(a), reach(b));
        (b.0 - a.2).max(a.0 - b.2).max(b.1 - a.3).max(a.1 - b.3)
    };
    let nodes = || design.nodes.iter().enumerate();
    let mut gaps: Vec<f64> = nodes()
        .map(|(n, a)| {
            let others = nodes().filter(|(m, b)| *m != n && b.is_below == a.is_below);
            others.map(|(_, b)| gap(a, b)).fold(f64::MAX, f64::min)
        })
        .collect();
    gaps.sort_by(f64::total_cmp);
    gaps[gaps.len() / 10].max(0.0) as Nm
}

const TOP: u8 = 0;
const YARD: u8 = 2;
const EDGE: LayerId = LayerId(4);

/// The board of a design, with every part beside it. The origin of a part is its lower left corner.
pub fn board(design: &Design) -> Board {
    let layer = |name: &str, kind: LayerKind, side: Side| Layer {
        name: name.into(),
        title: None,
        kind,
        side,
    };
    let copper = LayerKind::Copper(CopperUse::Signal);
    let mut parts: Vec<Footprint> = design.nodes.iter().map(part).collect();
    for (n, net) in (1..).zip(&design.nets) {
        for &(node, x, y) in net {
            let (width, height) = design.nodes[node].size;
            let half = |size: Nm| size as f64 / 2.0;
            let at = Point::new(
                ((x + half(width)) * UNIT as f64) as Nm,
                ((y + half(height)) * UNIT as f64) as Nm,
            );
            let below = u8::from(design.nodes[node].is_below);
            let pads = &mut parts[node].pads;
            pads.push(Pad {
                number: (pads.len() + 1).to_string().into(),
                shape: PadShape::Circle,
                at,
                size: (UNIT / 100, UNIT / 100),
                layers: std::iter::once(LayerId(TOP + below)).collect(),
                net: NetId(n),
                ..Pad::default()
            });
        }
    }
    let net = |n: usize| Net {
        name: if n == 0 { "".into() } else { format!("N{n}").into() },
        class: 0,
    };
    let corner = Point::new(design.size.0 * UNIT, design.size.1 * UNIT);
    Board {
        layers: Arc::new(vec![
            layer("F.Cu", copper, Side::Top),
            layer("B.Cu", copper, Side::Bottom),
            layer("F.CrtYd", LayerKind::Courtyard, Side::Top),
            layer("B.CrtYd", LayerKind::Courtyard, Side::Bottom),
            layer("Edge.Cuts", LayerKind::Edge, Side::Inner),
        ]),
        nets: Arc::new((0..=design.nets.len()).map(net).collect()),
        footprints: Arc::new(parts.into_iter().map(Arc::new).collect()),
        shapes: Arc::new(vec![rect(Point::ZERO, corner, EDGE)]),
        ..Board::default()
    }
}

fn part(node: &Node) -> Footprint {
    let corner = Point::new(node.size.0 * UNIT, node.size.1 * UNIT);
    let below = u8::from(node.is_below);
    Footprint {
        properties: vec![Property {
            name: "Reference".into(),
            value: node.name.as_str().into(),
            text: None,
        }],
        place: Placement {
            at: Point::mm(-1000.0, 0.0),
            angle: 0.0,
        },
        side: if node.is_below { Side::Bottom } else { Side::Top },
        shapes: vec![rect(Point::ZERO, corner, LayerId(YARD + below))],
        ..Footprint::default()
    }
}

fn rect(a: Point, b: Point, layer: LayerId) -> Shape {
    Shape {
        kind: ShapeKind::Rect { a, b, radius: 0 },
        width: 0,
        style: LineStyle::Solid,
        fill: Fill::None,
        layer,
        net: NetId::NONE,
        src: None,
    }
}
