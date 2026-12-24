use gpui::Hsla;

use crate::theme::{
    Theme,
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
