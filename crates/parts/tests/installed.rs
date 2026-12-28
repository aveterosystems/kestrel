//! The libraries of the KiCad installed on this computer. Run with
//! `cargo test --release -p ecad-parts --test installed -- --ignored --nocapture`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use ecad_kicad::KicadFolders;
use ecad_model::SymbolDef;
use ecad_parts::{Index, Search, footprints_for, read_index, read_symbol};

/// The installed libraries, with KiCad's own tables in place of those of the user.
fn folders(settings: &Path) -> KicadFolders {
    let shared = KicadFolders::installed().unwrap().shared;
    std::fs::create_dir_all(settings).unwrap();
    for table in ["sym-lib-table", "fp-lib-table"] {
        std::fs::copy(shared.join("template").join(table), settings.join(table)).unwrap();
    }
    KicadFolders {
        settings: settings.to_owned(),
        shared,
    }
}

fn files(folder: &Path, end: &str) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path());
    entries.filter(|path| path.to_string_lossy().ends_with(end)).collect()
}

fn read(name: &str) -> (Index, PathBuf, KicadFolders) {
    let trial = std::env::temp_dir().join(format!("parts-installed-{name}-{}", std::process::id()));
    let folders = folders(&trial.join("settings"));
    let index = read_index(&trial, &folders, &[], &trial.join("index.json"));
    (index, trial, folders)
}

#[test]
#[ignore = "needs an installed KiCad"]
fn every_installed_symbol_and_footprint_is_indexed() {
    let start = Instant::now();
    let (index, trial, folders) = read("counts");
    println!("first start {:?}", start.elapsed());
    assert!(index.notes.is_empty(), "{:?}", index.notes);
    // Counted by the layout of the lines, without the reader.
    let mut symbols = 0;
    for file in files(&folders.shared.join("symbols"), ".kicad_sym") {
        let text = std::fs::read_to_string(&file).unwrap();
        let count = text.lines().filter(|line| line.starts_with("\t(symbol \"")).count();
        let name = file.file_stem().unwrap().to_string_lossy().into_owned();
        let library = index.symbols.iter().find(|library| *library.name == *name);
        assert_eq!(library.map(|library| library.symbols.len()), Some(count), "{name}");
        symbols += count;
    }
    let mut footprints = 0;
    for folder in files(&folders.shared.join("footprints"), ".pretty") {
        let count = files(&folder, ".kicad_mod").len();
        let name = folder.file_stem().unwrap().to_string_lossy().into_owned();
        let library = index.footprints.iter().find(|library| *library.name == *name);
        assert_eq!(library.map(|library| library.footprints.len()), Some(count), "{name}");
        footprints += count;
    }
    println!("{symbols} symbols and {footprints} footprints");
    let kept = trial.join("index.json");
    println!("index of {} kB", std::fs::metadata(&kept).unwrap().len() / 1000);
    let start = Instant::now();
    let again = read_index(&trial, &folders, &[], &kept);
    println!("next start {:?}", start.elapsed());
    let count = |index: &Index| index.symbols.iter().map(|library| library.symbols.len()).sum::<usize>();
    assert_eq!(count(&again), symbols);
    time_searches(again);
    std::fs::remove_dir_all(trial).unwrap();
}

fn time_searches(index: Index) {
    let start = Instant::now();
    let search = Search::new(Arc::new(index));
    println!("made ready for searching in {:?}", start.elapsed());
    for (words, best) in [
        ("", "Device:C"),
        ("r", "Device:R"),
        ("ne555", "Timer:NE555D"),
        ("lm358", "Amplifier_Operational:LM358"),
        ("stm32f405rgtx", "MCU_ST_STM32F4:STM32F405RGTx"),
        ("resistor", "Device:R"),
        ("capacitor", "Device:C"),
        ("usb type-c receptacle", ""),
        ("no such part", ""),
    ] {
        let start = Instant::now();
        let found = search.find(words, None, None);
        let took = start.elapsed();
        let named = |place| search.index.symbol(place).map(|(library, symbol)| library.id(symbol));
        let first: Vec<_> = found.places.iter().take(4).filter_map(|place| named(*place)).collect();
        println!("{words:?}: {} in {took:?}: {first:?}", found.places.len());
        assert!(
            best.is_empty() || first.first().is_some_and(|first| first == best),
            "{words}: {first:?}"
        );
    }
    let start = Instant::now();
    let (_, symbol) = search
        .index
        .symbol(search.index.find_symbol("Device:R").unwrap())
        .unwrap();
    println!(
        "{} footprints for Device:R in {:?}",
        footprints_for(&search.index, symbol, &[]).len(),
        start.elapsed()
    );
}

#[test]
#[ignore = "needs an installed KiCad"]
fn every_installed_symbol_can_be_read_alone_as_it_is_in_its_library() {
    let (index, trial, _) = read("symbols");
    for library in &index.symbols {
        let whole = ecad_kicad::load_symbols(&library.path).unwrap();
        for (n, symbol) in library.symbols.iter().enumerate() {
            let alone = read_symbol(library, symbol).unwrap();
            let there = whole.with_text(n).unwrap();
            assert_eq!((&alone.id, &alone.written), (&there.id, &there.written));
            let pins = |symbol: &SymbolDef| symbol.units.iter().map(|unit| unit.pins.clone()).collect::<Vec<_>>();
            assert_eq!(pins(&alone), pins(&there), "{}", there.id);
        }
    }
    std::fs::remove_dir_all(trial).unwrap();
}

/// The drawing of a diode says the same as the names of its pins do, and it tells TVS diodes that work one way round
/// from those that work either way.
#[test]
#[ignore = "needs an installed KiCad"]
fn the_drawing_of_each_installed_diode_says_which_pin_is_the_cathode() {
    let (index, trial, _) = read("diodes");
    let cathode = |symbol: &SymbolDef| ecad_nets::diode_ends(symbol).map(|(_, cathode)| cathode.number.clone());
    let (mut named, mut one_way) = (0, 0);
    let library = index.symbols.iter().find(|library| *library.name == *"Diode").unwrap();
    for entry in library.symbols.iter() {
        let symbol = read_symbol(library, entry).unwrap();
        let mut nameless = symbol.clone();
        let pins = nameless.units.iter_mut().flat_map(|unit| &mut unit.pins);
        let has_names = pins.fold(false, |has, pin| {
            has | (*std::mem::replace(&mut pin.name, "~".into()) == *"K")
        });
        let (by_name, by_drawing) = (cathode(&symbol), cathode(&nameless));
        let about = entry.description.to_lowercase();
        let is_tvs = ["transient", "tvs"].iter().any(|word| about.contains(word))
            && symbol.units.iter().map(|unit| unit.pins.len()).sum::<usize>() == 2;
        if has_names && by_drawing.is_some() {
            assert_eq!(by_name, by_drawing, "{}", library.id(entry));
            named += 1;
        } else if is_tvs && about.contains("unidirectional") {
            assert_eq!(by_drawing.as_deref(), Some("1"), "{}", library.id(entry));
            one_way += 1;
        } else if is_tvs && about.contains("bidirectional") {
            assert_eq!(by_drawing, None, "{}", library.id(entry));
        }
    }
    println!("{named} by name and drawing, {one_way} TVS diodes by drawing alone");
    assert!(named > 400 && one_way > 100);
    std::fs::remove_dir_all(trial).unwrap();
}
