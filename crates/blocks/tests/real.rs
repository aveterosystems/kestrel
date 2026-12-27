//! One channel of KiCad's demo mixer as a block. The board has four of them.

use std::path::{Path, PathBuf};
use std::process::Command;

use ecad_blocks::*;
use ecad_edit::schematic::SheetItem;
use ecad_kicad::{ListedLibrary, load_board, load_schematic};
use ecad_nets::Item;

/// How the things of one list of a sheet are told apart.
type Kind = fn(u32) -> Item;

fn mixer() -> PathBuf {
    let corpus = std::env::var_os("ECAD_CORPUS").map(PathBuf::from);
    let corpus = corpus.unwrap_or_else(|| Path::new(&std::env::var_os("HOME").unwrap()).join(".cache/ecad-corpus"));
    corpus.join("kicad/demos/multichannel/multichannel_mixer.kicad_pcb")
}

fn kicad(words: &[&str], file: &Path, to: &Path) -> String {
    let program = std::env::var("KICAD_CLI").unwrap_or("/Applications/KiCad/KiCad.app/Contents/MacOS/kicad-cli".into());
    let done = Command::new(program)
        .args(words)
        .arg("-o")
        .arg(to)
        .arg(file)
        .output()
        .unwrap();
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    std::fs::read_to_string(to).unwrap()
}

#[test]
#[ignore = "needs the corpus and KiCad"]
fn a_channel_of_a_mixer_fits_all_four() {
    let loaded = load_board(&mixer()).unwrap();
    let schematic = load_schematic(&mixer().with_extension("kicad_sch")).unwrap().schematic;
    let board = &loaded.board;
    let (instance, channel) = (0..)
        .zip(&*schematic.instances)
        .find(|(_, i)| &*i.name == "CH1")
        .unwrap();
    let sheet = &schematic.sheets[channel.sheet];
    let lists: [(Kind, usize); 5] = [
        (Item::Symbol, sheet.symbols.len()),
        (Item::Wire, sheet.wires.len()),
        (Item::Junction, sheet.junctions.len()),
        (Item::Label, sheet.labels.len()),
        (Item::Text, sheet.texts.len()),
    ];
    let items = lists.iter().flat_map(|&(kind, count)| (0..count as u32).map(kind));
    let items: Vec<_> = items
        .map(|item| SheetItem {
            sheet: channel.sheet as u32,
            item,
        })
        .collect();
    let on = |part: &ecad_model::Footprint| {
        part.path
            .as_deref()
            .unwrap_or("")
            .starts_with(&format!("{}/", &channel.path[channel.path.rfind('/').unwrap()..]))
    };
    let parts: Vec<u32> = (0..)
        .zip(&*board.footprints)
        .filter(|(_, part)| on(part))
        .map(|(n, _)| n)
        .collect();
    assert!(parts.len() > 10, "{}", parts.len());

    let folder = std::env::temp_dir().join(format!("ecad-real-block-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let along = with_copper(board, &parts);
    let new = NewBlock {
        name: "Channel strip",
        about: About::default(),
        schematic: &schematic,
        instance,
        items: &items,
        layout: Some(Laid {
            loaded: &loaded,
            board,
            items: &along,
        }),
    };
    save_block(&folder, &new, false).unwrap();
    let library = ListedLibrary {
        name: "Mine".into(),
        path: folder.clone(),
        is_kicads: true,
    };
    let entry = list_blocks(&[library]).remove(0);
    let content = entry.read().unwrap();
    assert!(content.circuit.is_some());
    let block = content.layout.unwrap();
    assert_eq!(block.parts().len(), parts.len());
    assert_eq!(block.others().len(), along.len() - parts.len());
    let twins = block.twins_on(board).unwrap();
    println!(
        "{} parts, {} others, {} twins",
        parts.len(),
        block.others().len(),
        twins.len()
    );
    assert_eq!(twins.len(), 4);

    let files = folder.join("Channel strip.kicad_block");
    let netlist = kicad(
        &["sch", "export", "netlist"],
        &files.join("Channel strip.kicad_sch"),
        &folder.join("out.net"),
    );
    let names = parts.iter().map(|&n| board.footprints[n as usize].reference());
    names.for_each(|name| assert!(netlist.contains(&format!("(ref \"{name}\")")), "{name}"));
    let report = kicad(
        &["pcb", "drc", "--format", "json"],
        &files.join("Channel strip.kicad_pcb"),
        &folder.join("drc.json"),
    );
    assert!(report.contains("violations"));
    std::fs::remove_dir_all(&folder).unwrap();
}
