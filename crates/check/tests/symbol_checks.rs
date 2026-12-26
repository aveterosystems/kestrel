//! The symbol checks on the libraries KiCad comes with, which follow KiCad's library rules and so should give
//! almost nothing. On KiCad 10.0.0, 164 of 22,712 symbols have findings, mostly pins shared by two units, which the
//! rules allow and the checks still point out. Run with `cargo test --release -- --ignored`.

use std::path::Path;

use ecad_check::symbol::check;
use ecad_kicad::load_symbols;

#[test]
#[ignore]
fn kicads_own_symbols_are_almost_all_found_tidy() {
    let folder = Path::new("/Applications/KiCad/KiCad.app/Contents/SharedSupport/symbols");
    let mut libraries: Vec<_> = std::fs::read_dir(folder).unwrap().map(|e| e.unwrap().path()).collect();
    libraries.sort();
    let (mut symbols, mut flagged, mut kinds) = (0, 0, std::collections::BTreeMap::<String, usize>::new());
    for path in libraries
        .iter()
        .filter(|p| p.extension().is_some_and(|e| e == "kicad_sym"))
    {
        for symbol in load_symbols(path).unwrap().symbols {
            symbols += 1;
            let found = check(&symbol);
            flagged += usize::from(!found.is_empty());
            for finding in found {
                let kind: String = finding
                    .text
                    .split_whitespace()
                    .filter(|w| !w.chars().any(|c| c.is_ascii_digit()))
                    .collect::<Vec<_>>()
                    .join(" ");
                *kinds.entry(kind).or_default() += 1;
                if std::env::var_os("SHOW").is_some() {
                    eprintln!("{}: {}", symbol.id, finding.text);
                }
            }
        }
    }
    eprintln!("{flagged} of {symbols} symbols have findings: {kinds:#?}");
    assert!(symbols > 20_000);
    assert!(flagged * 100 < symbols, "{flagged} of {symbols}");
}
