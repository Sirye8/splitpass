//! Every colour of the window, made from one accent.
use crate::{
    config::{Look, Settings},
    gfx::Rgba,
};
use windows::Win32::{Foundation::ERROR_SUCCESS, System::Registry::*};
use windows::core::{PCWSTR, w};

#[derive(Clone, Copy, PartialEq)]
pub struct Theme {
    pub dark: bool,
    pub bg: Rgba,
    /// Title bar, navigation and cards.
    pub card: Rgba,
    pub raised: Rgba,
    pub text: Rgba,
    pub text2: Rgba,
    pub line: Rgba,
    pub edge: Rgba,
    pub accent: Rgba,
    pub on_accent: Rgba,
    /// A calm version of the accent, for things that are ready but not on.
    pub soft: Rgba,
    pub on_soft: Rgba,
    pub quiet: Rgba,
    pub on_quiet: Rgba,
    pub bad: Rgba,
    pub on_bad: Rgba,
    pub bad_soft: Rgba,
    pub on_bad_soft: Rgba,
    pub good: Rgba,
}

fn reg(path: PCWSTR, name: PCWSTR) -> Option<u32> {
    let (mut v, mut n) = (0u32, 4u32);
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            path,
            name,
            RRF_RT_REG_DWORD,
            None,
            Some(&mut v as *mut _ as _),
            Some(&mut n),
        )
    };
    (r == ERROR_SUCCESS).then_some(v)
}
fn windows_is_light() -> bool {
    reg(
        w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
        w!("AppsUseLightTheme"),
    )
    .unwrap_or(1)
        != 0
}
pub fn windows_accent() -> u32 {
    // Stored as AABBGGRR.
    let v = reg(w!("Software\\Microsoft\\Windows\\DWM"), w!("AccentColor")).unwrap_or(0xFFDB6C3F);
    ((v & 0xFF) << 16) | (v & 0xFF00) | ((v >> 16) & 0xFF)
}

pub const ACCENTS: &[(u32, &str)] = &[
    (0x3F6CDB, "Blue"),
    (0x00897B, "Teal"),
    (0x388E3C, "Green"),
    (0xFFA000, "Amber"),
    (0xEF6C00, "Orange"),
    (0xD32F2F, "Red"),
    (0xD81B60, "Pink"),
    (0x7E57C2, "Purple"),
];

/// A colour as the eye orders them (Oklab): hue in radians and strength.
struct Hue {
    angle: f32,
    strength: f32,
}
impl Hue {
    fn of(c: Rgba) -> Hue {
        let f = |c: f32| {
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        let (r, g, b) = (f(c.0), f(c.1), f(c.2));
        let l = (0.41222146 * r + 0.53633255 * g + 0.051445995 * b).cbrt();
        let m = (0.2119035 * r + 0.6806995 * g + 0.10739696 * b).cbrt();
        let s = (0.08830246 * r + 0.28171884 * g + 0.6299787 * b).cbrt();
        let a = 1.9779985 * l - 2.4285922 * m + 0.4505937 * s;
        let b = 0.025904037 * l + 0.78277177 * m - 0.80867577 * s;
        Hue {
            angle: b.atan2(a),
            strength: a.hypot(b),
        }
    }
    /// This hue at a lightness of 0 to 100, as strong as the screen can show, up to `most`.
    fn tone(&self, tone: f32, most: f32) -> Rgba {
        let y = if tone > 8.0 {
            ((tone + 16.0) / 116.0).powi(3)
        } else {
            tone / 903.3
        };
        let light = y.cbrt();
        let at = |c: f32| {
            let (a, b) = (c * self.angle.cos(), c * self.angle.sin());
            let l = (light + 0.39633778 * a + 0.21580376 * b).powi(3);
            let m = (light - 0.105561346 * a - 0.06385417 * b).powi(3);
            let s = (light - 0.08948418 * a - 1.2914855 * b).powi(3);
            [
                4.0767417 * l - 3.3077116 * m + 0.23096994 * s,
                -1.268438 * l + 2.6097574 * m - 0.34131938 * s,
                -0.0041960863 * l - 0.7034186 * m + 1.7076147 * s,
            ]
        };
        let shows = |c: f32| at(c).iter().all(|v| (-0.0005..=1.0005).contains(v));
        let (mut lo, mut hi) = (0.0, self.strength.min(most));
        if shows(hi) {
            lo = hi;
        } else {
            for _ in 0..12 {
                let mid = (lo + hi) / 2.0;
                if shows(mid) { lo = mid } else { hi = mid }
            }
        }
        let f = |c: f32| {
            let c = c.clamp(0.0, 1.0);
            if c <= 0.0031308 {
                c * 12.92
            } else {
                1.055 * c.powf(1.0 / 2.4) - 0.055
            }
        };
        let [r, g, b] = at(lo).map(f);
        Rgba(r, g, b, 1.0)
    }
}

impl Theme {
    pub fn of(s: &Settings) -> Theme {
        let dark = match s.look {
            Look::Dark => true,
            Look::Light => false,
            Look::System => !windows_is_light(),
        };
        Theme::new(s.accent.unwrap_or_else(windows_accent), dark, s.pure_black)
    }
    pub fn new(accent: u32, dark: bool, black: bool) -> Theme {
        let (h, red, green) = (
            Hue::of(Rgba::hex(accent)),
            Hue::of(Rgba::hex(0xBA1A1A)),
            Hue::of(Rgba::hex(0x2E7D32)),
        );
        // Strong enough to be the accent, a hint in containers, barely there in backgrounds.
        let (a, soft, grey) = (
            |t| h.tone(t, 0.17),
            |t| h.tone(t, 0.045),
            |t| h.tone(t, 0.012),
        );
        let layer = |k| Rgba::hex(0).mix(a(80.0), k);
        if dark {
            Theme {
                dark,
                bg: if black { Rgba::hex(0) } else { grey(6.0) },
                card: if black { layer(0.08) } else { grey(12.0) },
                raised: if black { layer(0.13) } else { grey(20.0) },
                text: grey(90.0),
                text2: grey(78.0),
                line: grey(30.0),
                edge: grey(58.0),
                accent: a(80.0),
                on_accent: a(20.0),
                soft: a(30.0),
                on_soft: a(90.0),
                quiet: soft(30.0),
                on_quiet: soft(90.0),
                bad: red.tone(80.0, 0.12),
                on_bad: red.tone(20.0, 0.2),
                bad_soft: red.tone(24.0, 0.08),
                on_bad_soft: red.tone(90.0, 0.05),
                good: green.tone(80.0, 0.13),
            }
        } else {
            Theme {
                dark,
                bg: grey(98.0),
                card: grey(94.0),
                raised: grey(90.0),
                text: grey(10.0),
                text2: grey(32.0),
                line: grey(82.0),
                edge: grey(50.0),
                accent: a(40.0),
                on_accent: a(100.0),
                soft: a(88.0),
                on_soft: a(20.0),
                quiet: soft(89.0),
                on_quiet: soft(15.0),
                bad: red.tone(40.0, 0.2),
                on_bad: red.tone(100.0, 0.0),
                bad_soft: red.tone(92.0, 0.05),
                on_bad_soft: red.tone(15.0, 0.12),
                good: green.tone(38.0, 0.13),
            }
        }
    }
}

/// Hue, strength and brightness, each 0 to 1, for the colour picker.
pub fn from_hsv(h: f32, s: f32, v: f32) -> Rgba {
    let f = |n: f32| {
        let k = (n + h * 6.0) % 6.0;
        v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)
    };
    Rgba(f(5.0), f(3.0), f(1.0), 1.0)
}
pub fn to_hsv(c: Rgba) -> (f32, f32, f32) {
    let (max, min) = (c.0.max(c.1).max(c.2), c.0.min(c.1).min(c.2));
    let d = max - min;
    let h = if d == 0.0 {
        0.0
    } else if max == c.0 {
        ((c.1 - c.2) / d).rem_euclid(6.0)
    } else if max == c.1 {
        (c.2 - c.0) / d + 2.0
    } else {
        (c.0 - c.1) / d + 4.0
    };
    (h / 6.0, if max == 0.0 { 0.0 } else { d / max }, max)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_accent_stays_readable() {
        for hex in ACCENTS
            .iter()
            .map(|a| a.0)
            .chain([0x000000, 0xFFFFFF, 0x808080, 0xFFFF00, 0x0000FF, 0x00FF00])
        {
            for (dark, black) in [(false, false), (true, false), (true, true)] {
                let t = Theme::new(hex, dark, black);
                for (name, fg, bg) in [
                    ("text", t.text, t.raised),
                    ("text2", t.text2, t.card),
                    ("accent", t.accent, t.card),
                    ("on accent", t.on_accent, t.accent),
                    ("on soft", t.on_soft, t.soft),
                    ("on quiet", t.on_quiet, t.quiet),
                    ("bad", t.bad, t.card),
                    ("on bad", t.on_bad, t.bad),
                    ("on bad soft", t.on_bad_soft, t.bad_soft),
                    ("good", t.good, t.bg),
                ] {
                    let c = fg.contrast(bg);
                    assert!(
                        c >= 4.5,
                        "{name} on {hex:06X}, dark {dark}, black {black}: {c}"
                    );
                }
                assert!(t.edge.contrast(t.bg) >= 3.0, "edge on {hex:06X}");
            }
        }
        assert_eq!(Theme::new(0x3F6CDB, true, true).bg.to_hex(), 0);
    }
    #[test]
    fn picker_colours_round_trip() {
        for hex in [
            0x3F6CDB, 0x00897B, 0xFFA000, 0xD81B60, 0x000000, 0xFFFFFF, 0x808080, 0xFF00FF,
        ] {
            let (h, s, v) = to_hsv(Rgba::hex(hex));
            assert_eq!(from_hsv(h, s, v).to_hex(), hex, "{hex:06X}");
        }
    }
}
