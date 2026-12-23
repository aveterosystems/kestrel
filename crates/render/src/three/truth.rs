//! Checks where parts stand against what `kicad-cli pcb export glb` makes of the same boards.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
};

use ecad_model::{Side, to_mm};
use glam::{DMat4, DQuat, DVec3};
use serde_json::Value;

use crate::three::{Library, Scene, camera::Volume};

const MODELS: &str = "/Applications/KiCad/KiCad.app/Contents/SharedSupport/3dmodels";
/// KiCad's exporter keeps every part this far off the board, BOARD_OFFSET in its step_pcb_model.cpp.
const LIFTED: f64 = 0.05;
const CLI: &str = "/Applications/KiCad/KiCad.app/Contents/MacOS/kicad-cli";

/// The box around every part with a name of its own, in millimetres with y down.
fn boxes(glb: &[u8]) -> HashMap<String, Volume> {
    let word = |at: usize| u32::from_le_bytes(glb[at..at + 4].try_into().unwrap()) as usize;
    let long = word(12);
    let json: Value = serde_json::from_slice(&glb[20..20 + long]).unwrap();
    let bin = &glb[28 + long..];
    let number = |v: &Value, or: f64| v.as_f64().unwrap_or(or);
    let place = |n: &Value| {
        let list = |k: &str, or: &[f64]| -> Vec<f64> {
            n[k].as_array()
                .map_or(or.to_vec(), |a| a.iter().map(|v| number(v, 0.0)).collect())
        };
        if n["matrix"].is_array() {
            return DMat4::from_cols_slice(&list("matrix", &[]));
        }
        DMat4::from_scale_rotation_translation(
            DVec3::from_slice(&list("scale", &[1.0; 3])),
            DQuat::from_slice(&list("rotation", &[0.0, 0.0, 0.0, 1.0])),
            DVec3::from_slice(&list("translation", &[0.0; 3])),
        )
    };
    let mut out: HashMap<String, Volume> = HashMap::new();
    let root = &json["nodes"][json["scenes"][0]["nodes"][0].as_u64().unwrap() as usize];
    let children = |n: &Value| -> Vec<usize> {
        n["children"]
            .as_array()
            .map_or(vec![], |a| a.iter().map(|v| v.as_u64().unwrap() as usize).collect())
    };
    for child in children(root) {
        let name = json["nodes"][child]["name"].as_str().unwrap_or("").to_owned();
        let mut stack = vec![(child, place(root))];
        while let Some((i, above)) = stack.pop() {
            let node = &json["nodes"][i];
            let to = above * place(node);
            stack.extend(children(node).into_iter().map(|c| (c, to)));
            let Some(mesh) = node["mesh"].as_u64() else { continue };
            for p in json["meshes"][mesh as usize]["primitives"].as_array().unwrap() {
                // Triangles only, not the lines along edges.
                if p["mode"].as_u64().unwrap_or(4) != 4 {
                    continue;
                }
                let a = &json["accessors"][p["attributes"]["POSITION"].as_u64().unwrap() as usize];
                let view = &json["bufferViews"][a["bufferView"].as_u64().unwrap() as usize];
                let from = (number(&view["byteOffset"], 0.0) + number(&a["byteOffset"], 0.0)) as usize;
                let count = a["count"].as_u64().unwrap() as usize;
                for v in bin[from..from + count * 12].as_chunks::<12>().0 {
                    let f = |i: usize| f32::from_le_bytes(v[i..i + 4].try_into().unwrap()) as f64;
                    let p = to.transform_point3(DVec3::new(f(0), f(4), f(8))) * 1000.0;
                    // There y is up, and z towards the viewer, which is down on the board.
                    out.entry(name.clone()).or_insert(Volume::EMPTY).add([p.x, p.z, p.y]);
                }
            }
        }
    }
    out
}

fn ours(board: ecad_model::Board, library: &Library) -> HashMap<String, Volume> {
    let scene = Scene::build(Arc::new(crate::Scene::build(&board)));
    let origin = scene.flat.origin;
    // KiCad counts heights from the lower side of the laminate.
    let low = scene.stack.laminate()[1];
    let mut out: HashMap<String, Volume> = HashMap::new();
    for p in &scene.placed {
        let Ok(shape) = library.read(&scene.models[p.model as usize].0) else {
            continue;
        };
        let part = &scene.flat.board.footprints[p.part as usize];
        let lift = if part.side == Side::Bottom { -LIFTED } else { LIFTED };
        let name = part.reference().to_owned();
        let all = out.entry(name).or_insert(Volume::EMPTY);
        for c in &shape.corners {
            let v = p.to.transform_point3(glam::Vec3::from(shape.place(c)).as_dvec3());
            all.add([v.x + to_mm(origin.x), v.y + to_mm(origin.y), v.z - low + lift]);
        }
    }
    out
}

fn compare(board: &Path, within: f64) -> (usize, Vec<String>) {
    let glb = board.with_extension("glb");
    let loaded = ecad_kicad::load_board(board).unwrap();
    // KiCad looks for the VRML files that its own library no longer has. Ours finds the STEP ones by itself.
    std::fs::write(
        board,
        std::fs::read_to_string(board).unwrap().replace(".wrl\"", ".step\""),
    )
    .unwrap();
    let mut run = Command::new(CLI);
    run.args(["pcb", "export", "glb", "-f", "--no-extra-pad-thickness", "-o"]);
    run.arg(&glb).arg(board);
    for old in [6, 7, 8, 9, 10] {
        run.env(format!("KICAD{old}_3DMODEL_DIR"), MODELS);
    }
    assert!(run.env("KISYS3DMOD", MODELS).output().unwrap().status.success());
    let theirs = boxes(&std::fs::read(&glb).unwrap());
    let library = Library {
        project: board.parent().unwrap().to_owned(),
        inside: loaded.models(),
        ..Default::default()
    };
    // A name that several parts share says nothing about any of them.
    let mut names: HashMap<String, usize> = HashMap::new();
    loaded
        .board
        .footprints
        .iter()
        .for_each(|f| *names.entry(f.reference().to_owned()).or_default() += 1);
    let ours = ours(loaded.board, &library);
    let (mut same, mut wrong) = (0, vec![]);
    for (name, b) in theirs.iter().filter(|(n, _)| names.get(*n) == Some(&1)) {
        let Some(a) = ours.get(name) else {
            wrong.push(format!("{name} is missing"));
            continue;
        };
        let off = (0..3)
            .map(|i| (a.min[i] - b.min[i]).abs().max((a.max[i] - b.max[i]).abs()))
            .fold(0.0, f64::max);
        if off <= within {
            same += 1;
        } else {
            wrong.push(format!("{name} is off by {off:.3} mm: {a:?} {b:?}"));
        }
    }
    wrong.extend(
        ours.keys()
            .filter(|n| names[*n] == 1 && !theirs.contains_key(*n))
            .map(|n| format!("{n} is only here")),
    );
    (same, wrong)
}

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("ecad-3d-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

#[test]
#[ignore = "needs KiCad"]
fn models_turned_scaled_moved_and_below_stand_where_kicad_puts_them() {
    let mut text = String::from(
        r#"(kicad_pcb (version 20241229) (generator "test") (general (thickness 1.6)) (paper "A4")
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (1 "F.Mask" user) (3 "B.Mask" user) (25 "Edge.Cuts" user))
        (net 0 "") (gr_rect (start 0 0) (end 100 100) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))"#,
    );
    let kinds = [
        "Connector_JST.3dshapes/JST_SH_SM04B-SRSS-TB_1x04-1MP_P1.00mm_Horizontal.step",
        "Capacitor_THT.3dshapes/C_Radial_D6.3mm_H11.0mm_P2.50mm.step",
        "Package_TO_SOT_SMD.3dshapes/SOT-23.step",
    ];
    let cases = [
        ([0.0; 3], [1.0; 3], [0.0; 3], 0),
        ([0.0; 3], [1.0; 3], [0.0; 3], 37),
        ([1.5, -2.25, 0.7], [1.0; 3], [0.0; 3], 90),
        ([0.0; 3], [1.0; 3], [30.0, 0.0, 0.0], 0),
        ([0.0; 3], [1.0; 3], [0.0, -50.0, 0.0], 15),
        ([0.5, 1.0, -0.4], [1.0; 3], [20.0, 35.0, 110.0], 215),
        ([0.0; 3], [2.0, 0.5, 1.5], [0.0; 3], 0),
        ([0.3, 0.6, 0.9], [1.4, 0.7, 2.0], [25.0, 40.0, -65.0], 300),
    ];
    for (i, (offset, scale, rotate, turn)) in cases.iter().enumerate() {
        for (k, kind) in kinds.iter().enumerate() {
            for (side, below) in [("F.Cu", 0), ("B.Cu", 1)] {
                let v = |v: &[f64; 3]| format!("(xyz {} {} {})", v[0], v[1], v[2]);
                text += &format!(
                    r#"(footprint "t:{i}{k}{below}" (layer "{side}") (at {} {} {turn})
                    (property "Reference" "U{i}{k}{below}" (at 0 0) (layer "F.SilkS"))
                    (model "{MODELS}/{kind}" (offset {}) (scale {}) (rotate {})))"#,
                    10 + 12 * i,
                    10 + 30 * k + 14 * below,
                    v(offset),
                    v(scale),
                    v(rotate),
                );
            }
        }
    }
    text.push(')');
    let folder = folder("cases");
    let board = folder.join("cases.kicad_pcb");
    std::fs::write(&board, text).unwrap();
    let (same, wrong) = compare(&board, 0.02);
    println!("{same} stand right\n{}", wrong.join("\n"));
    assert!(wrong.is_empty() && same == cases.len() * kinds.len() * 2);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
#[ignore = "needs KiCad and the corpus"]
fn parts_of_the_demo_boards_stand_where_kicad_puts_them() {
    let corpus = std::env::var_os("ECAD_CORPUS").map_or_else(
        || Path::new(&std::env::var_os("HOME").unwrap()).join(".cache/ecad-corpus"),
        PathBuf::from,
    );
    for name in [
        "stickhub/StickHub",
        "vme-wren/vme-wren",
        "royalblue54L_feather/RoyalBlue54L-Feather",
        "pic_programmer/pic_programmer",
    ] {
        let from = corpus.join("kicad/demos").join(name).with_extension("kicad_pcb");
        let folder = folder(name.split('/').next().unwrap());
        // KiCad writes beside the board, and the corpus is not ours to change.
        let copied = Command::new("cp")
            .arg("-R")
            .arg(from.parent().unwrap())
            .arg(&folder)
            .status();
        assert!(copied.unwrap().success());
        let board = folder.join(name).with_extension("kicad_pcb");
        let (same, mut wrong) = compare(&board, 0.05);
        // The exporter says it leaves this one out for want of triangles.
        wrong.retain(|w| w != "J15 is only here");
        println!(
            "{name}: {same} stand right, {} do not\n{}",
            wrong.len(),
            wrong.join("\n")
        );
        assert!(same > 20 && wrong.is_empty());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
