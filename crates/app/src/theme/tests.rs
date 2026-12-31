use gpui::Hsla;

use crate::theme::{
    BoardColour, Theme,
    hsv::{Hsv, read_hex},
    looks::{Looks, Mode, SCHEMES, scheme},
    oklch::{oklch, to_hex, to_oklch},
};

#[test]
fn oklch_matches_the_css_figures() {
    // CSS Color 4 gives oklch(0.627955 0.257683 29.2339) for red.
    assert_eq!(to_hex(oklch(0.627955, 0.257683, 29.2339)), 0xff0000);
    // Chrome paints oklch(.192 .008 262), the panel colour, as this.
    let p = to_hex(oklch(0.192, 0.008, 262.));
    for (shift, want) in [(16, 0x12), (8, 0x14), (0, 0x17)] {
        assert!((p >> shift & 0xff).abs_diff(want) <= 1, "{p:06x}");
    }
    for c in [0xf0b93a, 0x3f86f2, 0x155a91] {
        let (l, k, h) = to_oklch(c);
        assert_eq!(to_hex(oklch(l, k, h)), c);
    }
}

#[test]
fn body_text_can_be_read_in_every_scheme() {
    let lum = |c: Hsla| {
        let v = to_hex(c);
        let lin = |v: u32| (v as f32 / 255.).powf(2.2);
        0.2126 * lin(v >> 16 & 255) + 0.7152 * lin(v >> 8 & 255) + 0.0722 * lin(v & 255)
    };
    for (name, scheme) in SCHEMES {
        for mode in [Mode::Dark, Mode::Light] {
            let t = Theme::new(&Looks {
                mode,
                own: Some(scheme),
                ..Default::default()
            });
            for ink in [t.ink, t.ink2, t.ink3, t.link] {
                let (a, b) = (lum(ink) + 0.05, lum(t.panel) + 0.05);
                assert!(a.max(b) / a.min(b) > 4.5, "{name} {mode:?} {:06x}", to_hex(ink));
            }
        }
    }
}

#[test]
fn odd_saved_looks_are_put_right() {
    let l = Looks::read(&serde_json::json!({
        "mode": "sepia", "own": {"hue": 9000, "chroma": -4, "accent": 0xffffffffu32}, "light_layers": {"1": 255}
    }));
    assert_eq!(l.mode, Mode::Dark);
    assert_eq!(l.own, Some(scheme(360., 0., 0xffffff)));
    assert_eq!(l.light_layers[&1], 255);
}

#[test]
fn colours_of_an_earlier_or_a_later_version_are_kept() {
    // As it was saved before anything but copper had a colour.
    let l = Looks::read(&serde_json::json!({"mode": "dark", "dark_layers": {"0": 1, "3": 2}}));
    assert_eq!((l.layer(0, 4), l.layer(3, 4)), (1, 2));
    assert_eq!(l.ready_place(), 0);
    assert!(l.has_own_colours() && l.own_board().is_empty());
    // One from a later version costs only itself.
    let l = Looks::read(&serde_json::json!({
        "dark_board": {"silkscreen": 0xabcdef, "glitter": 5, "vias": "red", "board": 0xff123456u32},
        "dark_ready": "Neon"
    }));
    let own: Vec<_> = l.own_board().iter().map(|(what, colour)| (*what, *colour)).collect();
    assert_eq!(
        own,
        [(BoardColour::Silkscreen, 0xabcdef), (BoardColour::Board, 0x123456)]
    );
    assert_eq!(l.ready_place(), 0);
}

#[test]
fn other_ready_made_colours_keep_those_of_the_user_until_they_are_reset() {
    let mut l = Looks::default();
    let standard = l.layer(1, 4);
    l.start_from(1);
    let calm = l.layer(1, 4);
    assert_ne!(standard, calm);
    l.my_layers().insert(1, 0x123456);
    l.my_board().insert(BoardColour::Vias, 0xffffff);
    l.start_from(0);
    assert_eq!(l.layer(1, 4), 0x123456);
    l.start_from(1);
    l.reset_colours();
    assert_eq!(l.layer(1, 4), calm, "back to the chosen ones");
    assert!(!l.has_own_colours());
    // Light has its own.
    l.mode = Mode::Light;
    assert_eq!(l.ready_place(), 0);
    l.start_from(2);
    assert_eq!(l.ready(), ecad_render::Ready::DarkBoard);
}

#[test]
fn a_picker_finds_every_colour_again() {
    // The six corners by definition, and CSS Color 4: hsl(39 85.7% 58.4%) is about #f0b93a.
    for (sixth, colour) in [0xff0000, 0xffff00, 0x00ff00, 0x00ffff, 0x0000ff, 0xff00ff]
        .into_iter()
        .enumerate()
    {
        let at = Hsv::of(colour);
        assert!((at.hue * 6. - sixth as f32).abs() < 1e-5, "{colour:06x}");
        assert_eq!((at.strength, at.brightness), (1., 1.));
    }
    for colour in (0..0x1000000).step_by(4099).chain([0, 0xffffff, 0x808080, 0xf0b93a]) {
        assert_eq!(Hsv::of(colour).colour(), colour, "{colour:06x}");
    }
}

#[test]
fn a_picker_keeps_the_hue_through_grey_and_black() {
    let mut at = Hsv::of(0x3f86f2);
    let blue = at;
    at.follow(0x808080);
    assert_eq!((at.hue, at.strength), (blue.hue, 0.));
    at.follow(0x3f86f2);
    at.follow(0x000000);
    assert_eq!((at.hue, at.strength, at.brightness), (blue.hue, blue.strength, 0.));
}

#[test]
fn hex_codes_are_read_as_people_write_them() {
    for (words, colour) in [
        ("#f0b93a", 0xf0b93a),
        (" F0B93A ", 0xf0b93a),
        ("#1c9", 0x11cc99),
        ("000000", 0),
    ] {
        assert_eq!(read_hex(words), Some(colour), "{words}");
    }
    for words in [
        "", "#", "#12", "#12345", "#1234567", "+12345", "red", "##f0b93a", "#f0b93é",
    ] {
        assert_eq!(read_hex(words), None, "{words}");
    }
}
