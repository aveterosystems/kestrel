use super::written::{Written, zip};
use super::zip::Archive;
use super::*;
use crate::turned;

fn symbol(name: &str, footprint: &str) -> String {
    format!(
        r#"(symbol "{name}" (property "Reference" "U" (id 0) (at 0 0 0)) (property "Value" "{name}" (id 1) (at 0 0 0))
        (property "Footprint" "{footprint}" (id 2) (at 0 0 0) (effects (font (size 1.27 1.27)) hide))
        (symbol "{name}_1_1" (pin input line (at 0 0 0) (length 2) (name "~" (effects (font (size 1 1)))) (number "1" (effects (font (size 1 1)))))))"#
    )
}

fn library(version: u32, symbols: &[String]) -> String {
    format!(
        "(kicad_symbol_lib (version {version}) (generator site) {})",
        symbols.concat()
    )
}

fn footprint(name: &str, model: &str) -> String {
    format!(
        r#"(module "{name}" (layer F.Cu) (tedit 5A0) (attr smd)
        (pad 1 smd rect (at -1 0) (size 1 1) (layers F.Cu F.Paste F.Mask)) {model})"#
    )
}

fn read(files: &[(&str, &str)]) -> Result<Supplied, String> {
    let files: Vec<_> = files
        .iter()
        .map(|(name, text)| Written::packed(name, text.as_bytes()))
        .collect();
    contents::sorted(Archive::new(zip(&files))?)
}

/// How the files lie in the zips of each site, as far as it matters here.
#[test]
fn the_zips_of_the_usual_sites_are_understood() {
    let own = library(20211014, &[symbol("LM358", "SOIC8")]);
    let body = footprint("SOIC8", "");
    let named = |path: &str| {
        footprint(
            "SOIC8",
            &format!(r#"(model "{path}" (at (xyz 1 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))"#),
        )
    };
    let (samac, easy) = (
        named("LM358.stp"),
        named("${EASYEDA2KICAD}/easyeda2kicad.3dshapes/SO8.wrl"),
    );
    let layouts: [&[(&str, &str)]; 4] = [
        // SnapEDA leaves the two for the user to join.
        &[
            ("LM358.kicad_sym", &own),
            ("SOIC8.kicad_mod", &body),
            ("LM358.step", "solid"),
            ("how-to-import.htm", ""),
        ],
        // Ultra Librarian has every version, and a footprint for each density.
        &[
            ("KiCAD/2024/2024.lib", "EESchema-LIBRARY Version 2.3"),
            ("KiCADv6/2024/2024.kicad_sym", &own),
            ("KiCADv6/footprints.pretty/SOIC8-L.kicad_mod", &body),
            ("KiCADv6/footprints.pretty/SOIC8.kicad_mod", &body),
            ("STEP/LM358.step", "solid"),
        ],
        // SamacSys, where the footprint names a file without its folder.
        &[
            ("LIB_LM358/KiCad/LM358.kicad_sym", &own),
            ("LIB_LM358/KiCad/LM358.lib", ""),
            ("LIB_LM358/KiCad/SOIC8.kicad_mod", &samac),
            ("LIB_LM358/3D/LM358.stp", "solid"),
            ("__MACOSX/LIB_LM358/KiCad/._LM358.kicad_sym", "notes"),
        ],
        // LCSC by way of easyeda2kicad.
        &[
            ("easyeda2kicad.kicad_sym", &own),
            ("easyeda2kicad.pretty/SOIC8.kicad_mod", &easy),
            ("easyeda2kicad.3dshapes/SO8.wrl", "shape"),
            ("easyeda2kicad.3dshapes/SO8.step", "solid"),
        ],
    ];
    for (n, layout) in layouts.into_iter().enumerate() {
        let supplied = read(layout).unwrap();
        assert_eq!(supplied.symbols.len(), 1);
        let part = supplied.part(0, supplied.footprint_for(0), 0).unwrap();
        assert_eq!(&*part.symbol.id, "My_parts:LM358");
        let footprint = part.footprint.unwrap();
        assert_eq!(footprint.name, "SOIC8", "{n}");
        let models: Vec<_> = footprint.models.iter().map(|model| &*model.data).collect();
        assert_eq!(models, [b"solid"], "{n}");
        let model = &footprint.footprint.models[0];
        assert_eq!(*model.path, format!("{INSIDE}{}", footprint.models[0].name));
        // KiCad 4 gave places in inches.
        let from_file = if n < 2 { 0.0 } else { 25.4 };
        assert_eq!(model.offset, [from_file, 0.0, 0.0], "{n}");
    }
}

#[test]
fn a_model_can_be_turned() {
    let model = r#"(model "a.step" (offset (xyz 1 2 3)) (scale (xyz 1 1 1)) (rotate (xyz -90 0 0)))"#;
    let own = library(20211014, &[symbol("A", "")]);
    let supplied = read(&[
        ("a.kicad_sym", &own),
        ("a.kicad_mod", &footprint("A", model)),
        ("a.step", ""),
    ])
    .unwrap();
    let part = supplied.part(0, Some(0), 1).unwrap().footprint.unwrap();
    let model = &part.footprint.models[0];
    assert_eq!(
        (model.offset, model.rotate),
        turned([1.0, 2.0, 3.0], [-90.0, 0.0, 0.0], 1)
    );
    assert_ne!(model.offset, [1.0, 2.0, 3.0]);
}

#[test]
fn the_newest_of_each_is_taken_and_names_are_made_harmless() {
    let old = library(20211014, &[symbol("A", "old")]);
    let new = library(20231120, &[symbol("A", "new"), symbol("B/..\\C", "")]);
    let supplied = read(&[
        ("6/a.kicad_sym", &old),
        ("8/a.kicad_sym", &new),
        ("7/a.kicad_sym", &old),
    ])
    .unwrap();
    assert_eq!(supplied.symbols.len(), 2);
    assert_eq!(supplied.symbols[0].written.as_ref().unwrap().version, 20231120);
    let part = supplied.part(1, None, 0).unwrap();
    assert!(
        part.footprint.is_none() && !part.symbol.id.contains(['/', '\\']),
        "{}",
        part.symbol.id
    );
    for (name, wanted) in [
        ("..", "Part"),
        (" .hidden", "hidden"),
        ("a/b", "a_b"),
        ("C:\\x", "C__x"),
        ("\0", "_"),
    ] {
        assert_eq!(plain(name), wanted);
    }
    assert_eq!(plain(&"é".repeat(999)).chars().count(), 120);
}

#[test]
fn hostile_and_broken_zips_are_refused() {
    let refused = |bytes: Vec<u8>| Archive::new(bytes).and_then(contents::sorted).unwrap_err();
    let own = library(20211014, &[symbol("A", "")]);
    let good = || Written::packed("a.kicad_sym", own.as_bytes());
    for name in ["../a.kicad_sym", "/etc/a", "a/../../b", "..\\a", "C:\\a", "C:a", "a\0b"] {
        let bad = Written::plain(name, b"");
        assert!(refused(zip(&[good(), bad])).contains("unsafe path"), "{name}");
    }
    assert!(refused(zip(&[Written { flags: 1, ..good() }])).contains("password"));
    assert!(refused(zip(&[Written { method: 14, ..good() }])).contains("compression method"));
    assert!(refused(zip(&[Written { sum: 1, ..good() }])).contains("damaged"));
    assert!(refused(vec![]).contains("Not a zip"));
    assert!(refused(b"PK".repeat(50)).contains("Not a zip"));
    assert!(refused(zip(&[])).contains("No KiCad part"));
    assert!(refused(zip(&[Written::plain("a.lib", b"")])).contains("KiCad 5"));
    assert!(refused(zip(&[Written::plain("a.kicad_sym", b"nothing")])).contains("Couldn't read the symbol"));
    let many: Vec<_> = (0..2_001).map(|n| Written::plain(&n.to_string(), b"")).collect();
    assert!(refused(zip(&many)).contains("too large"));
    // Every end it can be cut off at, and every byte that can be wrong, gives an answer.
    let whole = zip(&[good(), Written::plain("a.step", b"solid")]);
    for n in 0..whole.len() {
        let _ = Archive::new(whole[..n].to_vec()).and_then(contents::sorted);
        for value in [0, 0xFF, whole[n] ^ 1] {
            let mut bytes = whole.clone();
            bytes[n] = value;
            let _ = Archive::new(bytes).and_then(contents::sorted);
        }
    }
}

/// A small file that unpacks to far more than it says.
#[test]
fn a_bomb_is_stopped_while_it_unpacks() {
    let zeros = vec![0; 101 << 20];
    let bomb = Written {
        size: 10,
        ..Written::packed("a.step", &zeros)
    };
    let bytes = zip(&[bomb]);
    assert!(bytes.len() < 1 << 20);
    let refused = Archive::new(bytes).and_then(contents::sorted);
    assert!(refused.unwrap_err().contains("too large"));
}
