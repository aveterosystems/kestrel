use std::sync::Arc;

use ecad_model::*;

use super::{COVERS, Finish, Sheet, Stack, colours::named, cover_colour, print_on};
use crate::colour::rgb;

fn board(copper: usize) -> Board {
    let layer = |(i, side)| Layer {
        name: format!("L{i}").into(),
        title: None,
        kind: LayerKind::Copper(CopperUse::Signal),
        side,
    };
    let sides = (0..copper).map(|i| {
        let side = if i == 0 {
            Side::Top
        } else if i + 1 == copper {
            Side::Bottom
        } else {
            Side::Inner
        };
        (i, side)
    });
    Board {
        thickness: MM * 8 / 5,
        layers: Arc::new(sides.map(layer).collect()),
        ..Default::default()
    }
}

#[test]
fn a_board_without_a_stack_is_as_thick_as_it_says() {
    for n in [1, 2, 4, 6, 7, 32] {
        let s = Stack::new(&board(n));
        assert!((s.thickness() - 1.6).abs() < 1e-9, "{n}");
        assert_eq!(s.copper.len(), n);
        let [top, bottom] = s.laminate();
        if n > 1 {
            assert!((top + bottom).abs() < 1e-9);
            assert!((s.copper_at(0)[1] - top).abs() < 1e-9 && (s.copper_at(n - 1)[0] - bottom).abs() < 1e-9);
        }
        assert!(s.slabs.windows(2).all(|w| w[0].bottom == w[1].top));
    }
    assert_eq!(Stack::new(&board(4)).slabs[4].sheet, Sheet::Core);
}

#[test]
fn a_stack_from_the_file_is_kept() {
    let mut b = board(2);
    let of = |name: &str, kind, thickness, colour: Option<&str>| StackLayer {
        name: name.into(),
        kind,
        thickness,
        material: None,
        colour: colour.map(Into::into),
        permittivity: None,
        loss_tangent: None,
        roughness: Default::default(),
        spec_frequency: None,
        dielectric_model: Default::default(),
    };
    b.stackup = Arc::new(vec![
        of("L0", StackKind::Copper(LayerId(0)), 70_000, None),
        of("d", StackKind::Core, 700_000, None),
        of("e", StackKind::Prepreg, 100_000, None),
        of("L1", StackKind::Copper(LayerId(1)), 35_000, None),
    ]);
    b.finish = Some("Lead free HASL".into());
    let s = Stack::new(&b);
    assert!((s.copper_at(0)[0] - 0.47).abs() < 1e-12 && (s.copper_at(0)[1] - 0.4).abs() < 1e-12);
    assert!((s.copper_at(1)[1] + 0.435).abs() < 1e-12);
    assert_eq!(s.finish, Finish::Tin);
    // Without its second copper layer the stack is of no use.
    b.stackup = Arc::new(b.stackup[..3].to_vec());
    assert!((Stack::new(&b).thickness() - 1.6).abs() < 1e-9);
}

#[test]
fn colours_by_name_and_number() {
    assert_eq!(named("Blue"), Some(rgb(0x0d3f8f)));
    assert_eq!(named("#336699FF"), Some(rgb(0x336699)));
    assert_eq!(named("Not specified"), None);
    assert_eq!(named("#é6699"), None);
}

#[test]
fn printing_that_nobody_chose_can_be_read_on_the_mask() {
    let layers = [("F.Mask", LayerKind::Mask), ("F.SilkS", LayerKind::Silk)];
    let made = |mask: Option<&str>, print: Option<&str>| {
        let mut b = board(2);
        let sheets = layers.iter().zip([mask, print]).map(|((name, _), colour)| StackLayer {
            name: (*name).into(),
            kind: StackKind::Finish,
            thickness: 0,
            material: None,
            colour: colour.map(Into::into),
            permittivity: None,
            loss_tangent: None,
            spec_frequency: None,
            dielectric_model: DielectricModel::Constant,
            roughness: Default::default(),
        });
        b.stackup = Arc::new(sheets.collect());
        Arc::make_mut(&mut b.layers).extend(layers.iter().map(|(name, kind)| Layer {
            name: (*name).into(),
            title: None,
            kind: *kind,
            side: Side::Top,
        }));
        cover_colour(&b, LayerKind::Silk, Side::Top)
    };
    let [white, black] = [print_on(rgb(0)), print_on(rgb(0xffffff))];
    assert!(white[0] > 0.9 && black[0] < 0.2);
    for (name, _) in COVERS {
        let expected = if name == "White" { black } else { white };
        assert_eq!(made(Some(name), None), expected, "{name}");
    }
    assert_eq!(made(None, None), white);
    // What the file says counts.
    assert_eq!(made(Some("White"), Some("White")), rgb(0xe9ebea));
    assert_eq!(made(Some("Green"), Some("#ffe838ff")), rgb(0xffe838));
}
