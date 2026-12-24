//! What KiCad itself makes of a schematic. `$KICAD_CLI` can say where it is.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

use ecad_kicad::Tree;

/// The pins of every net, such as "R1.2".
pub(super) type Netlist = BTreeMap<String, BTreeSet<String>>;

fn kicad(arguments: &[&str]) {
    let program =
        std::env::var("KICAD_CLI").unwrap_or_else(|_| "/Applications/KiCad/KiCad.app/Contents/MacOS/kicad-cli".into());
    // Only a crash gives no code, and the next try often works.
    let run = || std::process::Command::new(&program).args(arguments).output().unwrap();
    let done = (0..6).map(|_| run()).find(|done| done.status.code().is_some()).unwrap();
    assert!(done.status.success(), "{done:?}");
}

pub(super) fn nets_by_kicad(top: &Path) -> Netlist {
    let to = top.with_extension("net");
    let paths = [to.to_str().unwrap(), top.to_str().unwrap()];
    kicad(
        &[
            &["sch", "export", "netlist", "--format", "kicadsexpr", "-o"][..],
            &paths,
        ]
        .concat(),
    );
    let tree = Tree::read(&to).unwrap();
    let text = |node: ecad_kicad::Node, name: &str| node.get(name).unwrap().arg(0).unwrap().text().into_owned();
    let nets = tree.root().get("nets").unwrap();
    let pins = |net: ecad_kicad::Node| {
        net.all("node")
            .map(|pin| format!("{}.{}", text(pin, "ref"), text(pin, "pin")))
            .collect()
    };
    nets.all("net").map(|net| (text(net, "name"), pins(net))).collect()
}

/// How often KiCad finds each kind of fault.
pub(super) fn faults_by_kicad(top: &Path) -> BTreeMap<String, usize> {
    let to = top.with_extension("json");
    let paths = [to.to_str().unwrap(), top.to_str().unwrap()];
    kicad(&[&["sch", "erc", "--format", "json", "--severity-all", "-o"][..], &paths].concat());
    let report: serde_json::Value = serde_json::from_slice(&std::fs::read(to).unwrap()).unwrap();
    let mut all = BTreeMap::new();
    for sheet in report["sheets"].as_array().unwrap() {
        for fault in sheet["violations"].as_array().unwrap() {
            *all.entry(fault["type"].as_str().unwrap().to_owned()).or_default() += 1;
        }
    }
    all
}
