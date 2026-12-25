//! Runs the checks over all parts of the installed KiCad that name a footprint, and prints what they report. Run with
//! `cargo test --release -p ecad-parts --test fit_together -- --ignored --nocapture`.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use ecad_kicad::{KicadFolders, load_footprint};
use ecad_model::Footprint;
use ecad_parts::{Legs, Triangle, Weight, check_model, check_pins, legs, plain_layers, read_index, read_symbol};
use ecad_render::three::{Library, triangles};

/// What is said of a model that fits, once it is turned by a quarter. `None` if it does not fit to begin with.
fn turned_on_purpose(footprint: &Footprint, model: &[Triangle]) -> Option<&'static str> {
    let Legs { on, of } = legs(footprint, model, 0);
    if on < of || of == 0 {
        return None;
    }
    let turned: Vec<_> = model
        .iter()
        .map(|triangle| triangle.map(|[x, y, z]| [-y, x, z]))
        .collect();
    let model = check_model(footprint, Ok(&turned))?;
    Some(match (model.weight, model.turn) {
        (Weight::Bad, Some(_)) => "noticed",
        (Weight::Good, _) => "fits this way too",
        _ => "not noticed",
    })
}

#[test]
#[ignore = "needs an installed KiCad and takes minutes"]
fn installed_parts_are_not_called_wrong_without_cause() {
    let trial = std::env::temp_dir().join(format!("parts-together-{}", std::process::id()));
    let shared = KicadFolders::installed().unwrap().shared;
    let settings = trial.join("settings");
    std::fs::create_dir_all(&settings).unwrap();
    for table in ["sym-lib-table", "fp-lib-table"] {
        std::fs::copy(shared.join("template").join(table), settings.join(table)).unwrap();
    }
    let index = read_index(
        &trial,
        &KicadFolders { settings, shared },
        &[],
        &trial.join("index.json"),
    );
    // By footprint, so that each model is read once.
    let mut parts: BTreeMap<&str, Vec<_>> = BTreeMap::new();
    for library in &index.symbols {
        for symbol in library.symbols.iter().filter(|symbol| !symbol.footprint.is_empty()) {
            parts.entry(&symbol.footprint).or_default().push((library, symbol));
        }
    }
    let parts: Vec<_> = parts.into_iter().collect();
    let (next, lines) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    let models = Library {
        cache: std::env::var_os("SHAPES").map(Into::into),
        ..Library::default()
    };
    let work = || {
        while let Some((id, symbols)) = parts.get(next.fetch_add(1, Ordering::Relaxed)) {
            let mut said = Vec::new();
            match index.find_footprint(id) {
                None => said.push(format!("Missing\t{id}\t\t{} symbols", symbols.len())),
                Some((library, footprint)) => {
                    let read = load_footprint(&library.file(footprint), &plain_layers())
                        .unwrap()
                        .footprint;
                    let model = triangles(&read, &models);
                    let model = model.as_deref().map_err(|why| &**why);
                    if let Ok(model) = model {
                        said.extend(turned_on_purpose(&read, model).map(|what| format!("Turned\t{id}\t\t{what}")));
                    }
                    for (library, symbol) in symbols {
                        let mut checks = check_pins(&read_symbol(library, symbol).unwrap(), &read);
                        checks.extend(check_model(&read, model));
                        let id_of_symbol = library.id(symbol);
                        said.extend(
                            checks
                                .iter()
                                .map(|c| format!("{:?}\t{id}\t{id_of_symbol}\t{}", c.weight, c.text)),
                        );
                    }
                }
            }
            lines.lock().unwrap().extend(said);
        }
    };
    // Few threads, as reading the models takes long.
    std::thread::scope(|scope| (0..4).for_each(|_| drop(scope.spawn(work))));
    let mut lines = lines.into_inner().unwrap();
    lines.sort();
    lines.iter().for_each(|line| println!("{line}"));
    let bad = lines
        .iter()
        .filter(|line| line.starts_with(&format!("{:?}", Weight::Bad)))
        .count();
    println!("{} footprints, {} lines, {bad} called wrong", parts.len(), lines.len());
    std::fs::remove_dir_all(trial).unwrap();
}
