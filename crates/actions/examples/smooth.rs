#[path = "../../check/tests/boards/mod.rs"]
mod boards;
#[path = "../../route/tests/kicad_trial/mod.rs"]
mod kicad_trial;
use ecad_actions::{Draft, Start, Watch, find};
use ecad_edit::History;
fn main() {
    let mut a = std::env::args().skip(1);
    let folder = std::path::PathBuf::from(a.next().unwrap());
    for board in a {
        let mut trial = kicad_trial::Trial::read(std::path::Path::new(&board));
        trial.folder = folder.clone();
        let mut name = board.replace('/', "_");
        name = name.split_off(name.len().saturating_sub(60)).replace(".kicad_pcb", "");
        let run = |b: &ecad_model::Board| {
            let mut draft = Draft::new(Start {
                board: trial.filled(b),
                settings: trial.settings.clone(),
                ..Start::default()
            })
            .unwrap();
            let t = std::time::Instant::now();
            let said = draft
                .take(find("smooth_tracks").unwrap(), &serde_json::json!({}), Watch::default())
                .map(|d| d.said.clone());
            let t = t.elapsed().as_secs_f64();
            let mut h = History::new(b.clone());
            for c in draft.commands() {
                h.apply(&c).unwrap();
            }
            (h.board().clone(), said, t)
        };
        let (after, said, t) = run(&trial.loaded.board);
        println!("{name}\t{} tracks\t{said:?}\t{t:.2} s", trial.loaded.board.tracks.len());
        println!("   again {:?}", run(&after).1);
        trial.save(&trial.loaded.board, &format!("before_{name}"));
        trial.save(&after, &format!("after_{name}"));
        std::mem::forget(trial);
    }
}
