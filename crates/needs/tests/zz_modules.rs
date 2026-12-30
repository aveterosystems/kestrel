#[test]
#[ignore]
fn show() {
    for path in std::env::var("BOARDS").unwrap().split(' ') {
        let loaded = ecad_kicad::load_board(path.as_ref()).unwrap();
        let sch = ecad_kicad::load_schematic(&std::path::Path::new(path).with_extension("kicad_sch"))
            .map(|l| l.schematic)
            .unwrap_or_default();
        let board = &loaded.board;
        let found = ecad_needs::find(board, &sch);
        let circuit = ecad_needs::Circuit::read(board, &sch);
        println!("== {path}");
        for m in circuit.modules(&found.needs, |_| false) {
            let n: Vec<_> = m
                .iter()
                .map(|&p| {
                    format!(
                        "{}({})",
                        board.footprints[p].reference(),
                        board.footprints[p]
                            .properties
                            .iter()
                            .find(|p| &*p.name == "Value")
                            .map_or("", |p| &p.value)
                    )
                })
                .collect();
            println!("  {}", n.join(" "));
        }
        let names = |nets: std::collections::BTreeSet<ecad_model::NetId>| {
            nets.iter()
                .map(|n| board.nets[n.0 as usize].name.to_string())
                .collect::<Vec<_>>()
                .join(" ")
        };
        let s = || found.supplies.iter().map(|s| s.net);
        println!("  SUPPLIES {}", names(s().collect()));
        println!("  PATH {}", names(circuit.power_path(s())));
        println!("  MAIN {}", names(circuit.main_path(s())));
        for [a, b] in circuit.way_in() {
            let r = |id: &str| {
                ecad_needs::part_with(board, id)
                    .map(|p| board.footprints[p].reference().to_owned())
                    .unwrap_or_default()
            };
            println!("  WAY {}.{} {}.{}", r(&a.part), a.number, r(&b.part), b.number);
        }
        for n in &found.needs {
            if let ecad_needs::Ask::Near { what, to, limit, .. } = &n.ask {
                let r = |id: &str| {
                    ecad_needs::part_with(board, id)
                        .map(|p| board.footprints[p].reference().to_owned())
                        .unwrap_or_default()
                };
                println!(
                    "      {:?} {} -> {}.{} {:?}",
                    n.kind,
                    r(what.part()),
                    r(&to.part),
                    to.number,
                    limit
                );
            }
        }
    }
}
