//! A small immediate-mode control kit: every frame describes the window, `Mem` keeps what must last.
use crate::{gfx::*, theme::Theme};
use std::{collections::HashMap, time::Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// Segoe Fluent Icons code points.
pub mod glyph {
    pub const CLOSE: char = '\u{E711}';
    pub const MINIMIZE: char = '\u{E921}';
    pub const POWER: char = '\u{E7E8}';
    pub const CHECK: char = '\u{E73E}';
    pub const MORE: char = '\u{E712}';
    pub const AGAIN: char = '\u{E72C}';
    pub const APPS: char = '\u{E71D}';
    pub const GEAR: char = '\u{E713}';
    pub const PC: char = '\u{E7F8}';
    pub const SCREEN: char = '\u{E7F4}';
    pub const SUN: char = '\u{E706}';
    pub const MOON: char = '\u{E708}';
    pub const WARN: char = '\u{E7BA}';
    pub const INFO: char = '\u{E946}';
    pub const PULSE: char = '\u{E9D9}';
    pub const GAME: char = '\u{E7FC}';
    pub const GLOBE: char = '\u{E774}';
    pub const ADD: char = '\u{E710}';
    pub const COPY: char = '\u{E8C8}';
    pub const DOWN: char = '\u{E70D}';
    pub const DROPPER: char = '\u{EF3C}';
    pub const NEXT: char = '\u{E76C}';
}

#[derive(Default)]
pub struct Input {
    pub x: f32,
    pub y: f32,
    pub inside: bool,
    pub pressed: bool,
    pub released: bool,
    pub wheel: f32,
    /// Key, ctrl held, shift held.
    pub keys: Vec<(u16, bool, bool)>,
    pub chars: String,
    /// First half of an emoji, which Windows sends in two messages.
    pub half: u32,
    /// Enter was pressed in a text field.
    pub entered: bool,
}
impl Input {
    pub fn end_frame(&mut self) {
        (self.pressed, self.released, self.wheel, self.entered) = (false, false, 0.0, false);
        self.keys.clear();
        self.chars.clear();
    }
    pub fn take(&mut self, k: VIRTUAL_KEY) -> bool {
        match self.keys.iter().position(|x| x.0 == k.0) {
            Some(i) => {
                self.keys.remove(i);
                true
            }
            None => false,
        }
    }
}

struct Menu {
    id: u64,
    at: R,
    items: Vec<String>,
    sel: usize,
    hover: usize,
    /// First visible row, when there are too many to show.
    top: f32,
}

#[derive(Default)]
struct Edit {
    id: u64,
    caret: usize,
    all: bool,
}

#[derive(Default)]
pub struct Mem {
    anim: HashMap<u64, f32>,
    heights: HashMap<u64, f32>,
    active: u64,
    pub focus: u64,
    pub keyboard: bool,
    order: Vec<u64>,
    menu: Option<Menu>,
    picked: Option<(u64, usize)>,
    edit: Edit,
    scrolls: HashMap<u64, f32>,
    /// The keyboard just moved to this control; scroll to it.
    seek: u64,
    /// Seconds since the window opened, for things that keep moving.
    pub now: f32,
    /// Something is still moving; draw another frame.
    pub busy: bool,
    last: Option<Instant>,
    dt: f32,
    /// Control the mouse rests on, and since when.
    rest: Option<(u64, Instant)>,
    tip: Option<(String, R)>,
    /// Draw again after this many milliseconds, even if nothing moves.
    pub wake: Option<u32>,
}

impl Mem {
    /// Ease a value towards `to`. Keeps the window redrawing until it settles.
    pub fn ease(&mut self, id: u64, to: f32, ms: f32) -> f32 {
        let v = self.anim.entry(id).or_insert(to);
        *v += (to - *v) * (1.0 - (-self.dt * 3500.0 / ms.max(1.0)).exp());
        if (to - *v).abs() < 0.004 * to.abs().max(1.0) {
            *v = to
        } else {
            self.busy = true
        }
        *v
    }
    pub fn start(&mut self, id: u64, from: f32) {
        self.anim.insert(id, from);
    }
    pub fn menu_open(&self) -> bool {
        self.menu.is_some()
    }
    pub fn leave(&mut self) {
        (self.focus, self.edit.id, self.menu) = (0, 0, None);
    }
    /// Escape should close the menu or leave the field before it closes the window.
    pub fn wants_escape(&self) -> bool {
        self.menu.is_some() || self.edit.id != 0
    }
}

pub fn hash(s: &str) -> u64 {
    s.bytes().fold(0xcbf29ce484222325, |h, b| {
        (h ^ b as u64).wrapping_mul(0x100000001b3)
    }) | 1
}
// Separate animation channels for one control.
const HOVER: u64 = 0xA1 << 40;
const DOWN: u64 = 0xA2 << 40;
const ON: u64 = 0xA3 << 40;
const OPEN: u64 = 0xA4 << 40;
const EASE: f32 = 130.0;

#[derive(Clone, Copy, Default)]
pub struct Resp {
    pub hover: bool,
    pub down: bool,
    pub clicked: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Filled,
    Soft,
    Outline,
    /// Only its label.
    Text,
}

pub struct Ui<'a> {
    pub s: &'a Surface,
    pub t: &'a Theme,
    pub m: &'a mut Mem,
    pub i: &'a mut Input,
    /// Where the mouse counts; narrowed inside scroll areas.
    pub live: R,
    /// Something lies on top, so nothing underneath reacts.
    pub blocked: bool,
    /// The scroll area being drawn.
    view: R,
    scroller: u64,
}

impl<'a> Ui<'a> {
    pub fn new(s: &'a Surface, t: &'a Theme, m: &'a mut Mem, i: &'a mut Input) -> Ui<'a> {
        let now = Instant::now();
        // After an idle pause, don't let the first step jump to the end.
        m.dt = m.last.map_or(0.016, |l| (now - l).as_secs_f32()).min(0.034);
        m.last = Some(now);
        m.now += m.dt;
        (m.busy, m.wake, m.tip) = (false, None, None);
        let order = std::mem::take(&mut m.order);
        if i.pressed {
            m.keyboard = false;
        }
        if m.menu.is_none()
            && !order.is_empty()
            && let Some(p) = i.keys.iter().position(|k| k.0 == VK_TAB.0)
        {
            let back = i.keys.remove(p).2;
            let n = order.len();
            let at = match (order.iter().position(|&x| x == m.focus), back) {
                (None, false) => 0,
                (None, true) => n - 1,
                (Some(a), false) => (a + 1) % n,
                (Some(a), true) => (a + n - 1) % n,
            };
            (m.focus, m.keyboard, m.edit.id, m.seek) = (order[at], true, 0, order[at]);
        }
        let (w, h) = s.size();
        let blocked = m.menu.is_some();
        Ui {
            s,
            t,
            m,
            i,
            live: r(0.0, 0.0, w, h),
            blocked,
            view: R::default(),
            scroller: 0,
        }
    }

    pub fn over(&self, a: R) -> bool {
        let (x, y) = (self.i.x, self.i.y);
        !self.blocked && self.i.inside && a.has(x, y) && self.live.has(x, y)
    }
    pub fn act(&mut self, id: u64, a: R) -> Resp {
        if !self.blocked {
            self.m.order.push(id);
        }
        if self.m.seek == id && self.view.h > 0.0 {
            self.reveal(a);
        }
        let hover = self.over(a);
        if hover && self.i.pressed {
            self.m.active = id;
            self.m.focus = id;
        }
        let mut clicked = false;
        if self.m.active == id && self.i.released {
            clicked = hover;
            self.m.active = 0;
        }
        if self.focused(id)
            && !self.blocked
            && self.m.edit.id == 0
            && (self.i.take(VK_RETURN) || self.i.take(VK_SPACE))
        {
            clicked = true;
        }
        Resp {
            hover,
            down: self.m.active == id,
            clicked,
        }
    }
    /// A short label that shows up once the mouse rests on something.
    pub fn tip(&mut self, key: &str, text: &str, a: R, hover: bool) {
        let id = hash(key);
        if !hover || self.i.pressed || self.m.active != 0 {
            if self.m.rest.is_some_and(|r| r.0 == id) {
                self.m.rest = None;
            }
            return;
        }
        if self.m.rest.is_none_or(|r| r.0 != id) {
            self.m.rest = Some((id, Instant::now()));
        }
        let left = 450u128.saturating_sub(self.m.rest.unwrap().1.elapsed().as_millis());
        if left == 0 {
            self.m.tip = Some((text.into(), a));
        } else {
            self.m.wake = Some(left as u32 + 10);
        }
    }
    pub fn focused(&self, id: u64) -> bool {
        self.m.keyboard && self.m.focus == id
    }
    pub fn ring(&self, id: u64, a: R, rad: f32) {
        if self.focused(id) {
            let o = r(a.x - 3.0, a.y - 3.0, a.w + 6.0, a.h + 6.0);
            self.s.stroke(o, rad + 3.0, self.t.text, 2.0);
        }
    }
    fn hover(&mut self, id: u64, p: Resp) -> (f32, f32) {
        let h = self.m.ease(id ^ HOVER, p.hover as u8 as f32, EASE);
        let d = self.m.ease(id ^ DOWN, p.down as u8 as f32, 70.0);
        (h, d)
    }
    fn shade(&mut self, id: u64, p: Resp) -> Rgba {
        let (h, d) = self.hover(id, p);
        self.t.text.alpha(0.08 * h * (1.0 - 0.4 * d))
    }

    pub fn button(&mut self, key: &str, label: &str, a: R, kind: Kind) -> bool {
        self.icon_label(key, None, label, a, kind, true)
    }
    pub fn icon_label(
        &mut self,
        key: &str,
        icon: Option<char>,
        label: &str,
        a: R,
        kind: Kind,
        enabled: bool,
    ) -> bool {
        let id = hash(key);
        let p = if enabled {
            self.act(id, a)
        } else {
            Resp::default()
        };
        let (h, d) = self.hover(id, p);
        let (t, s) = (*self.t, self.s);
        let rad = a.h / 2.0;
        // Give a little under the press.
        let b = a.inset(0.9 * d);
        let (fill, ink) = match kind {
            Kind::Filled => (t.accent, t.on_accent),
            Kind::Soft => (t.quiet, t.on_quiet),
            _ => (t.accent.alpha(0.0), t.accent),
        };
        s.fill(
            b,
            rad,
            fill.mix(
                ink.alpha(fill.3.max(0.12)),
                if fill.3 == 0.0 { h } else { 0.12 * h },
            ),
        );
        if kind == Kind::Outline {
            s.stroke(b, rad, t.edge, 1.0);
        }
        let ink = if enabled { ink } else { t.text.alpha(0.38) };
        let gap = if icon.is_some() { 24.0 } else { 0.0 };
        let w = s.measure(label, STRONG, a.w).0 + gap;
        let x = a.x + (a.w - w) / 2.0;
        if let Some(g) = icon {
            s.icon(g, r(x, a.y, 16.0, a.h), 16.0, ink);
        }
        s.text(label, r(x + gap, a.y, w - gap + 2.0, a.h), STRONG, ink);
        self.ring(id, a, rad);
        p.clicked
    }
    /// Width a button needs for its label.
    pub fn width(&self, label: &str, icon: bool) -> f32 {
        self.s.measure(label, STRONG, 1000.0).0 + if icon { 52.0 } else { 32.0 }
    }
    pub fn icon_button(&mut self, key: &str, g: char, tip: &str, a: R) -> bool {
        let id = hash(key);
        let p = self.act(id, a);
        let sh = self.shade(id, p);
        self.s.fill(a, a.h / 2.0, sh);
        self.s
            .icon(g, a, if p.down { 13.0 } else { 14.0 }, self.t.text2);
        self.ring(id, a, a.h / 2.0);
        self.tip(key, tip, a, p.hover);
        p.clicked
    }
    /// A switch at the right of `a`. The whole of `a` reacts.
    pub fn toggle(&mut self, key: &str, on: bool, enabled: bool, a: R) -> bool {
        let id = hash(key);
        let p = if enabled {
            self.act(id, a)
        } else {
            Resp::default()
        };
        let k = self.m.ease(id ^ ON, on as u8 as f32, 160.0);
        let (h, d) = self.hover(id, p);
        let (t, s) = (*self.t, self.s);
        s.fill(a, 12.0, t.text.alpha(0.05 * h));
        let b = r(a.right() - 60.0, a.y + (a.h - 28.0) / 2.0, 48.0, 28.0);
        let f = if enabled { 1.0 } else { 0.4 };
        s.fill(b, 14.0, t.raised.mix(t.accent, k).fade(f));
        if k < 0.99 {
            s.stroke(b, 14.0, t.edge.fade((1.0 - k) * f), 2.0);
        }
        let rad = 7.0 + 3.0 * k + d * 1.5;
        s.circle(
            b.x + 14.0 + k * 20.0,
            b.y + 14.0,
            rad,
            t.edge.mix(t.on_accent, k).fade(f),
        );
        self.ring(id, a, 12.0);
        p.clicked
    }
    /// Pick one of a few, side by side.
    pub fn segments(&mut self, key: &str, items: &[(char, &str)], sel: usize, a: R) -> usize {
        let (t, s) = (*self.t, self.s);
        let (w, mut out) = (a.w / items.len() as f32, sel);
        s.fill(a, a.h / 2.0, t.card);
        let at = self.m.ease(hash(key) ^ ON, sel as f32, 140.0);
        s.fill(
            r(a.x + at * w, a.y, w, a.h).inset(3.0),
            a.h / 2.0 - 3.0,
            t.quiet,
        );
        for (n, (g, label)) in items.iter().enumerate() {
            let b = r(a.x + n as f32 * w, a.y, w, a.h).inset(3.0);
            let id = hash(&format!("{key}{n}"));
            let p = self.act(id, b);
            let sh = self.shade(id, p);
            s.fill(b, b.h / 2.0, sh);
            let ink = if n == sel { t.on_quiet } else { t.text2 };
            let tw = s.measure(label, STRONG, w).0 + 24.0;
            let x = b.x + (b.w - tw) / 2.0;
            s.icon(*g, r(x, b.y, 16.0, b.h), 15.0, ink);
            s.text(label, r(x + 24.0, b.y, tw, b.h), STRONG, ink);
            self.ring(id, b, b.h / 2.0);
            if p.clicked {
                out = n;
            }
        }
        out
    }
    /// A slider from 0 to 1. `shade` gives the colour of the track at a place on it.
    pub fn slider(&mut self, key: &str, v: &mut f32, a: R, shade: impl Fn(f32) -> Rgba) -> bool {
        let id = hash(key);
        let p = self.act(id, a);
        let track = r(a.x + 10.0, a.y + a.h / 2.0 - 5.0, a.w - 20.0, 10.0);
        let old = *v;
        if p.down {
            *v = (self.i.x - track.x) / track.w;
        }
        if self.focused(id) && !self.blocked {
            if self.i.take(VK_LEFT) || self.i.take(VK_DOWN) {
                *v -= 0.02;
            }
            if self.i.take(VK_RIGHT) || self.i.take(VK_UP) {
                *v += 0.02;
            }
        }
        *v = v.clamp(0.0, 1.0);
        let (t, s) = (*self.t, self.s);
        let step = track.w / 48.0;
        s.circle(track.x, track.y + 5.0, 5.0, shade(0.0));
        s.circle(track.right(), track.y + 5.0, 5.0, shade(1.0));
        for n in 0..48 {
            s.fill(
                r(track.x + n as f32 * step, track.y, step + 0.5, 10.0),
                0.0,
                shade((n as f32 + 0.5) / 48.0),
            );
        }
        let (cx, cy) = (track.x + track.w * *v, track.y + 5.0);
        s.circle(cx, cy, 11.0, t.text);
        s.circle(cx, cy, 9.0, shade(*v));
        self.ring(id, r(cx - 11.0, cy - 11.0, 22.0, 22.0), 11.0);
        *v != old
    }
    pub fn dropdown(&mut self, key: &str, items: &[String], sel: &mut usize, a: R) -> bool {
        let id = hash(key);
        let p = self.act(id, a);
        if p.clicked {
            self.m.menu = Some(Menu {
                id,
                at: a,
                items: items.to_vec(),
                sel: *sel,
                hover: *sel,
                top: *sel as f32 - 5.0,
            });
            self.m.start(id ^ OPEN, 0.0);
            self.m.busy = true;
            // The click that opens the list must not pick from it or close it as well.
            (self.i.pressed, self.i.released) = (false, false);
        }
        let (h, _) = self.hover(id, p);
        let (t, s) = (*self.t, self.s);
        s.fill(a, 8.0, t.card.mix(t.text, 0.07 * h));
        s.stroke(a, 8.0, t.edge, 1.0);
        s.text(
            items.get(*sel).map_or("", |x| x),
            r(a.x + 11.0, a.y, a.w - 40.0, a.h),
            BODY,
            t.text,
        );
        s.icon(
            glyph::DOWN,
            r(a.right() - 30.0, a.y, 22.0, a.h),
            11.0,
            t.text2,
        );
        self.ring(id, a, 8.0);
        let old = *sel;
        if self.focused(id) && !self.blocked {
            if self.i.take(VK_DOWN) {
                *sel = (*sel + 1).min(items.len().saturating_sub(1));
            }
            if self.i.take(VK_UP) {
                *sel = sel.saturating_sub(1);
            }
        }
        if let Some((i, n)) = self.m.picked
            && i == id
        {
            self.m.picked = None;
            *sel = n;
        }
        *sel != old
    }
    /// One-line text field. Returns true when the text changed; Enter shows up in `entered`.
    pub fn field(&mut self, key: &str, text: &mut String, hint: &str, wrong: bool, a: R) -> bool {
        let id = hash(key);
        let p = self.act(id, a);
        let len = text.chars().count();
        if self.m.focus == id && self.m.edit.id != id && (p.down || p.clicked || self.m.keyboard) {
            self.m.edit = Edit {
                id,
                caret: len,
                all: len > 0,
            };
        } else if self.m.focus != id && self.m.edit.id == id {
            self.m.edit.id = 0;
        }
        let on = self.m.edit.id == id;
        let changed = on && self.type_into(text);
        let (t, s) = (*self.t, self.s);
        s.stroke(
            a,
            8.0,
            if wrong {
                t.bad
            } else if on {
                t.accent
            } else {
                t.edge
            },
            if on { 2.0 } else { 1.0 },
        );
        let inner = r(a.x + 11.0, a.y, a.w - 22.0, a.h);
        let caret = |x: f32| s.fill(r(x, a.y + 8.0, 1.5, a.h - 16.0), 0.0, t.text);
        s.clip(inner);
        if text.is_empty() {
            s.text(hint, inner, BODY, t.text2);
            if on {
                caret(inner.x);
            }
        } else {
            let shown = text.clone();
            if on {
                let before: String = shown.chars().take(self.m.edit.caret).collect();
                let cx = s.measure(&before, BODY, 9000.0).0;
                let full = s.measure(&shown, BODY, 9000.0).0;
                let x = inner.x - (cx - inner.w + 4.0).max(0.0);
                if self.m.edit.all {
                    s.fill(r(x, a.y + 6.0, full, a.h - 12.0), 2.0, t.accent.alpha(0.35));
                }
                s.text(&shown, r(x, a.y, full + 20.0, a.h), BODY, t.text);
                caret(x + cx);
            } else {
                s.text(&shown, inner, BODY, t.text);
            }
        }
        s.unclip();
        changed
    }
    fn type_into(&mut self, text: &mut String) -> bool {
        let mut ch: Vec<char> = text.chars().collect();
        let (mut at, mut all) = (self.m.edit.caret.min(ch.len()), self.m.edit.all);
        let mut typed = String::new();
        for (k, ctrl, _) in std::mem::take(&mut self.i.keys) {
            match VIRTUAL_KEY(k) {
                VK_LEFT => (at, all) = (if all { 0 } else { at.saturating_sub(1) }, false),
                VK_RIGHT => {
                    (at, all) = (
                        if all {
                            ch.len()
                        } else {
                            (at + 1).min(ch.len())
                        },
                        false,
                    )
                }
                VK_HOME => (at, all) = (0, false),
                VK_END => (at, all) = (ch.len(), false),
                VK_DELETE | VK_BACK if all => {
                    ch.clear();
                    (at, all) = (0, false);
                }
                VK_BACK if at > 0 => {
                    at -= 1;
                    ch.remove(at);
                }
                VK_DELETE if at < ch.len() => {
                    ch.remove(at);
                }
                VK_A if ctrl => all = !ch.is_empty(),
                VK_C if ctrl && all => drop(crate::sys::copy(text)),
                VK_V if ctrl => typed.push_str(crate::sys::copied().unwrap_or_default().trim()),
                VK_RETURN => self.i.entered = true,
                VK_ESCAPE => (self.m.focus, self.m.edit.id) = (0, 0),
                _ => {}
            }
        }
        typed.push_str(&std::mem::take(&mut self.i.chars));
        for c in typed.chars().filter(|c| !c.is_control()) {
            if all {
                ch.clear();
                (at, all) = (0, false);
            }
            if ch.len() < 500 {
                ch.insert(at, c);
                at += 1;
            }
        }
        (self.m.edit.caret, self.m.edit.all) = (at, all);
        let new: String = ch.into_iter().collect();
        let changed = new != *text;
        *text = new;
        changed
    }
    pub fn swatch(&mut self, key: &str, c: Rgba, tip: &str, on: bool, a: R) -> bool {
        let id = hash(key);
        let p = self.act(id, a);
        let (x, y) = a.mid();
        let (h, _) = self.hover(id, p);
        let k = self.m.ease(id ^ ON, on as u8 as f32, 160.0);
        self.s.circle(x, y, 15.0 + h, c);
        if k > 0.01 {
            self.s.stroke(
                r(x - 19.5, y - 19.5, 39.0, 39.0),
                19.5,
                self.t.text.fade(k),
                2.0,
            );
        }
        self.ring(id, r(x - 17.0, y - 17.0, 34.0, 34.0), 17.0);
        self.tip(key, tip, a, p.hover);
        p.clicked
    }
    /// One tab at the bottom of the window.
    pub fn nav(&mut self, key: &str, g: char, label: &str, on: bool, a: R) -> bool {
        let id = hash(key);
        let p = self.act(id, a);
        let k = self.m.ease(id ^ ON, on as u8 as f32, 160.0);
        let sh = self.shade(id, p);
        let (t, s) = (*self.t, self.s);
        let (x, _) = a.mid();
        let pill = |w: f32| r(x - w / 2.0, a.y + 8.0, w, 32.0);
        s.fill(pill(64.0), 16.0, sh);
        s.fill(pill(32.0 + 32.0 * k), 16.0, t.quiet.fade(k));
        s.icon(g, pill(64.0), 18.0, t.text2.mix(t.on_quiet, k));
        s.text(
            label,
            r(a.x, a.y + 42.0, a.w, 18.0),
            CAPTION.center(),
            t.text2.mix(t.text, k),
        );
        self.ring(id, pill(64.0), 16.0);
        p.clicked
    }

    /// Smooth scrolling for a view `a` with `total` content height. Returns the offset to draw at.
    pub fn scroll(&mut self, key: &str, a: R, total: f32) -> f32 {
        let id = hash(key);
        let mut at = self.m.scrolls.get(&id).copied().unwrap_or(0.0);
        let max = (total - a.h).max(0.0);
        if !self.blocked && a.has(self.i.x, self.i.y) {
            at -= self.i.wheel * 90.0;
        }
        if !self.blocked && self.i.take(VK_NEXT) {
            at += a.h * 0.85;
        }
        if !self.blocked && self.i.take(VK_PRIOR) {
            at -= a.h * 0.85;
        }
        let bar = (a.h * a.h / total.max(1.0)).max(32.0);
        let lane = r(a.right() - 12.0, a.y, 12.0, a.h);
        let hover = max > 0.0 && !self.blocked && lane.has(self.i.x, self.i.y);
        if hover && self.i.pressed {
            self.m.active = id;
        }
        if self.m.active == id {
            at = (self.i.y - a.y - bar / 2.0) / (a.h - bar).max(1.0) * max;
            if self.i.released {
                self.m.active = 0;
            }
        }
        let to = at.clamp(0.0, max);
        self.m.scrolls.insert(id, to);
        let y = self.m.ease(id, to, 120.0);
        if max > 0.0 {
            let k = self.m.ease(
                id ^ HOVER,
                (hover || self.m.active == id) as u8 as f32,
                EASE,
            );
            let w = 3.0 + 4.0 * k;
            let top = a.y + 4.0 + (a.h - bar - 8.0) * (y / max).clamp(0.0, 1.0);
            self.s.fill(
                r(a.right() - 3.0 - w, top, w, bar),
                w / 2.0,
                self.t.text.alpha(0.28 + 0.2 * k),
            );
        }
        y.round()
    }
    /// Scroll the area that is being drawn so `a` is visible.
    fn reveal(&mut self, a: R) {
        let v = self.view;
        let by = (a.bottom() - v.bottom() + 16.0).max(0.0) - (v.y + 16.0 - a.y).max(0.0);
        *self.m.scrolls.entry(self.scroller).or_default() += by;
        (self.m.seek, self.m.busy) = (0, true);
    }
    /// Draws `inside` scrolled and clipped to `a`. It gets the position to start at and
    /// returns where it ended.
    pub fn area(&mut self, key: &str, a: R, inside: impl FnOnce(&mut Self, f32) -> f32) {
        let id = hash(key);
        let total = self.m.heights.get(&id).copied().unwrap_or(0.0);
        let y = self.scroll(key, a, total);
        let old = (self.live, self.view, self.scroller);
        (self.live, self.view, self.scroller) = (a, a, id);
        self.s.clip(a);
        let end = inside(self, a.y - y);
        self.s.unclip();
        (self.live, self.view, self.scroller) = old;
        let h = end - (a.y - y);
        if (total - h).abs() > 0.5 {
            self.m.heights.insert(id, h);
            self.m.busy = true;
        }
    }

    /// Draw the open dropdown on top of everything. Call last.
    pub fn finish(self) {
        let Ui { s, t, m, i, .. } = self;
        let t = *t;
        let released = i.released;
        if let Some(mut menu) = m.menu.take() {
            // Only the press that opened the menu is still held on its first frame.
            let (w, h) = s.size();
            let (row, count) = (34.0, menu.items.len() as f32);
            let shown = count.min(((h - 24.0) / row).floor().max(1.0)).min(14.0);
            let mh = shown * row + 8.0;
            menu.top = (menu.top - i.wheel * 3.0).clamp(0.0, count - shown).round();
            let y = (menu.at.y - 4.0 - (menu.sel as f32 - menu.top) * row)
                .clamp(8.0, (h - mh - 8.0).max(8.0));
            let mw = menu.at.w.max(160.0);
            let a = r(menu.at.x.min(w - mw - 8.0), y, mw, mh);
            let k = m.ease(menu.id ^ OPEN, 1.0, 110.0);
            for n in 1..=6 {
                let d = n as f32 * 1.6;
                let sh = r(a.x - d, a.y - d + 4.0, a.w + 2.0 * d, a.h + 2.0 * d);
                s.fill(sh, 8.0 + d, Rgba(0.0, 0.0, 0.0, 0.035 * k));
            }
            s.fill(a, 8.0, t.raised);
            s.stroke(a, 8.0, t.line, 1.0);
            let mut pick = None;
            if count > shown {
                let part = (mh - 12.0) / count;
                s.fill(
                    r(
                        a.right() - 5.0,
                        a.y + 6.0 + menu.top * part,
                        3.0,
                        shown * part,
                    ),
                    1.5,
                    t.text.alpha(0.3),
                );
            }
            for (n, it) in menu
                .items
                .iter()
                .enumerate()
                .skip(menu.top as usize)
                .take(shown as usize)
            {
                let b = r(
                    a.x + 4.0,
                    a.y + 4.0 + (n as f32 - menu.top) * row,
                    a.w - 8.0,
                    row,
                );
                let over = i.inside && b.has(i.x, i.y);
                if over && !m.keyboard {
                    menu.hover = n;
                }
                if n == menu.hover {
                    s.fill(b.inset(1.0), 5.0, t.text.alpha(0.08));
                }
                if n == menu.sel {
                    s.icon(glyph::CHECK, r(b.x + 6.0, b.y, 16.0, b.h), 12.0, t.accent);
                }
                s.text(
                    it,
                    r(b.x + 28.0, b.y, b.w - 34.0, b.h),
                    BODY,
                    t.text.fade(k),
                );
                if over && released && m.active == 0 && k > 0.2 {
                    pick = Some(n);
                }
            }
            if i.take(VK_DOWN) {
                menu.hover = (menu.hover + 1).min(menu.items.len().saturating_sub(1));
                m.keyboard = true;
            }
            if i.take(VK_UP) {
                menu.hover = menu.hover.saturating_sub(1);
                m.keyboard = true;
            }
            // Typing a letter jumps to the next entry that starts with it.
            for c in std::mem::take(&mut i.chars)
                .chars()
                .filter(|c| c.is_alphanumeric())
            {
                let starts = |x: &String| x.to_lowercase().starts_with(c.to_ascii_lowercase());
                let len = menu.items.len();
                if let Some(n) = (1..=len)
                    .map(|d| (menu.hover + d) % len)
                    .find(|n| starts(&menu.items[*n]))
                {
                    (menu.hover, m.keyboard) = (n, true);
                }
            }
            if m.keyboard {
                let at = menu.hover as f32;
                menu.top = menu.top.clamp((at - shown + 1.0).max(0.0), at);
            }
            if k > 0.2 && (i.take(VK_RETURN) || i.take(VK_SPACE)) {
                pick = Some(menu.hover);
            }
            let close = i.take(VK_ESCAPE) || (i.pressed && !a.has(i.x, i.y));
            if let Some(n) = pick {
                m.picked = Some((menu.id, n));
                m.busy = true;
            } else if close {
                m.busy = true;
            } else {
                m.menu = Some(menu);
            }
        }
        if let (Some((text, at)), false) = (m.tip.take(), m.menu.is_some()) {
            let (w, h) = s.size();
            let (tw, th) = s.measure(&text, CAPTION.wrap(), 300.0);
            let (tw, th) = (tw + 19.0, th + 10.0);
            let x = (at.mid().0 - tw / 2.0).clamp(6.0, (w - tw - 6.0).max(6.0));
            let below = at.bottom() + 8.0;
            let y = if below + th + 2.0 > h {
                at.y - th - 8.0
            } else {
                below
            };
            let a = r(x, y, tw, th);
            for n in 1..=4 {
                let d = n as f32 * 1.3;
                s.fill(
                    r(a.x - d, a.y - d + 2.0, a.w + 2.0 * d, a.h + 2.0 * d),
                    5.0 + d,
                    Rgba(0.0, 0.0, 0.0, 0.04),
                );
            }
            s.fill(a, 5.0, t.raised);
            s.stroke(a, 5.0, t.line, 1.0);
            s.text(
                &text,
                r(a.x + 9.0, a.y + 5.0, a.w - 18.0, a.h - 10.0),
                CAPTION.wrap(),
                t.text,
            );
        }
        if released {
            m.active = 0;
        }
    }
}
