//! WCAG 2.x color math (sRGB relative luminance, contrast ratio, RGB blending) and adaptive
//! layered-surface palette derivation.

use super::{Ansi16, Color, Palette};

pub const WHITE: (u8, u8, u8) = (0xff, 0xff, 0xff);
pub const BLACK: (u8, u8, u8) = (0, 0, 0);

/// WCAG 2.x relative luminance, from 0 (black) to 1 (white).
pub fn relative_luminance((r, g, b): (u8, u8, u8)) -> f64 {
    fn linear(channel: u8) -> f64 {
        let c = f64::from(channel) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

/// WCAG 2.x contrast ratio, from 1 (identical) to 21 (black and white); symmetric.
pub fn contrast(a: (u8, u8, u8), b: (u8, u8, u8)) -> f64 {
    let (la, lb) = (relative_luminance(a), relative_luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Per-channel linear blend from `a` at `t = 0` to `b` at `t = 1`.
pub fn mix(a: (u8, u8, u8), b: (u8, u8, u8), t: f64) -> (u8, u8, u8) {
    let t = t.clamp(0.0, 1.0);
    let channel =
        |from: u8, to: u8| (f64::from(from) + (f64::from(to) - f64::from(from)) * t).round() as u8;
    (channel(a.0, b.0), channel(a.1, b.1), channel(a.2, b.2))
}

/// Fast O(1) perceptual quantization of 24-bit RGB into the xterm 256-color palette
/// (strictly using indices `16..=255` so user-customized ANSI `0..=15` themes never distort colors).
pub fn rgb_to_xterm256(r: u8, g: u8, b: u8) -> u8 {
    const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
    fn nearest_cube(c: u8) -> usize {
        if c < 48 {
            0
        } else if c < 115 {
            1
        } else {
            ((usize::from(c) - 35) / 40).min(5)
        }
    }
    fn redmean_dist2(a: (u8, u8, u8), b: (u8, u8, u8)) -> i64 {
        let rm = (i64::from(a.0) + i64::from(b.0)) / 2;
        let dr = i64::from(a.0) - i64::from(b.0);
        let dg = i64::from(a.1) - i64::from(b.1);
        let db = i64::from(a.2) - i64::from(b.2);
        (((512 + rm) * dr * dr) >> 8) + 4 * dg * dg + (((767 - rm) * db * db) >> 8)
    }

    let cr = nearest_cube(r);
    let cg = nearest_cube(g);
    let cb = nearest_cube(b);
    let cube_idx = (16 + 36 * cr + 6 * cg + cb) as u8;
    let cube_rgb = (LEVELS[cr], LEVELS[cg], LEVELS[cb]);

    let luma = (299 * u32::from(r) + 587 * u32::from(g) + 114 * u32::from(b) + 500) / 1000;
    let gray_step = if luma < 8 {
        0u8
    } else if luma >= 238 {
        23u8
    } else {
        ((luma - 8 + 5) / 10).min(23) as u8
    };
    let gray_idx = 232 + gray_step;
    let gray_v = 8 + gray_step * 10;
    let gray_rgb = (gray_v, gray_v, gray_v);

    if redmean_dist2((r, g, b), gray_rgb) < redmean_dist2((r, g, b), cube_rgb) {
        gray_idx
    } else {
        cube_idx
    }
}

/// Convert an xterm 256-color index (`0..=255`) into its standard reference RGB value.
pub fn xterm256_to_rgb(idx: u8) -> (u8, u8, u8) {
    const ANSI16_RGB: [(u8, u8, u8); 16] = [
        (0, 0, 0),
        (128, 0, 0),
        (0, 128, 0),
        (128, 128, 0),
        (0, 0, 128),
        (128, 0, 128),
        (0, 128, 128),
        (192, 192, 192),
        (128, 128, 128),
        (255, 0, 0),
        (0, 255, 0),
        (255, 255, 0),
        (0, 0, 255),
        (255, 0, 255),
        (0, 255, 255),
        (255, 255, 255),
    ];
    const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
    match idx {
        0..=15 => ANSI16_RGB[usize::from(idx)],
        16..=231 => {
            let n = usize::from(idx - 16);
            (LEVELS[n / 36], LEVELS[(n / 6) % 6], LEVELS[n % 6])
        }
        232..=255 => {
            let v = 8 + (idx - 232) * 10;
            (v, v, v)
        }
    }
}

/// Quantize a 24-bit RGB color to the closest standard 16-color ANSI palette entry.
pub fn rgb_to_ansi16(r: u8, g: u8, b: u8) -> Ansi16 {
    let mut best = Ansi16::White;
    let mut best_d = i64::MAX;
    for (idx, ansi) in Ansi16::ALL.into_iter().enumerate() {
        let (pr, pg, pb) = xterm256_to_rgb(idx as u8);
        let rm = (i64::from(r) + i64::from(pr)) / 2;
        let dr = i64::from(r) - i64::from(pr);
        let dg = i64::from(g) - i64::from(pg);
        let db = i64::from(b) - i64::from(pb);
        let d = (((512 + rm) * dr * dr) >> 8) + 4 * dg * dg + (((767 - rm) * db * db) >> 8);
        if d < best_d {
            best_d = d;
            best = ansi;
        }
    }
    best
}

/// A background is light when black text contrasts with it more than white text.
pub fn is_light(bg: (u8, u8, u8)) -> bool {
    contrast(bg, BLACK) > contrast(bg, WHITE)
}

/// Derive a layered-surface palette rooted in the user's real terminal background while ensuring
/// WCAG contrast across every surface layer.
pub fn adaptive(background: (u8, u8, u8)) -> Palette {
    let light = is_light(background);
    let endpoint = if light { BLACK } else { WHITE };
    let scale = ((contrast(background, endpoint) - 4.6) / 3.4).clamp(0.0, 1.0);

    let (sidebar, surface, surface_alt, elevated) = if light {
        (
            mix(background, endpoint, 0.035 * scale),
            mix(background, WHITE, 0.72),
            mix(background, endpoint, 0.075 * scale),
            WHITE,
        )
    } else {
        (
            mix(background, endpoint, 0.032 * scale),
            mix(background, endpoint, 0.058 * scale),
            mix(background, endpoint, 0.095 * scale),
            mix(background, endpoint, 0.080 * scale),
        )
    };

    let bases = if light {
        [
            (0x0d, 0x94, 0x88), // accent (teal)
            (0x02, 0x84, 0xc7), // accent2 (sky)
            (0x02, 0x84, 0xc7), // info
            (0x16, 0xa3, 0x4a), // success
            (0xb4, 0x53, 0x09), // warning
            (0xdc, 0x26, 0x26), // danger
        ]
    } else {
        [
            (0x5e, 0xea, 0xd4), // accent (mint teal)
            (0x7d, 0xd3, 0xfc), // accent2 (sky)
            (0x7d, 0xd3, 0xfc), // info
            (0x4a, 0xde, 0x80), // success
            (0xfb, 0xbf, 0x24), // warning
            (0xfb, 0x71, 0x85), // danger
        ]
    };

    let selection = mix(surface, bases[0], if light { 0.14 } else { 0.16 } * scale);
    let surfaces = [
        background,
        sidebar,
        surface,
        surface_alt,
        elevated,
        selection,
    ];
    let worst = |color| {
        surfaces
            .iter()
            .map(|s| contrast(color, *s))
            .fold(f64::INFINITY, f64::min)
    };
    let ceiling = worst(endpoint);
    let adjusted = |base, goal: f64| {
        let goal = goal.min(ceiling);
        if worst(base) >= goal {
            return base;
        }
        let (mut low, mut high) = (0.0, 1.0);
        for _ in 0..14 {
            let middle = (low + high) / 2.0;
            if worst(mix(base, endpoint, middle)) >= goal {
                high = middle;
            } else {
                low = middle;
            }
        }
        mix(base, endpoint, high)
    };

    let rgb = |(r, g, b)| Color::Rgb(r, g, b);
    let [accent, accent2, info, success, warning, danger] = bases.map(|b| adjusted(b, 4.5));
    let text1 = adjusted(background, 12.0);
    let text2 = adjusted(background, 6.5);
    let text3 = adjusted(background, 4.0);
    let on_accent = if contrast(accent, BLACK) > contrast(accent, WHITE) {
        BLACK
    } else {
        WHITE
    };

    Palette {
        canvas: rgb(background),
        sidebar: rgb(sidebar),
        surface: rgb(surface),
        surface_alt: rgb(surface_alt),
        elevated: rgb(elevated),
        selection: rgb(selection),
        border: rgb(mix(background, endpoint, if light { 0.18 } else { 0.16 })),
        border_focus: rgb(accent),
        rule: rgb(mix(background, endpoint, if light { 0.11 } else { 0.10 })),
        shadow: rgb(mix(background, BLACK, if light { 0.12 } else { 0.50 })),
        text1: rgb(text1),
        text2: rgb(text2),
        text3: rgb(text3),
        accent: rgb(accent),
        accent2: rgb(accent2),
        on_accent: rgb(on_accent),
        info: rgb(info),
        success: rgb(success),
        warning: rgb(warning),
        danger: rgb(danger),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn black_and_white_contrast_is_twenty_one() {
        assert!((contrast(BLACK, WHITE) - 21.0).abs() < 1e-9);
        assert!((contrast(WHITE, BLACK) - 21.0).abs() < 1e-9);
        assert!(!is_light((0x0d, 0x11, 0x17)));
        assert!(is_light((0xf8, 0xfa, 0xfc)));
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(100))]

        #[test]
        fn adaptive_palette_maintains_readable_contrast_for_any_terminal_background(
            r in 0u8..=255,
            g in 0u8..=255,
            b in 0u8..=255,
        ) {
            let bg = (r, g, b);
            let palette = adaptive(bg);
            let surfaces = [
                palette.canvas.rgb().unwrap(),
                palette.sidebar.rgb().unwrap(),
                palette.surface.rgb().unwrap(),
                palette.surface_alt.rgb().unwrap(),
                palette.elevated.rgb().unwrap(),
                palette.selection.rgb().unwrap(),
            ];
            let endpoint = if is_light(bg) { BLACK } else { WHITE };
            let ceiling = surfaces
                .iter()
                .map(|s| contrast(endpoint, *s))
                .fold(f64::INFINITY, f64::min);

            let text1 = palette.text1.rgb().unwrap();
            let text2 = palette.text2.rgb().unwrap();
            let accent = palette.accent.rgb().unwrap();

            let min_text1 = surfaces.iter().map(|s| contrast(text1, *s)).fold(f64::INFINITY, f64::min);
            let min_text2 = surfaces.iter().map(|s| contrast(text2, *s)).fold(f64::INFINITY, f64::min);
            let min_accent = surfaces.iter().map(|s| contrast(accent, *s)).fold(f64::INFINITY, f64::min);

            prop_assert!(min_text1 + 0.05 >= ceiling.min(12.0), "text1 {min_text1} < {}", ceiling.min(12.0));
            prop_assert!(min_text2 + 0.05 >= ceiling.min(6.5), "text2 {min_text2} < {}", ceiling.min(6.5));
            prop_assert!(min_accent + 0.05 >= ceiling.min(4.5), "accent {min_accent} < {}", ceiling.min(4.5));
        }

        #[test]
        fn xterm256_quantizer_only_uses_fixed_cube_and_grayscale_indices(
            r in 0u8..=255,
            g in 0u8..=255,
            b in 0u8..=255,
        ) {
            let idx = rgb_to_xterm256(r, g, b);
            prop_assert!(idx >= 16, "must never map to remappable ANSI 0..=15: {idx}");
        }
    }

    #[test]
    fn xterm256_quantized_builtin_themes_preserve_wcag_contrast() {
        use crate::theme::{Role, StyleSelection, builtin, resolve};
        for def in builtin::all() {
            if !def.paint_bg {
                continue;
            }
            let theme = resolve(
                &def,
                StyleSelection::Auto,
                &crate::theme::Background::Disabled,
                false,
            );
            let q = |role: Role| {
                let (r, g, b) = theme.palette.get(role).rgb().unwrap();
                xterm256_to_rgb(rgb_to_xterm256(r, g, b))
            };
            let surfaces = [
                q(Role::Canvas),
                q(Role::Sidebar),
                q(Role::Surface),
                q(Role::SurfaceAlt),
                q(Role::Elevated),
            ];
            let t1 = q(Role::Text1);
            let t2 = q(Role::Text2);
            let accent = q(Role::Accent);
            let on_accent = q(Role::OnAccent);
            for s in surfaces {
                assert!(contrast(t1, s) >= 7.0, "{} text1 contrast low", theme.id);
                assert!(contrast(t2, s) >= 4.5, "{} text2 contrast low", theme.id);
                assert!(
                    contrast(accent, s) >= 4.5,
                    "{} accent contrast low",
                    theme.id
                );
            }
            assert!(
                contrast(on_accent, accent) >= 4.5,
                "{} on_accent contrast low",
                theme.id
            );
        }
        assert_eq!(rgb_to_ansi16(0, 0, 0), Ansi16::Black);
        assert_eq!(rgb_to_ansi16(255, 255, 255), Ansi16::BrightWhite);
        assert_eq!(rgb_to_ansi16(255, 0, 0), Ansi16::BrightRed);
    }
}
