use std::time::Instant;

use super::*;
use crate::export::choices::{Origin, is_needed};

/// Exports boards by the window, for the tests in `crates/fab/tests/against_kicad` to compare with KiCad's files.
/// `BOARDS=<folder>` is where those tests keep a folder for each board, `OURS=<folder>` is where ours go, and
/// `BOARD=video,StickHub` takes only boards with these words in their names. It does not run in release, as GPUI only
/// says where a button is in builds for debugging.
#[gpui::test]
#[ignore = "needs what the tests of ecad-fab keep of KiCad"]
fn exports_for_the_comparison_with_kicad(cx: &mut TestAppContext) {
    let folder = |name: &str| PathBuf::from(std::env::var_os(name).unwrap_or_else(|| panic!("{name} is not set")));
    let (boards, ours) = (folder("BOARDS"), folder("OURS"));
    let wanted = std::env::var("BOARD").unwrap_or_default();
    let (view, cx) = shown(crate::example::design(), cx);
    for name in names(&boards) {
        if !wanted.split(',').any(|word| name.contains(word)) {
            continue;
        }
        let design = open_design(&boards.join(&name).join("board.kicad_pcb")).unwrap();
        view.update_in(cx, |this, window, cx| {
            this.close_overlay(window, cx);
            this.set_design(design, None, cx);
            // As KiCad was asked for them.
            let layers = this.design.board.layers.iter();
            let drawings = layers.filter(|layer| !is_needed(layer));
            this.settings.export.drawings = drawings.map(|layer| layer.name.to_string()).collect();
            this.settings.export.origin = Origin::Zero;
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("f f");
        if cx.debug_bounds("Done").is_some() {
            click("Done", cx);
            cx.simulate_keystrokes("f f");
        }
        click("choose place", cx);
        let to = ours.join(&name);
        cx.simulate_path_prompt_response(|_| Some(vec![to]));
        cx.run_until_parked();
        let start = Instant::now();
        click("Export files", cx);
        let files = view.update(cx, |this, _| written(this).expect("it was written"));
        println!("{name}: {files} files in {:?}", start.elapsed());
    }
}
