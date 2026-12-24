//! Installing and removing SplitPass. The setup file is the program itself with its other files
//! packed behind it: started that way, it puts them in place instead of opening the app.
//!
//! It goes in Program Files, because the app and its engines run as administrator. In a folder
//! that every program can write to, any of them could swap a file and get those rights.
use crate::{
    app::{self, Ev},
    autostart, config,
    gfx::*,
    pack::{self, Pack},
    proc,
    theme::Theme,
    ui::{Input, Kind, Mem, Ui, glyph, hash},
    view::{self, Next},
};
use std::{
    cell::RefCell,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::*,
    System::{Com::*, LibraryLoader::GetModuleHandleW, Registry::*, Threading::*},
    UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};
use windows::core::*;

pub const VERSION: &str = env!("APP_VERSION");
const EXE: &str = "splitpass.exe";
/// Everything in the app folder besides the program.
const PARTS: &[&str] = &["engines", "licenses", "LICENSE", "NOTICE"];
const APPS: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\SplitPass");
const STOPPED: &str =
    "The running SplitPass didn't close. Quit it from its tray icon, then try again.";
type Done<T> = std::result::Result<T, String>;

fn me() -> PathBuf {
    std::env::current_exe().unwrap_or_default()
}
/// Asked from Windows, because anyone can change a variable.
fn known(id: &GUID) -> Done<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).map_err(|e| e.message())?;
        let s = p.to_hstring();
        CoTaskMemFree(Some(p.0 as _));
        Ok(PathBuf::from(s.to_os_string()))
    }
}
fn home() -> Done<PathBuf> {
    Ok(known(&FOLDERID_ProgramFiles)?.join("SplitPass"))
}
fn shortcut() -> Done<PathBuf> {
    Ok(known(&FOLDERID_CommonPrograms)?.join("SplitPass.lnk"))
}
/// Is this copy the installed one?
fn installed() -> bool {
    let there = home().ok().and_then(|h| h.join(EXE).canonicalize().ok());
    there.is_some() && there == me().canonicalize().ok()
}

/// Is this copy a setup file? One that lost its end in a broken download still counts, by its
/// name, so it can say so.
pub fn wanted() -> bool {
    let me = me();
    let name = me.file_stem().map(|n| n.to_string_lossy().to_lowercase());
    pack::present(&me) || name.is_some_and(|n| n.contains("setup"))
}

// ---- the work ----

/// Asks a running copy to disconnect and quit. True if there was one.
fn stop_running() -> Done<bool> {
    let runs = || unsafe {
        match OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, app::LOCK) {
            Ok(m) => {
                let _ = CloseHandle(m);
                true
            }
            Err(_) => false,
        }
    };
    if !runs() {
        return Ok(false);
    }
    // It may still be starting, without a window to talk to.
    let (end, mut asked) = (Instant::now() + Duration::from_secs(25), false);
    while Instant::now() < end {
        asked = asked || app::quit_other();
        std::thread::sleep(Duration::from_millis(100));
        if !runs() {
            return Ok(true);
        }
    }
    Err(STOPPED.into())
}

/// Windows and antivirus programs can hold on to a file for a moment.
fn patient<T>(mut f: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    let mut tries = 0;
    loop {
        match f() {
            Err(e) if tries >= 20 || e.kind() == std::io::ErrorKind::NotFound => return Err(e),
            Err(_) => tries += 1,
            ok => return ok,
        }
        std::thread::sleep(Duration::from_millis(150));
    }
}
fn remove(p: &Path) -> Done<()> {
    let gone = patient(|| {
        if p.is_dir() {
            std::fs::remove_dir_all(p)
        } else {
            std::fs::remove_file(p)
        }
    });
    match gone {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("Windows wouldn't remove {} ({e}).", p.display()))
        }
        _ => Ok(()),
    }
}

/// Puts everything into `home` and returns its size.
pub fn put_files(home: &Path, pack: &Pack) -> Done<u64> {
    // Nothing from an older version stays behind.
    for part in PARTS {
        remove(&home.join(part))?;
    }
    let mut size = 0;
    let program = (EXE.to_string(), &pack.exe);
    let rest = pack.files.iter().map(|(n, d)| (n.clone(), d));
    for (name, data) in rest.chain([program]) {
        let to = home.join(name.replace('/', "\\"));
        patient(|| {
            std::fs::create_dir_all(to.parent().unwrap_or(home))?;
            std::fs::write(&to, data)
        })
        .map_err(|e| format!("Windows wouldn't write {} ({e}).", to.display()))?;
        size += data.len() as u64;
    }
    // An antivirus may take one away as soon as it is there.
    for engine in ["goodbyedpi", "sing-box"] {
        proc::check_files(&home.join("engines"), engine)?;
    }
    Ok(size)
}

fn link(home: &Path) -> Result<()> {
    let at = shortcut().map_err(|e| Error::new(E_FAIL, e))?;
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.SetPath(&HSTRING::from(home.join(EXE).as_path()))?;
        l.SetWorkingDirectory(&HSTRING::from(home))?;
        l.SetDescription(w!("Get blocked apps and games working again"))?;
        l.cast::<IPersistFile>()?
            .Save(&HSTRING::from(at.as_path()), true)
    }
}

/// Show up in Windows' list of installed apps.
fn register(home: &Path, size: u64) -> Done<()> {
    let set = |name: &str, kind: REG_VALUE_TYPE, data: &[u8]| {
        let (name, len) = (HSTRING::from(name), data.len() as u32);
        let e = unsafe {
            RegSetKeyValueW(
                HKEY_LOCAL_MACHINE,
                APPS,
                &name,
                kind.0,
                Some(data.as_ptr() as _),
                len,
            )
        };
        e.ok()
            .map_err(|e| format!("Windows wouldn't list SplitPass as installed ({e})."))
    };
    let exe = home.join(EXE).display().to_string();
    for (name, v) in [
        ("DisplayName", "SplitPass"),
        ("DisplayVersion", VERSION),
        ("Publisher", "Youssef M."),
        ("DisplayIcon", &exe),
        ("InstallLocation", &home.display().to_string()),
        ("UninstallString", &format!("\"{exe}\" --uninstall")),
        (
            "QuietUninstallString",
            &format!("\"{exe}\" --uninstall --silent"),
        ),
        ("URLInfoAbout", env!("CARGO_PKG_REPOSITORY")),
    ] {
        let text: Vec<u8> = v
            .encode_utf16()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect();
        set(name, REG_SZ, &text)?;
    }
    for (name, n) in [
        ("EstimatedSize", (size / 1024) as u32),
        ("NoModify", 1),
        ("NoRepair", 1),
    ] {
        set(name, REG_DWORD, &n.to_le_bytes())?;
    }
    Ok(())
}
fn listed_version() -> Option<String> {
    let (mut b, mut n) = ([0u16; 32], 64u32);
    let r = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            APPS,
            w!("DisplayVersion"),
            RRF_RT_REG_SZ,
            None,
            Some(b.as_mut_ptr() as _),
            Some(&mut n),
        )
    };
    (r == ERROR_SUCCESS)
        .then(|| String::from_utf16_lossy(&b[..(n as usize / 2).saturating_sub(1).min(32)]))
}

/// Installs or updates. `at` hears which step it is on. True if a running copy was closed.
fn install(at: &dyn Fn(usize)) -> Done<bool> {
    at(0);
    // Unpacked first, so a broken download changes nothing.
    let pack = pack::read(&me())?;
    let ran = stop_running()?;
    at(1);
    let home = home()?;
    let size = put_files(&home, &pack)?;
    at(2);
    link(&home).map_err(|e| format!("Windows wouldn't make the shortcut ({}).", e.message()))?;
    at(3);
    register(&home, size)?;
    Ok(ran)
}
/// Undoes what SplitPass changed in Windows. The installed copy takes its files along, and the
/// program itself goes with `remove_program`.
fn uninstall(at: &dyn Fn(usize), wipe: bool) -> Done<()> {
    at(0);
    stop_running()?;
    at(1);
    autostart::disable()?;
    let folder = me().parent().map(Path::to_path_buf).unwrap_or_default();
    proc::close_firewall(&folder.join("engines\\sing-box\\sing-box.exe"));
    at(2);
    if installed() {
        for part in PARTS {
            remove(&folder.join(part))?;
        }
        remove(&shortcut()?)?;
        if wipe {
            remove(&config::data_dir())?;
        }
        unsafe {
            let _ = RegDeleteTreeW(HKEY_LOCAL_MACHINE, APPS);
        }
    }
    Ok(())
}
/// A running program can't delete its own file, so leave that to a command that waits for it.
/// The path goes through the environment, where no character in it means anything.
fn remove_program() {
    let Ok(home) = home() else { return };
    let sys = proc::system_dir();
    let script = "for /l %i in (1,1,30) do @if exist \"%SPLITPASS_EXE%\" \
        (del /f /q \"%SPLITPASS_EXE%\" & \"%SPLITPASS_SYS%\\ping.exe\" -n 2 127.0.0.1 >nul) \
        & rmdir \"%SPLITPASS_HOME%\"";
    let _ = Command::new(sys.join("cmd.exe"))
        .raw_arg(format!("/d /c {script}"))
        .env("SPLITPASS_EXE", home.join(EXE))
        .env("SPLITPASS_HOME", &home)
        .env("SPLITPASS_SYS", &sys)
        .current_dir(&sys)
        .creation_flags(CREATE_NO_WINDOW.0)
        .spawn();
}
fn start_app(hidden: bool) {
    if let Ok(home) = home() {
        let mut c = Command::new(home.join(EXE));
        if hidden {
            c.arg(autostart::TRAY);
        }
        let _ = c.current_dir(home).spawn();
    }
}

/// Runs the setup file, or `--uninstall`. Returns the exit code.
pub fn run(args: &[String]) -> i32 {
    let has = |a: &str| args.iter().any(|x| x == a);
    let gone = has("--uninstall");
    if has("--silent") {
        let quiet = |_: usize| {};
        let done = if gone {
            uninstall(&quiet, false).map(|_| false)
        } else {
            install(&quiet)
        };
        return match done {
            Ok(ran) => {
                if gone && installed() {
                    remove_program();
                } else if ran {
                    start_app(true);
                }
                0
            }
            Err(_) => 1,
        };
    }
    let there = home().is_ok_and(|h| h.join(EXE).exists());
    let job = match (gone, there) {
        (true, _) => Job::Remove,
        (_, true) => Job::Update,
        _ => Job::Install,
    };
    let Ok(s) = show(Setup::new(job, installed(), listed_version())) else {
        return 1;
    };
    if !matches!(s.step, Step::Done) {
        return 1;
    }
    if job == Job::Remove {
        if s.installed {
            remove_program();
        }
    } else if s.open || s.ran {
        start_app(!s.open);
    }
    0
}

// ---- the window ----

const SIZE: (f32, f32) = (420.0, 430.0);
const CLASS: PCWSTR = w!("SplitPassSetupWindow");

#[derive(Clone, Copy, PartialEq)]
enum Job {
    Install,
    Update,
    Remove,
}
enum Step {
    Ask,
    Working,
    Done,
    Failed(String),
}
/// What the worker thread has got to.
#[derive(Default)]
struct Work {
    at: usize,
    end: Option<Done<bool>>,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Act {
    None,
    Start,
    Close,
    Open,
    Minimize,
}

struct Setup {
    job: Job,
    step: Step,
    installed: bool,
    from: Option<String>,
    wipe: bool,
    /// Open the app after closing the window.
    open: bool,
    /// A running copy was closed for this.
    ran: bool,
    work: Option<Arc<Mutex<Work>>>,
    done_at: Option<Instant>,
    theme: Theme,
    mem: Mem,
    input: Input,
    still: bool,
}

impl Setup {
    fn new(job: Job, installed: bool, from: Option<String>) -> Setup {
        Setup {
            job,
            step: Step::Ask,
            installed,
            from,
            wipe: false,
            open: false,
            ran: false,
            work: None,
            done_at: None,
            // In the colours picked in the app, if it was here before.
            theme: Theme::of(&config::load(&config::data_dir().join("settings.json"))),
            mem: Mem::default(),
            input: Input::default(),
            still: !app::animations(),
        }
    }
    fn go(&mut self, step: Step) {
        self.step = step;
        self.mem.start(hash("fade"), 0.0);
        self.mem.leave();
    }
    fn start(&mut self) {
        let w: Arc<Mutex<Work>> = Arc::default();
        self.work = Some(w.clone());
        self.done_at = None;
        self.mem.start(hash("bar"), 0.0);
        self.go(Step::Working);
        let (job, wipe) = (self.job, self.wipe);
        std::thread::spawn(move || {
            let at = |n: usize| {
                w.lock().unwrap().at = n;
                // Long enough to read each step.
                std::thread::sleep(Duration::from_millis(260));
            };
            let end = if job == Job::Remove {
                uninstall(&at, wipe).map(|_| false)
            } else {
                install(&at)
            };
            w.lock().unwrap().end = Some(end);
        });
    }
    /// News from the worker.
    fn listen(&mut self) {
        let end = self
            .work
            .as_ref()
            .and_then(|w| w.lock().unwrap().end.take());
        match end {
            Some(Ok(ran)) => {
                self.ran |= ran;
                self.done_at = Some(Instant::now());
            }
            Some(Err(e)) => {
                self.work = None;
                self.go(Step::Failed(e));
            }
            None => {}
        }
        // Let the bar fill up before saying it's done.
        if self
            .done_at
            .is_some_and(|d| d.elapsed() > Duration::from_millis(450))
        {
            (self.work, self.done_at) = (None, None);
            self.go(Step::Done);
        }
    }
    fn steps(&self) -> &'static [&'static str] {
        match self.job {
            Job::Remove => &[
                "Disconnecting and closing SplitPass",
                "Putting Windows back as it was",
                "Removing its files",
            ],
            _ => &[
                "Getting ready",
                "Copying files",
                "Adding it to the Start menu",
                "Listing it in Installed apps",
            ],
        }
    }
    fn heading(&self) -> (&'static str, String) {
        let short = || "This takes a few seconds.".to_string();
        match (&self.step, self.job) {
            (Step::Ask, Job::Install) => (
                "Install SplitPass",
                format!("Version {VERSION}, about 37 MB"),
            ),
            (Step::Ask, Job::Update) => (
                "Update SplitPass",
                match &self.from {
                    Some(f) if f != VERSION => format!("From version {f} to {VERSION}"),
                    _ => format!("Version {VERSION} is here already. This repairs it."),
                },
            ),
            (Step::Ask, Job::Remove) => ("Remove SplitPass", "Take it off this PC".into()),
            (Step::Working, Job::Install) => ("Installing SplitPass", short()),
            (Step::Working, Job::Update) => ("Updating SplitPass", short()),
            (Step::Working, Job::Remove) => ("Removing SplitPass", short()),
            (Step::Done, Job::Install) => ("SplitPass is installed", format!("Version {VERSION}")),
            (Step::Done, Job::Update) => ("SplitPass is updated", format!("Version {VERSION}")),
            (Step::Done, Job::Remove) => ("SplitPass is removed", "Thanks for trying it.".into()),
            (Step::Failed(_), Job::Install) => {
                ("Couldn't install SplitPass", "You can try again.".into())
            }
            (Step::Failed(_), Job::Update) => {
                ("Couldn't update SplitPass", "You can try again.".into())
            }
            (Step::Failed(_), Job::Remove) => {
                ("Couldn't remove SplitPass", "You can try again.".into())
            }
        }
    }

    fn draw(&mut self, s: &Surface) -> (Next, Act) {
        self.listen();
        let t = self.theme;
        let (mut mem, mut input) = (
            std::mem::take(&mut self.mem),
            std::mem::take(&mut self.input),
        );
        let mut act = Act::None;
        let working = matches!(self.step, Step::Working);
        let mut u = Ui::new(s, &t, &mut mem, &mut input);
        s.fill(r(0.0, 0.0, SIZE.0, SIZE.1), 0.0, t.bg);
        match view::title_bar(&mut u, "SplitPass Setup") {
            Some(Ev::Minimize) => act = Act::Minimize,
            Some(_) if !working => act = Act::Close,
            _ => {}
        }
        let fade =
            u.m.ease(hash("fade"), 1.0, if self.still { 0.0 } else { 240.0 });
        let lift = (1.0 - fade) * 8.0;

        let badge = r(24.0, 64.0, 52.0, 52.0);
        s.fill(badge, 16.0, t.accent);
        view::logo(s, badge.x + 11.0, badge.y + 11.0, 30.0, t.on_accent);
        let (title, sub) = self.heading();
        let wide = SIZE.0 - 92.0 - 24.0;
        s.text(
            title,
            r(92.0, 66.0 + lift, wide, 26.0),
            ts(20.0, 600),
            t.text.fade(fade),
        );
        s.text(
            &sub,
            r(92.0, 92.0 + lift, wide, 22.0),
            BODY,
            t.text2.fade(fade),
        );

        let top = 144.0;
        let row = |n: usize, g: char, text: &str, ink: Rgba| {
            let a = r(24.0, top + lift + n as f32 * 52.0, 36.0, 36.0);
            s.fill(a, 18.0, ink.alpha(0.14 * fade));
            s.icon(g, a, 16.0, ink.fade(fade));
            let w = SIZE.0 - 76.0 - 24.0;
            // Two lines at most here; a long reason for a failure starts level with the icon.
            let h = s.measure(text, BODY.wrap(), w).1;
            let y = if h > 40.0 {
                a.y
            } else {
                a.y + (36.0 - h) / 2.0
            };
            s.text(text, r(76.0, y, w, h), BODY.wrap(), t.text.fade(fade));
        };
        match &self.step {
            Step::Ask => match self.job {
                Job::Install => {
                    row(
                        0,
                        glyph::GAME,
                        "Unblocks only the apps and sites you pick",
                        t.accent,
                    );
                    row(
                        1,
                        glyph::PC,
                        "Goes in Program Files, for everyone on this PC",
                        t.accent,
                    );
                    row(
                        2,
                        glyph::GEAR,
                        "Remove it any time from Windows' installed apps",
                        t.accent,
                    );
                }
                Job::Update => {
                    row(
                        0,
                        glyph::CHECK,
                        "Your apps, settings and server file stay",
                        t.accent,
                    );
                    row(
                        1,
                        glyph::POWER,
                        "If SplitPass is on, it disconnects for a moment",
                        t.accent,
                    );
                }
                Job::Remove => {
                    row(
                        0,
                        glyph::POWER,
                        "It disconnects, and your PC goes back to its normal connection",
                        t.accent,
                    );
                    if self.installed {
                        row(
                            1,
                            glyph::GEAR,
                            "Its settings stay, unless you turn this on:",
                            t.accent,
                        );
                        let a = r(16.0, top + 2.0 * 52.0, SIZE.0 - 32.0, 48.0);
                        s.text(
                            "Also delete its settings and server file",
                            r(76.0, a.y, 260.0, a.h),
                            BODY,
                            t.text.fade(fade),
                        );
                        if u.toggle("wipe", self.wipe, true, a) {
                            self.wipe = !self.wipe;
                        }
                    } else {
                        row(
                            1,
                            glyph::INFO,
                            "This is the portable version, so its folder stays. Delete it yourself after this.",
                            t.accent,
                        );
                    }
                }
            },
            Step::Working => {
                let steps = self.steps();
                let done = self.done_at.is_some();
                let at = self.work.as_ref().map_or(0, |w| w.lock().unwrap().at);
                let to = if done {
                    1.0
                } else {
                    (at as f32 + 0.6) / steps.len() as f32
                };
                let v = u.m.ease(hash("bar"), to, 420.0);
                let bar = r(24.0, top, SIZE.0 - 48.0, 8.0);
                s.fill(bar, 4.0, t.raised);
                s.fill(r(bar.x, bar.y, (bar.w * v).max(8.0), bar.h), 4.0, t.accent);
                for (n, name) in steps.iter().enumerate() {
                    let y = top + 28.0 + n as f32 * 34.0;
                    let dot = r(24.0, y, 24.0, 24.0);
                    let (x, my) = dot.mid();
                    let ink = if done || n < at {
                        s.icon(glyph::CHECK, dot, 14.0, t.good);
                        t.text2
                    } else if n == at {
                        s.circle(x, my, 5.0, t.accent);
                        t.text
                    } else {
                        s.circle(x, my, 4.0, t.raised);
                        t.text2
                    };
                    s.text(name, r(60.0, y, SIZE.0 - 84.0, 24.0), BODY, ink);
                }
            }
            Step::Done if self.job == Job::Remove => {
                row(
                    0,
                    glyph::CHECK,
                    "What it changed in Windows is back as it was",
                    t.good,
                );
                if !self.installed {
                    row(1, glyph::INFO, "You can delete its folder now", t.accent);
                } else if !self.wipe {
                    row(
                        1,
                        glyph::GEAR,
                        "Its settings are kept, in case you install it again",
                        t.accent,
                    );
                }
            }
            Step::Done => {
                row(
                    0,
                    glyph::APPS,
                    "Turn on the apps you want to unblock, then press Connect",
                    t.accent,
                );
                row(
                    1,
                    glyph::PC,
                    "Open it any time from the Start menu",
                    t.accent,
                );
            }
            Step::Failed(e) => row(0, glyph::WARN, e, t.bad),
        }

        if !working {
            let (label, second) = match (&self.step, self.job) {
                (Step::Ask, Job::Install) => ("Install", Some("Cancel")),
                (Step::Ask, Job::Update) => ("Update", Some("Cancel")),
                (Step::Ask, Job::Remove) => ("Remove", Some("Cancel")),
                (Step::Done, Job::Remove) => ("Close", None),
                (Step::Done, _) => ("Open SplitPass", Some("Close")),
                _ => ("Try again", Some("Close")),
            };
            let w = u.width(label, false).max(104.0);
            let main = r(SIZE.0 - 24.0 - w, SIZE.1 - 64.0, w, 40.0);
            if let Some(l) = second {
                let w = u.width(l, false).max(84.0);
                if u.button(
                    "second",
                    l,
                    r(main.x - 8.0 - w, main.y, w, 40.0),
                    Kind::Text,
                ) {
                    act = Act::Close;
                }
            }
            // Enter works without picking the button first.
            if u.button("main", label, main, Kind::Filled) || u.i.take(VK_RETURN) {
                act = match &self.step {
                    Step::Ask | Step::Failed(_) => Act::Start,
                    Step::Done if self.job != Job::Remove => Act::Open,
                    _ => Act::Close,
                };
            }
            if u.i.take(VK_ESCAPE) {
                act = Act::Close;
            }
        }
        u.finish();
        let next = match (mem.busy, mem.wake) {
            (true, _) => Next::Now,
            _ if working => Next::After(33),
            (_, Some(ms)) => Next::After(ms),
            _ => Next::Idle,
        };
        input.end_frame();
        (self.mem, self.input) = (mem, input);
        (next, act)
    }
}

struct Win {
    setup: Setup,
    surface: Option<Surface>,
}
thread_local! {
    static WIN: RefCell<Option<Win>> = const { RefCell::new(None) };
}
fn with<T>(f: impl FnOnce(&mut Win) -> T) -> Option<T> {
    WIN.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

/// Shows the window until it closes, and returns how it went.
fn show(setup: Setup) -> Result<Setup> {
    unsafe {
        let _one = CreateMutexW(None, false, w!("Local\\SplitPass.Setup"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(h) = FindWindowW(CLASS, PCWSTR::null()) {
                let _ = SetForegroundWindow(h);
            }
            return Err(ERROR_ALREADY_EXISTS.into());
        }
        let me: HINSTANCE = GetModuleHandleW(None)?.into();
        let c = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: me,
            lpszClassName: CLASS,
            hIcon: LoadIconW(Some(me), PCWSTR(1 as _)).unwrap_or_default(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassW(&c);
        let h = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_APPWINDOW,
            CLASS,
            w!("SplitPass Setup"),
            WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(me),
            None,
        )?;
        app::place(h, SIZE);
        app::dress(h, &setup.theme);
        WIN.set(Some(Win {
            setup,
            surface: None,
        }));
        let _ = ShowWindow(h, SW_SHOW);
        let _ = SetForegroundWindow(h);
        app::redraw(h);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        WIN.take().map(|w| w.setup).ok_or(Error::from(E_FAIL))
    }
}

fn paint(h: HWND) {
    let k = app::dpi(h);
    let (w, t) = ((SIZE.0 * k) as u32, (SIZE.1 * k) as u32);
    let drawn = with(|a| -> Result<(Next, Act)> {
        if a.surface.is_none() {
            a.surface = Some(Surface::new(h, w, t, k)?);
        }
        let s = a.surface.as_mut().unwrap();
        s.resize(w, t, k)?;
        s.begin();
        let out = a.setup.draw(s);
        match out.1 {
            Act::Start => a.setup.start(),
            Act::Open => a.setup.open = true,
            _ => {}
        }
        if s.end().is_err() {
            // The graphics device went away; make a new one in the next frame.
            a.surface = None;
            return Ok((Next::After(500), out.1));
        }
        Ok(out)
    });
    let (next, act) = match drawn {
        Some(Ok(x)) => x,
        Some(Err(_)) => (Next::After(500), Act::None),
        None => return,
    };
    unsafe {
        match act {
            Act::Close | Act::Open => {
                let _ = DestroyWindow(h);
                return;
            }
            Act::Minimize => {
                let _ = ShowWindow(h, SW_MINIMIZE);
            }
            Act::Start => return app::redraw(h),
            Act::None => {}
        }
        match next {
            Next::Idle => {
                let _ = KillTimer(Some(h), 1);
            }
            Next::Now => app::redraw(h),
            Next::After(ms) => {
                SetTimer(Some(h), 1, ms, None);
            }
        }
    }
}

extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    use windows::Win32::Graphics::Gdi::ValidateRect;
    unsafe {
        match m {
            WM_PAINT => {
                let _ = ValidateRect(Some(h), None);
                paint(h);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_NCHITTEST => return app::drag_area(h, l),
            WM_TIMER => {
                let _ = KillTimer(Some(h), w.0);
                app::redraw(h);
            }
            WM_DPICHANGED => app::rescale(h, w, l, SIZE),
            // Half a setup is worse than a slow one.
            WM_CLOSE => {
                if !with(|a| matches!(a.setup.step, Step::Working)).unwrap_or(false) {
                    let _ = DestroyWindow(h);
                }
            }
            WM_DESTROY => PostQuitMessage(0),
            _ => {
                if with(|a| app::feed(h, m, w, l, &mut a.setup.input)) != Some(true) {
                    return DefWindowProcW(h, m, w, l);
                }
                // Draw right away so a fast click is never lost between two frames.
                if matches!(m, WM_LBUTTONDOWN | WM_LBUTTONUP | WM_KEYDOWN) {
                    paint(h);
                } else {
                    app::redraw(h);
                }
            }
        }
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        config::Settings,
        testing::{Dir, bmp, window},
    };

    #[test]
    fn puts_files_in_place_and_clears_old_ones() {
        let d = Dir::new("setup-put");
        let home = d.0.join("Program Files\\SplitPass");
        std::fs::create_dir_all(home.join("engines\\old")).unwrap();
        std::fs::write(home.join("engines\\old\\old.dll"), "old").unwrap();
        std::fs::write(home.join("mine.txt"), "keep").unwrap();
        let pack = Pack {
            exe: b"program".to_vec(),
            files: vec![("engines/sing-box/sing-box.exe".into(), b"not it".to_vec())],
        };
        // The files land, and engines that aren't the pinned ones are refused.
        assert!(put_files(&home, &pack).is_err());
        assert_eq!(std::fs::read(home.join(EXE)).unwrap(), b"program");
        assert!(home.join("engines\\sing-box\\sing-box.exe").exists());
        assert!(!home.join("engines\\old").exists() && home.join("mine.txt").exists());
        assert!(remove(&home.join("nothing")).is_ok());
    }
    #[test]
    fn knows_its_folders_and_what_it_is() {
        assert!(home().unwrap().ends_with("SplitPass"));
        assert_eq!(
            home().unwrap().parent(),
            Some(Path::new(&std::env::var("ProgramFiles").unwrap()))
        );
        assert!(shortcut().unwrap().parent().unwrap().is_dir());
        assert!(!installed());
    }
    #[test]
    fn a_click_or_enter_starts_it_and_working_cannot_be_closed() {
        let s = Surface::new(window(), 420, 430, 1.0).unwrap();
        let mut v = Setup::new(Job::Install, false, None);
        v.still = true;
        v.draw(&s);
        let click = |v: &mut Setup, x: f32, y: f32| {
            (v.input.x, v.input.y, v.input.inside, v.input.pressed) = (x, y, true, true);
            v.draw(&s);
            v.input.released = true;
            v.draw(&s).1
        };
        assert_eq!(click(&mut v, 340.0, 386.0), Act::Start);
        assert_eq!(click(&mut v, 400.0, 20.0), Act::Close);
        v.input.keys.push((VK_RETURN.0, false, false));
        assert_eq!(v.draw(&s).1, Act::Start);
        v.step = Step::Working;
        assert_eq!(click(&mut v, 400.0, 20.0), Act::None);
        v.input.keys.push((VK_ESCAPE.0, false, false));
        assert_eq!(v.draw(&s).1, Act::None);
    }
    /// Pictures of every step: `cargo test shots -- --ignored`, then look in target/shots.
    #[test]
    #[ignore]
    fn setup_shots() {
        let k = 1.5;
        let (w, t) = ((SIZE.0 * k) as u32, (SIZE.1 * k) as u32);
        let s = Surface::new(window(), w, t, k).unwrap();
        let theme = |dark| {
            Theme::of(&Settings {
                look: if dark {
                    crate::config::Look::Dark
                } else {
                    crate::config::Look::Light
                },
                accent: Some(0x3F6CDB),
                ..Default::default()
            })
        };
        for (name, job, step, inst, dark) in [
            ("install", Job::Install, Step::Ask, false, true),
            ("install-light", Job::Install, Step::Ask, false, false),
            ("working", Job::Install, Step::Working, false, true),
            ("done", Job::Install, Step::Done, false, true),
            ("update", Job::Update, Step::Ask, true, true),
            ("remove", Job::Remove, Step::Ask, true, true),
            ("remove-portable", Job::Remove, Step::Ask, false, false),
            (
                "failed",
                Job::Install,
                Step::Failed(STOPPED.into()),
                false,
                true,
            ),
        ] {
            let mut v = Setup::new(job, inst, Some("0.9".into()));
            (v.step, v.theme, v.still) = (step, theme(dark), true);
            v.work = Some(Arc::new(Mutex::new(Work { at: 2, end: None })));
            let mut px = vec![];
            for _ in 0..40 {
                std::thread::sleep(Duration::from_millis(15));
                px = s
                    .shot(|| {
                        v.draw(&s);
                    })
                    .unwrap();
            }
            bmp(&format!("setup-{name}"), w, t, &px);
        }
    }
}
