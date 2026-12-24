//! Draws the window: three tabs, and sheets that slide over them.
use crate::{
    app::{Ev, post},
    check::Mark,
    config::{Look, METHODS},
    engine::State,
    gfx::*,
    model::Model,
    sys,
    theme::{self, ACCENTS, Theme},
    ui::{Input, Kind, Mem, Ui, glyph, hash},
};
use std::f32::consts::TAU;
use windows::Win32::Foundation::HWND;
use windows::core::w;

pub const SIZE: (f32, f32) = (420.0, 640.0);
pub const BAR: f32 = 40.0;
/// The part of the title bar that drags the window.
pub const DRAG: f32 = SIZE.0 - 2.0 * 46.0;
const NAV: f32 = 68.0;
const SMALL: Ts = CAPTION;
const HEAD: Ts = ts(14.0, 600);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tab {
    Home,
    Apps,
    Settings,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sheet {
    Check,
    Logs,
    Licenses,
    Colour,
}

/// What the window wants after a frame.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Next {
    Idle,
    Now,
    /// Milliseconds.
    After(u32),
}

pub struct View {
    pub mem: Mem,
    pub input: Input,
    pub tab: Tab,
    pub sheet: Option<Sheet>,
    site: String,
    log: Vec<String>,
    copied: bool,
    /// The colour being picked, and its hex code while typing.
    hsv: (f32, f32, f32),
    hex: String,
    pub still: bool,
    /// Is the window in front? Endless movement stops when it isn't.
    pub front: bool,
}

type U<'a, 'b> = &'a mut Ui<'b>;

impl View {
    pub fn new() -> View {
        View {
            mem: Mem::default(),
            input: Input::default(),
            tab: Tab::Home,
            sheet: None,
            site: String::new(),
            log: vec![],
            copied: false,
            hsv: (0.0, 0.0, 0.0),
            hex: String::new(),
            still: false,
            front: true,
        }
    }
    pub fn open(&mut self, sheet: Sheet, m: &mut Model) {
        self.sheet = Some(sheet);
        self.copied = false;
        self.mem.leave();
        self.mem.start(hash("sheet"), 0.0);
        match sheet {
            Sheet::Check => m.check(),
            Sheet::Logs => self.log = m.engine.log(),
            Sheet::Colour => {
                let c = Rgba::hex(m.settings.accent.unwrap_or_else(theme::windows_accent));
                self.hsv = theme::to_hsv(c);
                self.hex = format!("#{:06X}", c.to_hex());
            }
            Sheet::Licenses => {}
        }
    }

    pub fn draw(&mut self, h: HWND, s: &Surface, m: &mut Model) -> Next {
        let t = Theme::of(&m.settings);
        let (mut mem, mut input) = (
            std::mem::take(&mut self.mem),
            std::mem::take(&mut self.input),
        );
        let mut u = Ui::new(s, &t, &mut mem, &mut input);
        let under = u.blocked || self.sheet.is_some();
        u.blocked = under;
        s.fill(r(0.0, 0.0, SIZE.0, SIZE.1), 0.0, t.bg);
        let page = r(0.0, BAR, SIZE.0, SIZE.1 - BAR - NAV);
        let mut endless = false;
        match self.tab {
            Tab::Home => endless = self.home(&mut u, m, page),
            Tab::Apps => self.apps(&mut u, m, page, h),
            Tab::Settings => self.settings(&mut u, m, page, h),
        }
        self.nav(&mut u);
        if let Some(sheet) = self.sheet {
            // The sheet opened in this frame gets its first turn in the next one.
            u.blocked = u.m.menu_open() || !under;
            endless |= self.sheet(&mut u, m, sheet);
        }
        // The title bar always works.
        u.blocked = u.m.menu_open();
        self.title(&mut u);
        u.finish();
        let (busy, wake) = (mem.busy, mem.wake);
        input.end_frame();
        (self.mem, self.input) = (mem, input);
        if busy {
            Next::Now
        } else if endless && self.front && !self.still {
            // Half the frames are plenty for something that never stops.
            Next::After(33)
        } else if let Some(ms) = wake {
            Next::After(ms)
        } else if self.tab == Tab::Home && m.status.since.is_some() {
            // The clock on the status card.
            let past = m.status.since.map_or(0, |s| s.elapsed().subsec_millis());
            Next::After(1005 - past)
        } else {
            Next::Idle
        }
    }

    // ---- frame ----

    fn title(&mut self, u: U) {
        let (s, t) = (u.s, *u.t);
        s.fill(r(0.0, 0.0, SIZE.0, BAR), 0.0, t.card);
        logo(s, 16.0, 11.0, 18.0, t.accent);
        s.text("SplitPass", r(42.0, 0.0, 200.0, BAR), STRONG, t.text);
        for (n, (g, tip, ev)) in [
            (glyph::MINIMIZE, "Minimize", Ev::Minimize),
            (glyph::CLOSE, "Close", Ev::Close),
        ]
        .into_iter()
        .enumerate()
        {
            let a = r(DRAG + n as f32 * 46.0, 0.0, 46.0, BAR);
            let p = u.act(hash(tip), a);
            let k = u.m.ease(hash(tip) ^ 1, p.hover as u8 as f32, 100.0);
            let close = n == 1;
            s.fill(
                a,
                0.0,
                if close {
                    t.bad.fade(k)
                } else {
                    t.text.alpha(0.08 * k)
                },
            );
            s.icon(
                g,
                a,
                11.0,
                if close {
                    t.text.mix(t.on_bad, k)
                } else {
                    t.text
                },
            );
            u.tip(tip, tip, a, p.hover);
            if p.clicked {
                post(ev);
            }
        }
    }
    fn nav(&mut self, u: U) {
        let a = r(0.0, SIZE.1 - NAV, SIZE.0, NAV);
        u.s.fill(a, 0.0, u.t.card);
        let w = SIZE.0 / 3.0;
        let tabs = [
            (Tab::Home, glyph::POWER, "Home"),
            (Tab::Apps, glyph::APPS, "Apps"),
            (Tab::Settings, glyph::GEAR, "Settings"),
        ];
        for (n, (tab, g, label)) in tabs.into_iter().enumerate() {
            if u.nav(
                label,
                g,
                label,
                self.tab == tab,
                r(n as f32 * w, a.y, w, NAV),
            ) && self.tab != tab
            {
                self.tab = tab;
                u.m.leave();
                u.m.busy = true;
            }
        }
    }

    // ---- home ----

    /// Returns true while something on it never stops moving.
    fn home(&mut self, u: U, m: &mut Model, page: R) -> bool {
        let state = m.status.state;
        let blocked = m.blocked();
        let can = blocked.is_none() || m.status.busy();
        let mut endless = matches!(state, State::Starting | State::Stopping);
        u.area("home", page, |u, y| {
            if round_button(
                u,
                state,
                can,
                r(SIZE.0 / 2.0 - 96.0, y + 8.0, 192.0, 192.0),
                self.still,
            ) {
                m.toggle();
            }
            let mut y = y + 208.0;

            // The mode, and a way to change it.
            let light = m.light();
            let note = if light {
                "Light mode \u{b7} websites and sign-in only"
            } else {
                "Full mode \u{b7} games and voice"
            };
            let change = if light {
                "Use full mode"
            } else {
                "Use light mode"
            };
            let (nw, bw) = (
                u.s.measure(note, BODY, SIZE.0).0,
                u.width(change, false) - 8.0,
            );
            let x = (SIZE.0 - nw - bw - 4.0) / 2.0;
            u.s.text(note, r(x, y, nw + 2.0, 36.0), BODY, u.t.text2);
            let b = r(x + nw + 4.0, y, bw, 36.0);
            if u.icon_label("mode", None, change, b, Kind::Text, !m.status.busy()) {
                m.set_light(!light);
            }
            if m.status.busy() {
                let over = u.over(b);
                u.tip("mode", "Disconnect to change mode", b, over);
            }
            y += 44.0;

            let names = m.routed();
            endless |= route(u, m, &names, r(16.0, y, SIZE.0 - 32.0, 148.0), self.still);
            y += 152.0;

            let wide = SIZE.0 - 32.0;
            if state == State::Failed {
                let why = m.status.problem.clone().unwrap_or_default();
                let button = (!light).then_some("Use light mode");
                let (h, clicked) = card(
                    u,
                    r(16.0, y, wide, 0.0),
                    glyph::WARN,
                    "Couldn't connect",
                    &why,
                    button,
                    true,
                );
                if clicked {
                    m.set_light(true);
                }
                y += h;
            } else if let (Some(why), State::Off) = (blocked, state) {
                let (h, clicked) = card(
                    u,
                    r(16.0, y, wide, 0.0),
                    glyph::APPS,
                    "Nothing to connect yet",
                    why,
                    Some("Open Apps"),
                    false,
                );
                if clicked {
                    self.tab = Tab::Apps;
                    u.m.busy = true;
                }
                y += h;
            } else {
                status(u, m, names.len(), r(16.0, y, wide, 64.0));
                y += 64.0;
            }
            if blocked.is_none() {
                y += 6.0;
                let ready = !matches!(state, State::Starting | State::Stopping);
                let w = u.width("Check connection", true);
                if u.icon_label(
                    "check",
                    Some(glyph::PULSE),
                    "Check connection",
                    r((SIZE.0 - w) / 2.0, y, w, 36.0),
                    Kind::Text,
                    ready,
                ) {
                    self.open(Sheet::Check, m);
                    u.m.busy = true;
                }
                y += 36.0;
            }
            y + 8.0
        });
        endless
    }

    // ---- apps ----

    fn apps(&mut self, u: U, m: &mut Model, page: R, h: HWND) {
        u.area("apps", page, |u, y| {
            let (s, t) = (u.s, *u.t);
            let mut y = y + 8.0;
            if m.status.busy() {
                s.icon(glyph::INFO, r(16.0, y, 18.0, 24.0), 15.0, t.accent);
                s.text(
                    "Changes apply the next time you connect.",
                    r(42.0, y, 340.0, 24.0),
                    SMALL,
                    t.text2,
                );
                y += 28.0;
            }
            y = header(
                u,
                y,
                "Ready-made",
                Some("Turn on the apps you want to unblock."),
            );
            let plural = |n: usize, w: &str| format!("{n} {w}{}", if n == 1 { "" } else { "s" });
            for p in m.presets.clone() {
                let a = r(8.0, y, SIZE.0 - 16.0, 60.0);
                let on = m.settings.presets.contains(&p.id);
                if u.toggle(&p.id, on, true, a) {
                    m.set_preset(&p.id, !on);
                }
                s.circle(36.0, y + 30.0, 18.0, t.quiet);
                let first = p.name.chars().next().unwrap_or('?').to_string();
                s.text(
                    &first,
                    r(18.0, y + 12.0, 36.0, 36.0),
                    STRONG.center(),
                    t.on_quiet,
                );
                s.text(&p.name, r(68.0, y + 9.0, 250.0, 22.0), BODY, t.text);
                let what = format!(
                    "{}, {}",
                    plural(p.processes.len(), "program"),
                    plural(p.domains.len(), "site")
                );
                s.text(&what, r(68.0, y + 30.0, 250.0, 18.0), SMALL, t.text2);
                y += 62.0;
            }

            y = header(u, y + 8.0, "Your apps and sites", None) + 4.0;
            let w = u.width("Add an app", true);
            if u.icon_label(
                "add-app",
                Some(glyph::ADD),
                "Add an app",
                r(16.0, y, w, 38.0),
                Kind::Outline,
                true,
            ) {
                sys::pick_file(
                    h,
                    w!("Pick the game or app"),
                    w!("Programs"),
                    w!("*.exe"),
                    |p| post(Ev::App(p)),
                );
            }
            y += 44.0;
            y = problem(u, m.app_error, y);
            let bw = u.width("Add website", false);
            let f = r(16.0, y + 4.0, SIZE.0 - 40.0 - bw, 38.0);
            if u.field(
                "site",
                &mut self.site,
                "example.com",
                m.site_error.is_some(),
                f,
            ) {
                m.site_error = None;
            }
            let enter = u.i.entered;
            if (u.button(
                "add-site",
                "Add website",
                r(f.right() + 8.0, f.y, bw, 38.0),
                Kind::Soft,
            ) || enter)
                && m.add_site(&self.site)
            {
                self.site.clear();
            }
            y = problem(u, m.site_error, y + 48.0);

            if m.settings.custom.is_empty() {
                let note = "Add a game or app from your PC, or type a website that is blocked.";
                y += paragraph(u, note, 16.0, y + 4.0, SIZE.0 - 32.0, SMALL, t.text2) + 4.0;
            }
            for c in m.settings.custom.clone() {
                let app = !c.processes.is_empty();
                s.icon(
                    if app { glyph::GAME } else { glyph::GLOBE },
                    r(18.0, y + 11.0, 36.0, 34.0),
                    20.0,
                    t.text2,
                );
                s.text(&c.name, r(68.0, y + 7.0, 280.0, 22.0), BODY, t.text);
                let what = if app {
                    c.processes.join(", ")
                } else {
                    "Website".into()
                };
                s.text(&what, r(68.0, y + 28.0, 280.0, 18.0), SMALL, t.text2);
                if u.icon_button(
                    &c.id,
                    glyph::CLOSE,
                    &format!("Remove {}", c.name),
                    r(SIZE.0 - 56.0, y + 10.0, 36.0, 36.0),
                ) {
                    m.remove(&c.id);
                }
                y += 56.0;
            }
            y + 16.0
        });
    }

    // ---- settings ----

    fn settings(&mut self, u: U, m: &mut Model, page: R, h: HWND) {
        u.area("settings", page, |u, y| {
            let (s, t) = (u.s, *u.t);
            let wide = SIZE.0 - 32.0;
            let mut y = y + 8.0;
            if m.save_error {
                y = problem(u, Some("Your settings couldn't be saved. Check that the disk isn't full."), y);
            }

            y = header(u, y, "Exit in another country", None);
            let what = "WARP comes out near you, and some games refuse your country. With your own server file, the apps you \
                picked come out where that server is. Everything else stays on your normal connection.";
            y += paragraph(u, what, 16.0, y, wide, SMALL, t.text2) + 8.0;
            let pick = |u: U, key: &str, label: &str, a: R, kind: Kind| {
                if u.button(key, label, a, kind) {
                    let (title, name) = (w!("Pick a WireGuard file"), w!("WireGuard file"));
                    sys::pick_file(h, title, name, w!("*.conf"), |p| post(Ev::File(p)));
                }
            };
            if let Some(name) = m.settings.exit_name.clone() {
                let on = m.settings.use_exit;
                let help = if m.light() { "Only works in full mode." } else { "Your picked apps use this server in full mode." };
                y = switch(u, "use-exit", &name, help, on, true, y, || m.change(|s| s.use_exit = !on));
                let w = u.width("Replace file", false);
                pick(u, "replace", "Replace file", r(16.0, y, w, 36.0), Kind::Outline);
                if u.button("forget", "Remove", r(24.0 + w, y, u.width("Remove", false), 36.0), Kind::Text) {
                    m.forget_server();
                }
                y += 42.0;
            } else {
                let w = u.width("Import a server file", false);
                pick(u, "import", "Import a server file", r(16.0, y, w, 36.0), Kind::Soft);
                y += 44.0;
                let how = "A free Proton VPN account gives you a WireGuard file. The user guide shows how.";
                y += paragraph(u, how, 16.0, y, wide, SMALL, t.text2) + 4.0;
            }
            y = problem(u, m.server_error.as_deref(), y);

            y = header(u, y + 8.0, "Appearance", None) + 4.0;
            let looks = [(glyph::SCREEN, "System"), (glyph::SUN, "Light"), (glyph::MOON, "Dark")];
            let kinds = [Look::System, Look::Light, Look::Dark];
            let at = kinds.iter().position(|k| *k == m.settings.look).unwrap_or(0);
            let to = u.segments("look", &looks, at, r(16.0, y, wide, 40.0));
            m.change(|s| s.look = kinds[to]);
            y += 48.0;
            let on = m.settings.pure_black;
            let help = "Dark mode uses true black. Looks best on OLED screens.";
            y = switch(u, "black", "Pure black", help, on, true, y, || m.change(|s| s.pure_black = !on));
            s.text("Accent colour", r(16.0, y + 2.0, wide, 24.0), BODY, t.text);
            y += 30.0;
            y = self.accents(u, m, y);

            y = header(u, y + 8.0, "Startup", None);
            let on = m.settings.autostart;
            let help = "Opens in the tray when you sign in, without an admin prompt.";
            y = switch(u, "autostart", "Start with Windows", help, on, !m.task_busy, y, || m.set_autostart(!on));
            y = problem(u, m.task_error.as_deref(), y);
            let on = m.settings.connect_on_start;
            let help = "Turns SplitPass on as soon as it starts, with your last mode.";
            y = switch(u, "connect-on-start", "Connect when it opens", help, on, true, y, || m.change(|s| s.connect_on_start = !on));
            let on = m.settings.close_to_tray;
            let help = "Closing the window leaves SplitPass in the tray. Quit from its menu.";
            y = switch(u, "tray", "Keep running in the tray", help, on, true, y, || m.change(|s| s.close_to_tray = !on));

            y = header(u, y + 8.0, "Advanced", None);
            s.text("Light mode method", r(16.0, y + 6.0, 200.0, 22.0), BODY, t.text);
            let names: Vec<String> = METHODS.iter().map(|x| x.2.to_string()).collect();
            let mut at = m.settings.method;
            if u.dropdown("method", &names, &mut at, r(SIZE.0 - 186.0, y + 8.0, 170.0, 38.0)) {
                m.change(|s| s.method = at);
            }
            let help = "If websites still don't load in light mode, try the next method.";
            y += 28.0 + paragraph(u, help, 16.0, y + 28.0, 200.0, SMALL, t.text2) + 10.0;
            if link(u, "logs", "View logs", "What the engine printed, for bug reports", y) {
                self.open(Sheet::Logs, m);
                u.m.busy = true;
            }
            y += 58.0;

            y = header(u, y + 8.0, "About", None);
            s.text(concat!("SplitPass ", env!("APP_VERSION")), r(16.0, y + 4.0, wide, 22.0), BODY, t.text);
            let about = "Free and open source under the AGPL-3.0. Uses GoodbyeDPI, WinDivert and sing-box.";
            y += 26.0 + paragraph(u, about, 16.0, y + 26.0, wide, SMALL, t.text2) + 8.0;
            if link(u, "licenses", "Licenses", "The projects SplitPass is built on", y) {
                self.open(Sheet::Licenses, m);
                u.m.busy = true;
            }
            y + 74.0
        });
    }

    /// Windows' accent, the ready-made ones and a colour of your own.
    fn accents(&mut self, u: U, m: &mut Model, y: f32) -> f32 {
        let at = |n: usize| {
            r(
                16.0 + (n % 8) as f32 * 48.5,
                y + (n / 8) as f32 * 46.0,
                44.0,
                44.0,
            )
        };
        let now = m.settings.accent;
        let ink = |c: Rgba| {
            if c.contrast(Rgba::hex(0xFFFFFF)) >= 3.0 {
                Rgba::hex(0xFFFFFF)
            } else {
                Rgba::hex(0)
            }
        };
        let win = Rgba::hex(theme::windows_accent());
        if u.swatch(
            "accent-windows",
            win,
            "Windows accent",
            now.is_none(),
            at(0),
        ) {
            m.change(|s| s.accent = None);
        }
        u.s.icon(glyph::SCREEN, at(0), 13.0, ink(win));
        for (n, (hex, name)) in ACCENTS.iter().enumerate() {
            if u.swatch(name, Rgba::hex(*hex), name, now == Some(*hex), at(n + 1)) {
                m.change(|s| s.accent = Some(*hex));
            }
        }
        let own = now.filter(|c| ACCENTS.iter().all(|a| a.0 != *c));
        let c = Rgba::hex(own.unwrap_or(0x5B5F66));
        if u.swatch("accent-own", c, "Custom colour", own.is_some(), at(9)) {
            self.open(Sheet::Colour, m);
            u.m.busy = true;
        }
        u.s.icon(glyph::DROPPER, at(9), 14.0, ink(c));
        y + 96.0
    }

    // ---- sheets ----

    fn sheet(&mut self, u: U, m: &mut Model, sheet: Sheet) -> bool {
        let (s, t) = (u.s, *u.t);
        let k = if self.still {
            1.0
        } else {
            u.m.ease(hash("sheet"), 1.0, 170.0)
        };
        s.fill(
            r(0.0, BAR, SIZE.0, SIZE.1 - BAR),
            0.0,
            Rgba(0.0, 0.0, 0.0, 0.5 * k),
        );
        let tall = if sheet == Sheet::Colour { 372.0 } else { 480.0 };
        let a = r(0.0, SIZE.1 - tall + (1.0 - k) * 60.0, SIZE.0, tall + 30.0);
        s.fill(a, 20.0, t.card);
        let title = match sheet {
            Sheet::Check => "Connection check",
            Sheet::Logs => "Logs",
            Sheet::Licenses => "Licenses",
            Sheet::Colour => "Custom colour",
        };
        s.text(title, r(20.0, a.y + 12.0, 260.0, 36.0), TITLE, t.text);
        let mut close = u.icon_button(
            "sheet-close",
            glyph::CLOSE,
            "Close",
            r(SIZE.0 - 52.0, a.y + 12.0, 36.0, 36.0),
        );
        let body = r(0.0, a.y + 56.0, SIZE.0, tall - 56.0);
        let mut endless = false;
        match sheet {
            Sheet::Check => {
                let area = r(0.0, body.y, SIZE.0, body.h - 64.0);
                if let Some(lines) = m.checked.clone() {
                    u.area("results", area, |u, mut y| {
                        for l in lines {
                            let (g, c) = match l.mark {
                                Mark::Good => (glyph::CHECK, t.good),
                                Mark::Note => (glyph::INFO, t.accent),
                                Mark::Bad => (glyph::WARN, t.bad),
                            };
                            s.icon(g, r(20.0, y + 6.0, 20.0, 20.0), 17.0, c);
                            let w = SIZE.0 - 76.0;
                            let h = paragraph(u, &l.title, 54.0, y + 5.0, w, BODY, t.text);
                            y += 5.0
                                + h
                                + paragraph(u, &l.detail, 54.0, y + 7.0 + h, w, SMALL, t.text2)
                                + 14.0;
                        }
                        y
                    });
                } else {
                    let (x, y) = (SIZE.0 / 2.0, area.y + area.h / 2.0 - 20.0);
                    spinner(u, x, y, 18.0, 3.5, self.still);
                    s.text(
                        "Checking your picked sites\u{2026}",
                        r(0.0, y + 30.0, SIZE.0, 24.0),
                        BODY.center(),
                        t.text2,
                    );
                    endless = true;
                }
                let b = r(16.0, SIZE.1 - 56.0 + (1.0 - k) * 60.0, SIZE.0 - 32.0, 40.0);
                if u.icon_label(
                    "check-again",
                    None,
                    "Check again",
                    b,
                    Kind::Soft,
                    m.checked.is_some(),
                ) {
                    m.check();
                }
            }
            Sheet::Logs => {
                let label = if self.copied { "Copied" } else { "Copy" };
                let w = u.width("Copied", true);
                let b = r(SIZE.0 - 60.0 - w, a.y + 12.0, w, 36.0);
                if u.icon_label(
                    "copy-logs",
                    Some(glyph::COPY),
                    label,
                    b,
                    Kind::Text,
                    !self.log.is_empty(),
                ) {
                    self.copied = sys::copy(&self.log.join("\r\n"));
                }
                let text = if self.log.is_empty() {
                    "Nothing logged yet. Connect once to see output here.".into()
                } else {
                    self.log.join("\n")
                };
                boxed(u, "log", &text, body);
            }
            Sheet::Licenses => {
                boxed(u, "notice", &notice(), body);
            }
            Sheet::Colour => {
                let mut hsv = self.hsv;
                let c = theme::from_hsv(hsv.0, hsv.1, hsv.2);
                let mut y = body.y;
                let mut moved = false;
                let row = |u: U, label: &str, v: &mut f32, y: f32, f: &dyn Fn(f32) -> Rgba| {
                    s.text(label, r(20.0, y, 120.0, 32.0), BODY, t.text2);
                    u.slider(label, v, r(140.0, y, SIZE.0 - 156.0, 32.0), f)
                };
                let (h0, s0, v0) = hsv;
                moved |= row(u, "Hue", &mut hsv.0, y, &|x| theme::from_hsv(x, 1.0, 1.0));
                moved |= row(u, "Colour strength", &mut hsv.1, y + 44.0, &|x| {
                    theme::from_hsv(h0, x, v0.max(0.3))
                });
                moved |= row(u, "Brightness", &mut hsv.2, y + 88.0, &|x| {
                    theme::from_hsv(h0, s0, x)
                });
                if moved {
                    self.hsv = hsv;
                    self.hex = format!("#{:06X}", theme::from_hsv(hsv.0, hsv.1, hsv.2).to_hex());
                    u.m.busy = true;
                }
                y += 140.0;
                let typed = crate::config::parse_hex(&self.hex);
                s.fill(r(20.0, y, 38.0, 38.0), 10.0, c);
                if u.field(
                    "hex",
                    &mut self.hex,
                    "#3F6CDB",
                    typed.is_none(),
                    r(70.0, y, 120.0, 38.0),
                ) && let Some(c) = crate::config::parse_hex(&self.hex)
                {
                    self.hsv = theme::to_hsv(Rgba::hex(c));
                    u.m.busy = true;
                }
                // How the app would look with it.
                let p = Theme::new(c.to_hex(), t.dark, m.settings.pure_black);
                s.fill(r(210.0, y + 2.0, 84.0, 34.0), 17.0, p.accent);
                s.text(
                    "Button",
                    r(210.0, y + 2.0, 84.0, 34.0),
                    STRONG.center(),
                    p.on_accent,
                );
                s.fill(r(304.0, y + 2.0, 84.0, 34.0), 17.0, p.soft);
                s.text(
                    "Roblox",
                    r(304.0, y + 2.0, 84.0, 34.0),
                    STRONG.center(),
                    p.on_soft,
                );
                if typed.is_none() {
                    s.text(
                        "Use 6 hex digits, like #3F6CDB.",
                        r(20.0, y + 42.0, 360.0, 20.0),
                        SMALL,
                        t.bad,
                    );
                }
                y += 80.0;
                let w = u.width("Use colour", false);
                if u.icon_label(
                    "use",
                    None,
                    "Use colour",
                    r(SIZE.0 - 20.0 - w, y, w, 40.0),
                    Kind::Filled,
                    typed.is_some(),
                ) {
                    m.change(|s| s.accent = typed);
                    close = true;
                }
                let cw = u.width("Cancel", false);
                close |= u.button(
                    "cancel",
                    "Cancel",
                    r(SIZE.0 - 28.0 - w - cw, y, cw, 40.0),
                    Kind::Text,
                );
            }
        }
        let outside = !u.blocked && u.i.pressed && u.i.y < a.y && u.i.y > BAR;
        if close || outside {
            self.close_sheet(u.m);
        }
        endless
    }
    fn close_sheet(&mut self, mem: &mut Mem) {
        self.sheet = None;
        mem.leave();
        mem.busy = true;
    }
    /// Escape closes what lies on top. Returns false when nothing did.
    pub fn escape(&mut self) -> bool {
        if self.mem.wants_escape() {
            return true;
        }
        let open = self.sheet.is_some();
        if open {
            let mut mem = std::mem::take(&mut self.mem);
            self.close_sheet(&mut mem);
            self.mem = mem;
        }
        open
    }
}

// ---- pieces ----

fn paragraph(u: U, text: &str, x: f32, y: f32, w: f32, style: Ts, c: Rgba) -> f32 {
    let h = u.s.measure(text, style.wrap(), w).1;
    u.s.text(text, r(x, y, w, h), style.wrap(), c);
    h
}
fn header(u: U, y: f32, title: &str, help: Option<&str>) -> f32 {
    u.s.text(title, r(16.0, y + 8.0, 380.0, 22.0), HEAD, u.t.accent);
    let c = u.t.text2;
    match help {
        Some(h) => y + 32.0 + paragraph(u, h, 16.0, y + 30.0, SIZE.0 - 32.0, SMALL, c) + 4.0,
        None => y + 34.0,
    }
}
fn problem(u: U, text: Option<&str>, y: f32) -> f32 {
    let Some(e) = text else { return y };
    let c = u.t.bad;
    y + paragraph(u, e, 18.0, y, SIZE.0 - 36.0, SMALL, c) + 8.0
}
/// A setting with a switch, as tall as its text. Returns where the next one goes.
#[allow(clippy::too_many_arguments)]
fn switch(
    u: U,
    key: &str,
    title: &str,
    help: &str,
    on: bool,
    enabled: bool,
    y: f32,
    flip: impl FnOnce(),
) -> f32 {
    let w = SIZE.0 - 108.0;
    let h = u.s.measure(help, SMALL.wrap(), w).1;
    let a = r(8.0, y, SIZE.0 - 16.0, h + 40.0);
    if u.toggle(key, on, enabled, a) {
        flip();
    }
    let (t, f) = (*u.t, if enabled { 1.0 } else { 0.5 });
    u.s.text(title, r(16.0, y + 8.0, w, 22.0), BODY, t.text.fade(f));
    paragraph(u, help, 16.0, y + 30.0, w, SMALL, t.text2.fade(f));
    y + h + 42.0
}
/// A row that opens something.
fn link(u: U, key: &str, title: &str, help: &str, y: f32) -> bool {
    let a = r(8.0, y, SIZE.0 - 16.0, 56.0);
    let id = hash(key);
    let p = u.act(id, a);
    let k = u.m.ease(id ^ 1, p.hover as u8 as f32, 130.0);
    let (s, t) = (u.s, *u.t);
    s.fill(a, 12.0, t.text.alpha(0.05 * k));
    s.text(title, r(16.0, y + 7.0, 320.0, 22.0), BODY, t.text);
    s.text(help, r(16.0, y + 28.0, 320.0, 18.0), SMALL, t.text2);
    s.icon(glyph::NEXT, r(SIZE.0 - 44.0, y, 24.0, 56.0), 12.0, t.text2);
    u.ring(id, a, 12.0);
    p.clicked
}
/// Long text in a box of its own that scrolls.
fn boxed(u: U, key: &str, text: &str, a: R) {
    let a = r(12.0, a.y, a.w - 24.0, a.h - 12.0);
    let (s, t) = (u.s, *u.t);
    s.fill(a, 12.0, t.raised);
    u.area(key, a.inset(1.0), |u, mut y| {
        y += 12.0;
        // Line by line, and only those in sight: a log can be long.
        for l in text.lines() {
            let h = if l.is_empty() {
                8.0
            } else {
                u.s.measure(l, SMALL.wrap(), a.w - 28.0).1
            };
            if y + h > a.y && y < a.bottom() {
                s.text(l, r(a.x + 12.0, y, a.w - 28.0, h), SMALL.wrap(), t.text);
            }
            y += h + 2.0;
        }
        y + 12.0
    });
}

/// NOTICE is wrapped for a wide editor; here each paragraph is one line.
fn notice() -> String {
    let mut out = String::new();
    for l in include_str!("../NOTICE")
        .lines()
        .filter(|l| !l.starts_with("---"))
    {
        let l = l.trim();
        let starts =
            l.is_empty() || l.starts_with("- ") || l.starts_with('<') || l.starts_with("Copyright");
        out.push_str(if starts {
            "\n"
        } else if out.ends_with('\n') {
            ""
        } else {
            " "
        });
        out.push_str(l);
        if l.is_empty() {
            out.push('\n');
        }
    }
    out.trim().to_string()
        + "\n\nThe full license texts are in the licenses folder next to splitpass.exe."
}

/// A path that splits in two, each end with an arrow head.
fn logo(s: &Surface, x: f32, y: f32, size: f32, c: Rgba) {
    let k = size / 24.0;
    let p = |v: &[(f32, f32)]| {
        let v: Vec<_> = v.iter().map(|q| (x + q.0 * k, y + q.1 * k)).collect();
        s.path(&v, 2.2 * k, c, false);
    };
    p(&[(12.0, 20.0), (12.0, 12.5), (5.0, 5.0)]);
    p(&[(12.0, 12.5), (19.0, 5.0)]);
    p(&[(4.5, 9.5), (4.5, 4.5), (9.5, 4.5)]);
    p(&[(14.5, 4.5), (19.5, 4.5), (19.5, 9.5)]);
}

fn arc(s: &Surface, x: f32, y: f32, rad: f32, from: f32, len: f32, w: f32, c: Rgba) {
    let n = (len * 14.0).ceil().max(2.0) as usize;
    let p: Vec<_> = (0..=n)
        .map(|i| from + len * i as f32 / n as f32)
        .map(|a| (x + rad * a.sin(), y - rad * a.cos()))
        .collect();
    s.path(&p, w, c, false);
}
fn spinner(u: U, x: f32, y: f32, rad: f32, w: f32, still: bool) {
    let n = if still { 0.0 } else { u.m.now };
    let len = 1.6 + 1.1 * (n * 2.4).sin();
    arc(
        u.s,
        x,
        y,
        rad,
        (n * 4.4) % TAU - len / 2.0,
        len,
        w,
        u.t.accent,
    );
}

/// The big round button in the middle.
fn round_button(u: U, state: State, can: bool, a: R, still: bool) -> bool {
    let (s, t) = (u.s, *u.t);
    let (x, y) = a.mid();
    let id = hash("connect");
    let enabled = can && state != State::Stopping;
    let p = if enabled {
        u.act(id, a.inset(12.0))
    } else {
        Default::default()
    };
    // Its corners aren't part of it.
    let inside = (u.i.x - x).hypot(u.i.y - y) < 84.0;
    let p = crate::ui::Resp {
        hover: p.hover && inside,
        clicked: p.clicked && (inside || u.focused(id)),
        ..p
    };
    let (fill, ink, g, label) = match state {
        _ if !can => (t.raised, t.text2, glyph::POWER, "Connect"),
        State::Off => (t.soft, t.on_soft, glyph::POWER, "Connect"),
        State::Starting => (t.soft, t.on_soft, glyph::MORE, "Connecting"),
        State::On => (t.accent, t.on_accent, glyph::CHECK, "Connected"),
        State::Stopping => (t.quiet, t.on_quiet, glyph::MORE, "Stopping"),
        State::Failed => (t.bad_soft, t.on_bad_soft, glyph::AGAIN, "Try again"),
    };
    let on = u.m.ease(id ^ 2, (state == State::On) as u8 as f32, 200.0);
    let hover = u.m.ease(id ^ 4, p.hover as u8 as f32, 130.0);
    let down = u.m.ease(id ^ 8, p.down as u8 as f32, 70.0);
    // Each part of the colour eases by itself, so states blend into each other.
    let mut blend = |c: Rgba, n: u64| {
        let v = [c.0, c.1, c.2].map(|v| v + 1.0);
        let e = |u: U, i: usize| u.m.ease(id ^ (n << (8 + 4 * i)), v[i], 200.0) - 1.0;
        Rgba(e(u, 0), e(u, 1), e(u, 2), 1.0)
    };
    let (fill, ink) = (blend(fill, 3), blend(ink, 5));
    s.circle(x, y, 84.0 + 12.0 * on, t.accent.alpha(0.16 * on));
    if matches!(state, State::Starting | State::Stopping) {
        spinner(u, x, y, 91.0, 3.5, still);
    }
    let rad = 84.0 - 3.0 * down;
    s.circle(x, y, rad, fill.mix(ink, 0.07 * hover));
    s.icon(g, r(x - 40.0, y - 46.0, 80.0, 56.0), 42.0, ink);
    s.text(
        label,
        r(x - 80.0, y + 16.0, 160.0, 28.0),
        TITLE.center(),
        ink,
    );
    if u.focused(id) {
        s.ellipse(r(x - 90.0, y - 90.0, 180.0, 180.0), t.text, 2.0);
    }
    p.clicked
}

/// Shows which apps take the other way and which don't. Returns true while dots move.
fn route(u: U, m: &Model, names: &[String], a: R, still: bool) -> bool {
    let (s, t) = (u.s, *u.t);
    let state = m.status.state;
    let (on, failed, empty) = (state == State::On, state == State::Failed, names.is_empty());
    const NODE: f32 = 24.0;
    let (top, bottom, chips) = (a.y + 46.0, a.y + 104.0, a.x + 132.0);
    let mid = (top + bottom) / 2.0;

    let lane = |y: f32| -> Vec<(f32, f32)> {
        let (x0, x1) = (a.x + NODE * 2.0 + 2.0, a.x + 76.0);
        let (c1, c2) = (x0 + 18.0, x1 - 14.0);
        let curve = (0..=20).map(|i| {
            let (k, j) = (i as f32 / 20.0, 1.0 - i as f32 / 20.0);
            let (b0, b1, b2, b3) = (j * j * j, 3.0 * j * j * k, 3.0 * j * k * k, k * k * k);
            (
                b0 * x0 + b1 * c1 + b2 * c2 + b3 * x1,
                (b0 + b1) * mid + (b2 + b3) * y,
            )
        });
        curve
            .chain((1..=12).map(|i| (x1 + (chips - 6.0 - x1) * i as f32 / 12.0, y)))
            .collect()
    };
    s.path(&lane(bottom), 2.0, t.line, false);
    let up = lane(top);
    let part = |from: f32, to: f32| {
        let n = up.len() - 1;
        &up[(from * n as f32) as usize..=((to * n as f32) as usize).max(1)]
    };
    let glow = u.m.ease(hash("lane"), on as u8 as f32, 200.0);
    let c = if failed {
        t.bad
    } else {
        t.accent.alpha(0.45 + 0.55 * glow)
    };
    let mut moving = false;
    if empty {
        up.chunks(2)
            .step_by(2)
            .for_each(|p| s.path(p, 3.0, t.line, false));
    } else if failed {
        s.path(part(0.0, 0.5), 3.0, c, false);
        s.path(part(0.72, 1.0), 3.0, c, false);
    } else if state == State::Starting && !still {
        s.path(part(0.0, (u.m.now * 0.8) % 1.0), 3.0, c, false);
    } else {
        s.path(&up, 3.0 + glow, c, false);
        if on && !m.light() {
            moving = true;
            for i in 0..3 {
                let k = ((if still { 0.16 } else { u.m.now * 0.45 }) + i as f32 / 3.0) % 1.0
                    * (up.len() - 1) as f32;
                let (p, q, f) = (
                    up[k as usize],
                    up[(k as usize + 1).min(up.len() - 1)],
                    k.fract(),
                );
                let (x, y) = (p.0 + (q.0 - p.0) * f, p.1 + (q.1 - p.1) * f);
                s.circle(x, y, 5.0, t.accent);
                s.circle(x, y, 2.5, t.on_accent);
            }
        }
    }

    s.circle(a.x + NODE, mid, NODE, t.quiet);
    s.icon(
        glyph::PC,
        r(a.x, mid - NODE, NODE * 2.0, NODE * 2.0),
        20.0,
        t.on_quiet,
    );
    s.text(
        "This PC",
        r(a.x - 10.0, mid + NODE + 2.0, NODE * 2.0 + 20.0, 18.0),
        SMALL.center(),
        t.text2,
    );

    let how = match m.exit() {
        _ if m.light() => "Unblocked in place".to_string(),
        Some(name) => format!("Through {name}"),
        None => "Through WARP".into(),
    };
    let room = a.right() - chips;
    s.text(
        &how,
        r(chips, top - 37.0, room, 18.0),
        ts(12.0, 600),
        if failed { t.bad } else { t.accent },
    );
    let chip = |x: f32, y: f32, text: &str, fill: Rgba, ink: Rgba, most: f32| {
        let w = (s.measure(text, STRONG, 500.0).0 + 24.0).min(most);
        s.fill(r(x, y - 16.0, w, 32.0), 16.0, fill);
        s.text(text, r(x + 12.0, y - 16.0, w - 23.0, 32.0), STRONG, ink);
        w
    };
    if empty {
        s.text(
            "Pick an app on the Apps tab",
            r(chips, top - 16.0, room, 32.0),
            SMALL,
            t.text2,
        );
    } else {
        let (fill, ink) = (t.soft.mix(t.accent, glow), t.on_soft.mix(t.on_accent, glow));
        let shown = names.len().min(2);
        let more = names.len() - shown;
        let most = (room - if more > 0 { 48.0 } else { 0.0 }) / shown as f32 - 6.0;
        let mut x = chips;
        for n in &names[..shown] {
            x += chip(x, top, n, fill, ink, most) + 6.0;
        }
        if more > 0 {
            chip(x, top, &format!("+{more}"), fill, ink, 60.0);
        }
    }
    let w = chip(chips, bottom, "Everything else", t.raised, t.text2, 200.0);
    s.text(
        "Normal connection",
        r(chips + w + 8.0, bottom - 16.0, room - w - 8.0, 32.0),
        SMALL,
        t.text2,
    );
    moving
}

/// Something needs attention. Returns its height and whether its button was pressed.
fn card(
    u: U,
    a: R,
    g: char,
    title: &str,
    body: &str,
    button: Option<&str>,
    bad: bool,
) -> (f32, bool) {
    let (s, t) = (u.s, *u.t);
    let w = a.w - 64.0;
    let h = s.measure(body, SMALL.wrap(), w).1;
    let tall = 44.0 + h + if button.is_some() { 44.0 } else { 0.0 };
    let (fill, ink, tint) = if bad {
        (t.bad_soft, t.on_bad_soft, t.on_bad_soft)
    } else {
        (t.card, t.text, t.accent)
    };
    s.fill(r(a.x, a.y, a.w, tall), 16.0, fill);
    s.icon(g, r(a.x + 14.0, a.y + 11.0, 24.0, 24.0), 18.0, tint);
    s.text(title, r(a.x + 48.0, a.y + 11.0, w, 22.0), STRONG, ink);
    paragraph(
        u,
        body,
        a.x + 48.0,
        a.y + 33.0,
        w,
        SMALL,
        if bad { ink } else { t.text2 },
    );
    let clicked = button.is_some_and(|b| {
        let bw = u.width(b, false);
        let at = r(a.right() - bw - 10.0, a.y + tall - 44.0, bw, 36.0);
        u.button(b, b, at, if bad { Kind::Text } else { Kind::Soft })
    });
    (tall, clicked)
}

fn status(u: U, m: &Model, apps: usize, a: R) {
    let (s, t) = (u.s, *u.t);
    let (label, c) = match m.status.state {
        State::Off | State::Failed => ("Off", t.edge),
        State::Starting => ("Starting up", t.accent),
        State::On => ("On", t.accent),
        State::Stopping => ("Stopping", t.edge),
    };
    s.fill(a, 16.0, t.card);
    s.circle(a.x + 21.0, a.y + 22.0, 5.0, c);
    s.text(
        label,
        r(a.x + 36.0, a.y + 11.0, 200.0, 22.0),
        STRONG,
        t.text,
    );
    let right = match m.status.since {
        Some(since) => clock(since.elapsed().as_secs()),
        None if apps == 1 => "1 app".into(),
        None => format!("{apps} apps"),
    };
    s.text(
        &right,
        r(a.right() - 136.0, a.y + 11.0, 120.0, 22.0),
        BODY.right(),
        t.text2,
    );
    let more = if m.light() {
        "Mode: Light".to_string()
    } else {
        match (&m.status.country, m.exit()) {
            (Some(c), Some(e)) => format!("Mode: Full  \u{b7}  {e}, comes out in {c}"),
            (Some(c), None) => format!("Mode: Full  \u{b7}  WARP comes out in {c}"),
            (None, Some(e)) => format!("Mode: Full  \u{b7}  Server: {e}"),
            (None, None) => "Mode: Full  \u{b7}  WARP server picked automatically".into(),
        }
    };
    s.text(
        &more,
        r(a.x + 36.0, a.y + 33.0, a.w - 52.0, 20.0),
        SMALL,
        t.text2,
    );
}
fn clock(secs: u64) -> String {
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{check, engine::Status, model::sample, testing::Dir};
    use windows::Win32::UI::WindowsAndMessaging::*;

    fn window() -> HWND {
        unsafe {
            CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP,
                w!("STATIC"),
                None,
                WS_POPUP,
                0,
                0,
                420,
                640,
                None,
                None,
                None,
                None,
            )
            .unwrap()
        }
    }
    fn status(state: State) -> Status {
        Status::new(state)
    }

    #[test]
    fn clicks_reach_what_is_on_top_only() {
        let d = Dir::new("view-clicks");
        let (h, mut m, mut v) = (window(), sample(&d.0), View::new());
        let s = Surface::new(h, 420, 640, 1.0).unwrap();
        v.still = true;
        let click = |v: &mut View, m: &mut Model, x: f32, y: f32| {
            for down in [true, false] {
                (v.input.x, v.input.y, v.input.inside) = (x, y, true);
                if down {
                    v.input.pressed = true
                } else {
                    v.input.released = true
                }
                s.begin();
                v.draw(h, &s, m);
                s.end().unwrap();
            }
        };
        click(&mut v, &mut m, 210.0, 610.0);
        assert_eq!(v.tab, Tab::Apps);
        // The first preset's switch.
        let before = m.settings.presets.len();
        click(&mut v, &mut m, 370.0, 140.0);
        assert_eq!(m.settings.presets.len(), before - 1);
        // Under a sheet the same spot does nothing but close the sheet.
        v.sheet = Some(Sheet::Licenses);
        click(&mut v, &mut m, 370.0, 100.0);
        assert_eq!((m.settings.presets.len(), v.sheet), (before - 1, None));
    }

    /// Pictures of every page: `cargo test shots -- --ignored`, then look in target/shots.
    #[test]
    #[ignore]
    fn shots() {
        let d = Dir::new("view-shots");
        let out = std::path::Path::new("target/shots");
        std::fs::create_dir_all(out).unwrap();
        let k = 1.5;
        let (w, t) = ((SIZE.0 * k) as u32, (SIZE.1 * k) as u32);
        let h = window();
        let s = Surface::new(h, w, t, k).unwrap();
        let shot = |name: &str, scroll: f32, change: &dyn Fn(&mut Model, &mut View)| {
            let (mut m, mut v) = (sample(&d.0), View::new());
            (m.settings.look, m.settings.accent) = (Look::Dark, Some(0x3F6CDB));
            m.settings.custom.clear();
            (v.still, v.front) = (true, true);
            change(&mut m, &mut v);
            let mut px = vec![];
            for n in 0..6 {
                if n == 2 {
                    (v.input.x, v.input.y, v.input.inside, v.input.wheel) =
                        (200.0, 300.0, true, -scroll);
                }
                v.input.inside = v.input.inside && n < 4;
                std::thread::sleep(std::time::Duration::from_millis(25));
                px = s
                    .shot(|| {
                        v.draw(h, &s, &mut m);
                    })
                    .unwrap();
            }
            // A plain BMP, top row first.
            let mut b = b"BM".to_vec();
            for x in [
                54 + px.len() as u32,
                0,
                54,
                40,
                w,
                (t as i32).wrapping_neg() as u32,
                1 | 32 << 16,
                0,
                0,
                0,
                0,
                0,
                0,
            ] {
                b.extend(x.to_le_bytes());
            }
            b.extend(px);
            std::fs::write(out.join(format!("{name}.bmp")), b).unwrap();
        };
        let on = |m: &mut Model| {
            m.status = Status {
                country: Some("NL".into()),
                since: std::time::Instant::now().checked_sub(std::time::Duration::from_secs(754)),
                ..status(State::On)
            }
        };
        let light = |m: &mut Model| m.settings.look = Look::Light;
        shot("home-off", 0.0, &|_, _| {});
        shot("home-starting", 0.0, &|m, _| {
            m.status = status(State::Starting)
        });
        shot("home-on", 0.0, &|m, _| on(m));
        shot("home-on-exit-light", 0.0, &|m, _| {
            light(m);
            on(m);
            m.settings.presets.push("extra".into());
            m.add_site("example.com");
            m.status.exit = Some("NL-FREE#104".into());
        });
        shot("home-on-black", 0.0, &|m, _| {
            on(m);
            (m.settings.pure_black, m.settings.accent) = (true, Some(0x7E57C2));
            m.status.exit = Some("NL-FREE#104".into());
        });
        shot("home-failed", 0.0, &|m, _| {
            m.status = Status { problem: Some("Cloudflare WARP didn't answer. Your provider may block it. Light mode may still work.".into()), ..status(State::Failed) }
        });
        shot("home-empty", 0.0, &|m, _| m.settings.presets.clear());
        shot("apps", 0.0, &|m, v| {
            v.tab = Tab::Apps;
            m.settings.custom.clear();
            m.add_app(std::path::Path::new("mygame.exe"));
            m.add_site("example.com");
            m.add_site("nope");
            v.site = "nope".into();
        });
        shot("apps-added", 0.0, &|m, v| {
            v.tab = Tab::Apps;
            m.add_app(std::path::Path::new("mygame.exe"));
            m.add_site("example.com");
        });
        shot("apps-light", 0.0, &|m, v| {
            v.tab = Tab::Apps;
            light(m);
            on(m);
        });
        shot("settings-1", 0.0, &|_, v| v.tab = Tab::Settings);
        shot("settings-2", 5.0, &|m, v| {
            v.tab = Tab::Settings;
            (m.settings.use_exit, m.settings.exit_name) = (true, Some("NL-FREE#104".into()));
        });
        shot("settings-3", 50.0, &|_, v| v.tab = Tab::Settings);
        shot("settings-exit-light", 0.0, &|m, v| {
            v.tab = Tab::Settings;
            light(m);
            (m.settings.use_exit, m.settings.exit_name) = (true, Some("NL-FREE#104".into()));
            m.server_error = Some("That file isn't a WireGuard config.".into());
        });
        shot("check", 0.0, &|m, v| {
            v.sheet = Some(Sheet::Check);
            let line = |mark, title: &str, detail: &str| check::Line {
                mark,
                title: title.into(),
                detail: detail.into(),
            };
            m.checked = Some(vec![
                line(
                    Mark::Good,
                    "Everyday sites work",
                    "Everything you didn't pick keeps its normal connection.",
                ),
                line(Mark::Good, "discord.com opens", "It answered (200)."),
                line(Mark::Good, "roblox.com opens", "It answered (200)."),
                line(
                    Mark::Good,
                    "WARP works",
                    "The tunnel works and comes out in DE.",
                ),
                line(
                    Mark::Good,
                    "NL-FREE#104 works",
                    "Your picked apps come out in NL.",
                ),
            ]);
        });
        shot("checking", 0.0, &|m, v| {
            v.sheet = Some(Sheet::Check);
            m.checked = None;
        });
        shot("licenses", 0.0, &|_, v| v.sheet = Some(Sheet::Licenses));
        shot("colour", 0.0, &|m, v| {
            v.open(Sheet::Colour, m);
            m.settings.pure_black = true;
        });
    }
}
