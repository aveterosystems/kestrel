use super::fronts::fronts;
#[test]
#[ignore]
fn zz() {
    let path = std::path::PathBuf::from(std::env::var("ZZ_BOARD").unwrap());
    let board = ecad_kicad::load_board(&path).unwrap().board;
    let schematic = ecad_kicad::load_schematic(&path.with_extension("kicad_sch")).map_or_else(
        |e| {
            println!("{e:?}");
            Default::default()
        },
        |l| l.schematic,
    );
    for (n, f) in board.footprints.iter().enumerate() {
        if ecad_place::is_connector(f) {
            println!("{n} {} {:?}", f.reference(), super::facing::facing(&board, f));
        }
    }
    let needs = crate::needs::needs_of(&board, &schematic);
    for wish in fronts(&board, &schematic, &needs) {
        if let ecad_place::Need::InFront { part, faces, rows } = &wish.need {
            println!("{} faces {faces}", board.footprints[*part as usize].reference());
            for row in rows {
                println!(
                    "   {} {:?}",
                    row.is_beside,
                    row.parts
                        .iter()
                        .map(|p| board.footprints[p.part as usize].reference())
                        .collect::<Vec<_>>()
                );
            }
        }
    }
}
