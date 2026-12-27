//! The nets of a drawing, by our own reckoning and by KiCad's, against what was asked for.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command as Program;

use ecad_arrange::{Drawing, Error, Request, Watch, arrange};
use ecad_edit::schematic::History;
use ecad_kicad::{LoadedSchematic, Node, Tree, load_schematic, new_project, write_schematic};
use ecad_model::Schematic;
use ecad_nets::{Item, Nets, Page, pins, stacked};

use crate::common::{Folder, kicad};

/// Sets of pins that are joined, each as `U1.3`. Pins alone don't count.
pub type Joined = BTreeSet<BTreeSet<String>>;

/// An empty sheet in a folder of its own.
pub fn empty(folder: &Folder, paper: &str) -> LoadedSchematic {
    let project = new_project(&folder.0.join(format!("drawn-{paper}"))).unwrap();
    let path = project.with_extension("kicad_sch");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text.replace("(paper \"A4\")", &format!("(paper \"{paper}\")"))).unwrap();
    load_schematic(&path).unwrap()
}

/// Draws a circuit on the smallest paper that has room for it.
pub fn draw(folder: &Folder, request: &Request) -> Result<(LoadedSchematic, Drawing), String> {
    for paper in ["A4", "A3", "A2", "A1", "A0"] {
        let loaded = empty(folder, paper);
        match arrange(&loaded.schematic, request, Watch::default()) {
            Ok(drawing) => return Ok((loaded, drawing)),
            Err(Error::NoRoom { .. }) => {}
            Err(error) => return Err(error.to_string()),
        }
    }
    Err("No paper is large enough.".into())
}

/// What the nets of a schematic join.
pub fn ours(schematic: &Schematic) -> Joined {
    let nets = Nets::build(schematic);
    let mut all = Joined::new();
    for net in nets.all() {
        let mut here = BTreeSet::new();
        for &(instance, item) in nets.items(net) {
            let Item::Pin(n, k) = item else { continue };
            let page = Page::new(schematic, instance as usize).unwrap();
            let symbol = &page.sheet().symbols[n as usize];
            let reference = page.reference(symbol);
            let pin = pins(page.sheet(), symbol, page.unit(symbol)).nth(k as usize).unwrap();
            if !reference.starts_with('#') {
                let pads = stacked(&pin.number).unwrap_or_else(|| vec![pin.number.to_string()]);
                here.extend(pads.iter().map(|pad| format!("{reference}.{pad}")));
            }
        }
        if here.len() > 1 {
            all.insert(here);
        }
    }
    all
}

/// The nets by their names, as KiCad's program lists them.
pub fn theirs(path: &Path) -> BTreeMap<String, BTreeSet<String>> {
    let to = path.with_extension("net");
    let args = ["sch", "export", "netlist", "--format", "kicadsexpr", "-o"];
    assert!(kicad(
        &[&args[..], &[to.to_str().unwrap(), path.to_str().unwrap()]].concat()
    ));
    let tree = Tree::read(&to).unwrap();
    let text = |n: Option<Node>| n.unwrap().arg(0).unwrap().text().into_owned();
    let nets = tree.root().get("nets").unwrap();
    let pins = |net: Node| {
        let nodes = net.all("node");
        nodes
            .map(|n| format!("{}.{}", text(n.get("ref")), text(n.get("pin"))))
            .collect()
    };
    nets.all("net").map(|net| (text(net.get("name")), pins(net))).collect()
}

/// The sets of pins that a request for an empty sheet asks for.
pub fn asked(request: &Request) -> Joined {
    let mut sets: Vec<(Option<String>, BTreeSet<String>)> = Vec::new();
    for net in &request.nets {
        let mut whole = (net.name.as_ref().map(|n| n.to_string()), BTreeSet::new());
        whole.1.extend(net.pins.iter().map(|pin| pin.to_string()));
        sets.retain(|set| {
            let same = set.0.is_some() && set.0 == whole.0 || !set.1.is_disjoint(&whole.1);
            if same {
                whole.1.extend(set.1.iter().cloned());
                whole.0 = whole.0.take().or(set.0.clone());
            }
            !same
        });
        sets.push(whole);
    }
    sets.into_iter().map(|set| set.1).filter(|set| set.len() > 1).collect()
}

/// Puts a drawing on the sheet as one step, and saves it.
pub fn save(loaded: &LoadedSchematic, drawing: &Drawing) -> PathBuf {
    let mut history = History::new(loaded.schematic.clone());
    history.apply_as_one(&drawing.outcomes, "Draw circuit");
    let files = write_schematic(loaded, history.schematic()).unwrap();
    for file in &files {
        std::fs::write(&file.path, file.tree.to_bytes()).unwrap();
    }
    files[0].path.clone()
}

/// A picture of the first page, when they are wanted.
pub fn picture(name: &str, path: &Path) {
    picture_of_page(name, path, "1");
}

/// The same of a page by its number.
pub fn picture_of_page(name: &str, path: &Path, page: &str) {
    let Some(folder) = std::env::var_os("PICTURES").map(PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&folder).unwrap();
    let pdf = path.with_extension("pdf");
    assert!(kicad(&[
        "sch",
        "export",
        "pdf",
        "--pages",
        page,
        "-o",
        pdf.to_str().unwrap(),
        path.to_str().unwrap()
    ]));
    let to = folder.join(name);
    let args = ["-r", "130", "-png", "-singlefile"];
    let made = Program::new("pdftoppm").args(args).arg(&pdf).arg(&to).status().unwrap();
    assert!(made.success());
}

/// The errors of KiCad's electrical rules, but for supplies that nothing drives, which a circuit without its source has.
pub fn erc(path: &Path) -> Vec<String> {
    let to = path.with_extension("erc");
    let args = ["sch", "erc", "--severity-all", "-o"];
    assert!(kicad(
        &[&args[..], &[to.to_str().unwrap(), path.to_str().unwrap()]].concat()
    ));
    let report = std::fs::read_to_string(&to).unwrap();
    let expected = [
        "[power_pin_not_driven]",
        "[lib_symbol_issues]",
        "[footprint_link_issues]",
        "[lib_symbol_mismatch]",
    ];
    let lines = report.lines().filter(|line| line.starts_with('['));
    lines
        .filter(|line| !expected.iter().any(|e| line.starts_with(e)))
        .map(str::to_owned)
        .collect()
}
