//! Turns SplitPass on and off. One thread does everything in order, so the two modes can
//! never overlap: a connection is a function that returns when it is over.
use crate::{
    config::{METHODS, Mode, write_whole},
    exit::{self, Exit},
    net::{self, Card, Reply, Trouble},
    proc::{self, Child, Job},
    relay::Relay,
    singbox::{self, Way},
    targets::{Endpoint, Target, endpoints},
    warp::{self, Identity, Refusal},
};
use std::{
    collections::{BTreeSet, VecDeque},
    net::Ipv4Addr,
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{self, Sender},
    },
    time::{Duration, Instant},
};

/// Everything one connection needs, taken from the settings when it starts.
#[derive(Clone)]
pub struct Profile {
    pub mode: Mode,
    pub method: usize,
    pub processes: Vec<String>,
    pub domains: Vec<String>,
    pub endpoint: Option<Endpoint>,
    pub use_exit: bool,
}
impl Profile {
    /// Sorted, so the same choices always give the same configuration.
    pub fn new(
        mode: Mode,
        method: usize,
        targets: &[Target],
        endpoint: Option<Endpoint>,
        use_exit: bool,
    ) -> Profile {
        let all = |f: fn(&Target) -> &Vec<String>| {
            targets
                .iter()
                .flat_map(f)
                .cloned()
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect()
        };
        Profile {
            mode,
            method,
            processes: all(|t| &t.processes),
            domains: all(|t| &t.domains),
            endpoint,
            use_exit,
        }
    }
    pub fn is_empty(&self) -> bool {
        self.domains.is_empty() && (self.mode == Mode::Light || self.processes.is_empty())
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State {
    Off,
    Starting,
    On,
    Stopping,
    Failed,
}
#[derive(Clone, Debug)]
pub struct Status {
    pub state: State,
    /// Why it failed, in words for the user.
    pub problem: Option<String>,
    pub since: Option<Instant>,
    /// The WARP server in use.
    pub endpoint: Option<Endpoint>,
    /// Where the picked apps come out.
    pub country: Option<String>,
    /// Name of the server abroad, when it is in use.
    pub exit: Option<String>,
}
impl Status {
    pub fn new(state: State) -> Status {
        Status {
            state,
            problem: None,
            since: None,
            endpoint: None,
            country: None,
            exit: None,
        }
    }
    pub fn busy(&self) -> bool {
        !matches!(self.state, State::Off | State::Failed)
    }
}

type Fetch = Arc<dyn Fn(&str, Duration) -> Result<Reply, Trouble> + Send + Sync>;
type Say = Arc<dyn Fn(Option<&str>) + Send + Sync>;

/// The world outside, so tests can bring their own.
pub struct World {
    pub engines: PathBuf,
    pub blacklist: PathBuf,
    pub fetch: Fetch,
    pub launch: Box<dyn Fn(&Job, Say) -> std::io::Result<Child> + Send + Sync>,
    pub cards: Box<dyn Fn() -> Vec<Card> + Send + Sync>,
    pub check: Box<dyn Fn(&str) -> Result<Vec<std::fs::File>, String> + Send + Sync>,
    pub firewall: fn(&Path) -> Result<(), String>,
    pub identity: fn() -> Option<Identity>,
    pub register: fn() -> Result<Identity, Refusal>,
    pub exit: fn() -> Option<Exit>,
    pub admin: fn() -> bool,
    /// Is a GoodbyeDPI running that isn't ours?
    pub other_dpi: fn() -> bool,
    /// Asks the WinDivert driver to stop. True once it is gone.
    pub unload: fn() -> bool,
    /// Every wait is multiplied by this.
    pub pace: f32,
}
impl World {
    pub fn real() -> World {
        let app = std::env::current_exe().unwrap_or_default();
        let engines = app.parent().map(|d| d.join("engines")).unwrap_or_default();
        let folder = engines.clone();
        World {
            engines,
            blacklist: crate::config::data_dir().join("blacklist.txt"),
            fetch: Arc::new(net::get),
            launch: Box::new(Child::start),
            cards: Box::new(net::cards),
            check: Box::new(move |e| proc::check_files(&folder, e)),
            firewall: proc::open_firewall,
            identity: warp::load,
            register: || {
                let me = warp::register()?;
                // Still good for this connection when it can't be saved.
                let _ = warp::save(&me);
                Ok(me)
            },
            exit: exit::load,
            admin: proc::is_admin,
            other_dpi: || {
                proc::service_runs("GoodbyeDPI", false) || proc::is_running("goodbyedpi.exe")
            },
            unload: || {
                !proc::service_runs("WinDivert", false) || !proc::service_runs("WinDivert", true)
            },
            pace: 1.0,
        }
    }
    fn secs(&self, n: u64) -> Duration {
        Duration::from_secs(n).mul_f32(self.pace)
    }
}

struct Shared {
    world: World,
    /// Goes up with every start and stop. Work for an older number gives up.
    turn: Mutex<u64>,
    wake: Condvar,
    status: Mutex<Status>,
    log: Mutex<VecDeque<String>>,
    /// The program that was started last says it is ready.
    ready: AtomicBool,
    changed: Box<dyn Fn() + Send + Sync>,
}
impl Shared {
    fn note(&self, line: &str) {
        let mut l = self.log.lock().unwrap();
        l.push_back(line.to_string());
        while l.len() > 2000 {
            l.pop_front();
        }
    }
    /// Shows `s`, unless something newer was asked for meanwhile.
    fn show(&self, turn: u64, s: Status) {
        let now = self.turn.lock().unwrap();
        if *now != turn {
            return;
        }
        if let Some(p) = &s.problem {
            self.note(p);
        }
        *self.status.lock().unwrap() = s;
        drop(now);
        (self.changed)();
    }
}

enum Cmd {
    Start(u64, Box<Profile>),
    Stop(u64),
    /// Answers once everything is down.
    Quit(Sender<()>),
}

pub struct Engine {
    shared: Arc<Shared>,
    tx: Sender<Cmd>,
}

impl Engine {
    /// `changed` runs on another thread after every change of the status.
    pub fn new(world: World, changed: impl Fn() + Send + Sync + 'static) -> Engine {
        let shared = Arc::new(Shared {
            world,
            turn: Mutex::new(0),
            wake: Condvar::new(),
            status: Mutex::new(Status::new(State::Off)),
            log: Mutex::default(),
            ready: AtomicBool::new(false),
            changed: Box::new(changed),
        });
        let (tx, rx) = mpsc::channel();
        let s = shared.clone();
        std::thread::spawn(move || {
            let mut leftover = None;
            for c in rx {
                match c {
                    Cmd::Start(turn, p) => {
                        let run = Run { s: &s, turn };
                        if run.over() {
                            continue;
                        }
                        let result = if p.mode == Mode::Light {
                            run.light(&p)
                        } else {
                            run.full(&p)
                        };
                        match result {
                            Err(Stop::Problem(why)) => s.show(
                                turn,
                                Status {
                                    problem: Some(why),
                                    ..Status::new(State::Failed)
                                },
                            ),
                            Err(Stop::Asked(l)) => leftover = l,
                            Ok(never) => match never {},
                        }
                    }
                    Cmd::Stop(turn) => {
                        let state = if leftover.is_some() {
                            State::Failed
                        } else {
                            State::Off
                        };
                        s.show(
                            turn,
                            Status {
                                problem: leftover.take(),
                                ..Status::new(state)
                            },
                        );
                    }
                    Cmd::Quit(done) => {
                        let _ = done.send(());
                        return;
                    }
                }
            }
        });
        Engine { shared, tx }
    }
    fn next(&self, show: Option<State>) -> u64 {
        let mut t = self.shared.turn.lock().unwrap();
        *t += 1;
        let turn = *t;
        if let Some(state) = show {
            *self.shared.status.lock().unwrap() = Status::new(state);
        }
        drop(t);
        self.shared.wake.notify_all();
        (self.shared.changed)();
        turn
    }
    pub fn start(&self, p: Profile) {
        if !self.status().busy() {
            let turn = self.next(Some(State::Starting));
            let _ = self.tx.send(Cmd::Start(turn, Box::new(p)));
        }
    }
    pub fn stop(&self) {
        let state = self.status().state;
        if !matches!(state, State::Off | State::Stopping) {
            let turn = self.next((state != State::Failed).then_some(State::Stopping));
            let _ = self.tx.send(Cmd::Stop(turn));
        }
    }
    /// Takes everything down and waits for it, but not forever.
    pub fn quit(&self) {
        self.next(None);
        let (tx, rx) = mpsc::channel();
        if self.tx.send(Cmd::Quit(tx)).is_ok() {
            let _ = rx.recv_timeout(Duration::from_secs(12));
        }
    }
    pub fn status(&self) -> Status {
        self.shared.status.lock().unwrap().clone()
    }
    pub fn log(&self) -> Vec<String> {
        self.shared.log.lock().unwrap().iter().cloned().collect()
    }
}

/// Why a connection ended.
enum Stop {
    /// The user stopped it. Holds what stayed behind, if anything.
    Asked(Option<String>),
    Problem(String),
}
impl From<String> for Stop {
    fn from(s: String) -> Self {
        Stop::Problem(s)
    }
}
impl From<&str> for Stop {
    fn from(s: &str) -> Self {
        Stop::Problem(s.into())
    }
}
/// Connections only end with a `Stop`.
enum Never {}

enum Woke {
    Time,
    Died(i32),
    Over,
}

const NOT_ADMIN: &str = "SplitPass needs to run as administrator, because both modes use a network driver. Close it, \
    then right-click splitpass.exe and choose \"Run as administrator\".";
const NO_WARP: &str = "None of the WARP servers answered. Your network may block WARP. Try light mode, or try again on another network.";
const NO_EXIT_FILE: &str =
    "The saved server file can't be read on this PC. Import it again in Settings.";
const EXIT_SILENT: &str = "Your own server didn't answer. A new file can take a few minutes to start working, and a free account \
    allows one connection at a time. If it keeps failing, import a new file in Settings.";
const OFFLINE: &str =
    "This PC isn't connected to a network. Connect to Wi-Fi or plug in the cable, then try again.";

/// One connection, from start to stop.
struct Run<'a> {
    s: &'a Arc<Shared>,
    turn: u64,
}
impl Run<'_> {
    fn over(&self) -> bool {
        *self.s.turn.lock().unwrap() != self.turn
    }
    fn secs(&self, n: u64) -> Duration {
        self.s.world.secs(n)
    }
    /// Waits, but not past a stop or the end of the program.
    fn wait(&self, d: Duration, child: Option<&mut Child>) -> Woke {
        let end = Instant::now() + d;
        let mut child = child;
        let mut turn = self.s.turn.lock().unwrap();
        loop {
            if *turn != self.turn {
                return Woke::Over;
            }
            if let Some(code) = child.as_mut().and_then(|c| c.exited()) {
                return Woke::Died(code);
            }
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Woke::Time;
            }
            turn = self.s.wake.wait_timeout(turn, left).unwrap().0;
        }
    }
    fn nap(&self, d: Duration) -> Result<(), Stop> {
        if let Woke::Over = self.wait(d, None) {
            Err(Stop::Asked(None))
        } else {
            Ok(())
        }
    }
    /// Runs something slow on the side, so a stop doesn't have to wait for it.
    fn aside<T: Send + 'static>(&self, f: impl FnOnce() -> T + Send + 'static) -> Result<T, Stop> {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || tx.send(f()));
        loop {
            match rx.recv_timeout(Duration::from_millis(50)) {
                Ok(v) => return Ok(v),
                Err(mpsc::RecvTimeoutError::Timeout) if !self.over() => {}
                Err(mpsc::RecvTimeoutError::Timeout) => return Err(Stop::Asked(None)),
                Err(_) => return Err("Something went wrong while connecting. Try again.".into()),
            }
        }
    }
    fn fetch(&self, url: &'static str, timeout: Duration) -> Result<Option<String>, Stop> {
        let f = self.s.world.fetch.clone();
        let r = self.aside(move || f(url, timeout))?;
        Ok(r.ok().filter(|r| r.status == 200).map(|r| r.body))
    }
    fn launch(&self, job: &Job) -> Result<Child, Stop> {
        self.s.ready.store(false, Relaxed);
        let s = self.s.clone();
        let say: Say = Arc::new(move |line| match line {
            Some(l) => {
                if l.contains("sing-box started") {
                    s.ready.store(true, Relaxed);
                }
                s.note(l);
            }
            None => {
                let _turn = s.turn.lock().unwrap();
                s.wake.notify_all();
            }
        });
        (self.s.world.launch)(job, say).map_err(|e| self.explain(&e.to_string()).into())
    }
    fn adapter_busy(&self) -> bool {
        let l = self.s.log.lock().unwrap();
        l.iter()
            .rev()
            .take(40)
            .any(|l| l.contains("configure tun interface") && l.contains("Element not found"))
    }
    fn explain(&self, reason: &str) -> String {
        let l = self.s.log.lock().unwrap();
        explain(l.iter().rev().take(40).map(String::as_str).chain([reason]))
    }
    fn say_on(&self, s: Status) {
        self.s.show(
            self.turn,
            Status {
                state: State::On,
                since: Some(Instant::now()),
                ..s
            },
        );
    }

    // ---- light mode ----

    fn light(&self, p: &Profile) -> Result<Never, Stop> {
        if p.domains.is_empty() {
            return Err("Light mode needs at least one website. Turn on a preset or add a site on the Apps tab.".into());
        }
        let mut retry = Retry::default();
        loop {
            let mut dpi = Dpi::start(self, p.method, &p.domains)?;
            self.say_on(Status::new(State::On));
            let up = Instant::now();
            let code = loop {
                match self.wait(Duration::from_secs(3600), Some(&mut dpi.child)) {
                    Woke::Time => {}
                    Woke::Over => return Err(Stop::Asked(None)),
                    Woke::Died(code) => break code,
                }
            };
            drop(dpi);
            self.again(&mut retry, up, code, "GoodbyeDPI")?;
        }
    }

    /// After an unexpected end: wait a moment and go on, or give up.
    fn again(&self, r: &mut Retry, up: Instant, code: i32, name: &str) -> Result<(), Stop> {
        self.s.note(&format!("{name} ended with code {code}"));
        if up.elapsed() > self.secs(60) {
            r.0 = 0;
        }
        if r.0 == 3 {
            return Err(self.explain("").into());
        }
        r.0 += 1;
        self.s.note(&format!("Starting it again, try {} of 3", r.0));
        self.s.show(self.turn, Status::new(State::Starting));
        self.nap(self.secs(1 << (r.0 - 1)))
    }

    // ---- full mode ----

    fn full(&self, p: &Profile) -> Result<Never, Stop> {
        let w = &self.s.world;
        if p.is_empty() {
            return Err("Full mode needs at least one app or website. Turn on a preset or add your own on the Apps tab.".into());
        }
        if !(w.admin)() {
            return Err(NOT_ADMIN.into());
        }
        let _files = (w.check)("sing-box")?;
        let (exe, open) = (w.engines.join("sing-box\\sing-box.exe"), w.firewall);
        if let Err(e) = self.aside(move || open(&exe))? {
            self.s.note(&format!(
                "Windows Firewall wouldn't take the rule for sing-box: {e}"
            ));
        }
        let vpns = net::other_vpns(&(w.cards)());
        if !vpns.is_empty() {
            return Err(format!(
                "Another VPN is on ({}). Two VPNs at once break each other: turn the other one off, then connect again. \
                 Light mode doesn't mind it.",
                vpns.join(", ")
            )
            .into());
        }
        // Never fall back to plain WARP on our own: the apps would show the wrong country.
        let exit = if p.use_exit {
            Some((w.exit)().ok_or(NO_EXIT_FILE)?)
        } else {
            None
        };
        let me = self.identity(p)?;
        let mut first = p.endpoint.clone();
        let mut retry = Retry::default();
        loop {
            let mut t = self.connect(p, &me, first.as_ref(), exit.as_ref())?;
            if t.warp {
                first = Some(t.endpoint.clone());
            }
            let on = Status {
                endpoint: t.warp.then(|| t.endpoint.clone()),
                country: t.country.clone(),
                exit: exit.as_ref().map(|e| e.name.clone()),
                ..Status::new(State::On)
            };
            self.say_on(on);
            let up = Instant::now();
            match self.watch(&mut t, exit.is_some()) {
                Err(Stop::Asked(_)) => return Err(Stop::Asked(self.close(t))),
                Err(e) => return Err(e),
                Ok(Some(code)) => {
                    drop(t);
                    self.again(&mut retry, up, code, "sing-box")?;
                }
                Ok(None) => {
                    self.s.show(self.turn, Status::new(State::Starting));
                    self.close(t);
                }
            }
        }
    }

    /// The saved WARP device, or a new one. When the provider blocks the registration,
    /// GoodbyeDPI helps for just as long as that takes.
    fn identity(&self, p: &Profile) -> Result<Identity, Stop> {
        let w = &self.s.world;
        if let Some(me) = (w.identity)() {
            return Ok(me);
        }
        self.s.note("Setting up WARP for the first time");
        let register = w.register;
        let mut r = self.aside(register)?;
        if r.as_ref().err() == Some(&Refusal::Unreachable) {
            self.s
                .note("Cloudflare can't be reached, trying with GoodbyeDPI's help");
            match Dpi::start(self, p.method, &[warp::API_DOMAIN.into()]) {
                Ok(_dpi) => r = self.aside(register)?,
                Err(Stop::Problem(why)) => self.s.note(&why),
                Err(e) => return Err(e),
            }
        }
        r.map_err(|e| match e {
            Refusal::Unreachable => {
                "Couldn't reach Cloudflare to set up WARP. Check that you're online, or switch to light mode.".into()
            }
            Refusal::Rejected(why) => {
                format!("Cloudflare refused to set up WARP ({why}). Try again later, or switch to light mode.").into()
            }
        })
    }

    /// Tries the servers in turn until one works.
    fn connect(
        &self,
        p: &Profile,
        me: &Identity,
        first: Option<&Endpoint>,
        exit: Option<&Exit>,
    ) -> Result<Tunnel, Stop> {
        let card = self.card()?;
        let warps = endpoints(first);
        let Some(e) = exit else {
            for ep in &warps {
                self.s.note(&format!("Trying WARP server {ep}"));
                let mut t = self.open(p, me, ep, Way::Warp, card)?;
                if self.warp_answers(&mut t, singbox::TRACE)? {
                    return Ok(t);
                }
                self.close(t);
            }
            return Err(NO_WARP.into());
        };

        // Straight to the server. WARP carries the heavy downloads next to it, but only when
        // it works: two servers get a chance.
        let heavy = singbox::heavy(&p.processes, &p.domains);
        let tries = if heavy { 2 } else { 0 };
        for (n, ep) in warps.iter().take(tries + 1).enumerate() {
            let with_warp = n < tries;
            self.s.note(&if with_warp {
                format!("Trying your server, with WARP server {ep} for downloads")
            } else {
                "Trying your server on its own".into()
            });
            let relay = Relay::start(card, e.host, &[e.port, 443, 500])
                .map_err(|e| format!("Couldn't set up the connection to your server ({e})."))?;
            let way = Way::Direct(e, relay.at, with_warp);
            let mut t = self.open(p, me, ep, way, card)?;
            t.relays.push(relay);
            // Long enough to try all three of its ports.
            if !self.abroad(&mut t, 17)? {
                self.close(t);
                break;
            }
            if !with_warp {
                return Ok(t);
            }
            if self.warp_answers(&mut t, singbox::WARP_TRACE)? {
                t.warp = true;
                return Ok(t);
            }
            self.close(t);
        }

        self.s
            .note("Your server didn't answer directly, trying through WARP");
        for ep in warps.iter().take(2) {
            let mut t = self.open(p, me, ep, Way::Nested(e), card)?;
            if self.warp_answers(&mut t, singbox::WARP_TRACE)? {
                if self.abroad(&mut t, 15)? {
                    return Ok(t);
                }
                self.close(t);
                break;
            }
            self.close(t);
        }
        Err(EXIT_SILENT.into())
    }
    /// This PC's address. Right after signing in, the network may need a moment.
    fn card(&self) -> Result<Ipv4Addr, Stop> {
        let end = Instant::now() + self.secs(30);
        loop {
            if let Some(a) = net::own_address(&(self.s.world.cards)()) {
                return Ok(a);
            }
            if Instant::now() > end {
                return Err(OFFLINE.into());
            }
            self.nap(self.secs(1))?;
        }
    }
    fn warp_answers(&self, t: &mut Tunnel, url: &'static str) -> Result<bool, Stop> {
        let body = self.probe(t, url, self.secs(10), singbox::says_warp)?;
        if url == singbox::TRACE {
            t.country = body.as_deref().and_then(singbox::country);
        }
        Ok(body.is_some())
    }
    fn abroad(&self, t: &mut Tunnel, secs: u64) -> Result<bool, Stop> {
        let out = |b: &str| !singbox::says_warp(b) && singbox::country(b).is_some();
        let body = self.probe(t, singbox::TRACE, self.secs(secs), out)?;
        t.country = body.as_deref().and_then(singbox::country);
        Ok(body.is_some())
    }

    fn open(
        &self,
        p: &Profile,
        me: &Identity,
        ep: &Endpoint,
        way: Way,
        card: Ipv4Addr,
    ) -> Result<Tunnel, Stop> {
        let mut relays = vec![];
        let mut at = ep.clone();
        if let Some(host) = ep.by_relay() {
            let r = Relay::start(card, host, &[ep.port])
                .map_err(|e| format!("Couldn't set up the connection to WARP ({e})."))?;
            (at.host, at.port) = (r.at.ip().to_string(), r.at.port());
            relays.push(r);
        }
        let job = Job {
            exe: self.s.world.engines.join("sing-box\\sing-box.exe"),
            args: ["run", "-c", "stdin", "--disable-color"]
                .map(String::from)
                .to_vec(),
            // It holds the private keys, so it never touches the disk.
            input: singbox::config(&p.processes, &p.domains, me, &at, way).to_string(),
        };
        let mut child = self.launch(&job)?;
        let mut again = true;
        // Making the adapter takes a slow PC several seconds, and the checks after this
        // only have so much time.
        let end = Instant::now() + self.secs(15);
        let woke = loop {
            let w = self.wait(self.secs(1) / 10, Some(&mut child));
            // Windows may still be busy removing the adapter of the last connection.
            if matches!(w, Woke::Died(_)) && again && self.adapter_busy() {
                again = false;
                self.nap(self.secs(2))?;
                child = self.launch(&job)?;
                continue;
            }
            if !matches!(w, Woke::Time) || self.s.ready.load(Relaxed) || Instant::now() > end {
                break w;
            }
        };
        match woke {
            Woke::Time => Ok(Tunnel {
                child,
                relays,
                card,
                endpoint: ep.clone(),
                warp: matches!(way, Way::Warp | Way::Nested(_)),
                country: None,
            }),
            Woke::Over => {
                self.adapter_gone(child);
                Err(Stop::Asked(None))
            }
            // A bad setting, a missing driver or a clash. Another server won't fix that.
            Woke::Died(code) => Err(self.explain(&format!("exit code {code}")).into()),
        }
    }

    /// Asks `url` until the answer is right or the time is up.
    fn probe(
        &self,
        t: &mut Tunnel,
        url: &'static str,
        time: Duration,
        good: impl Fn(&str) -> bool,
    ) -> Result<Option<String>, Stop> {
        let end = Instant::now() + time;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            let r = self.fetch(url, left.clamp(self.secs(1), self.secs(5)));
            match r {
                Ok(Some(b)) if good(&b) => return Ok(Some(b)),
                Err(e) => return Err(self.asked(e, t)),
                _ => {}
            }
            if Instant::now() >= end {
                return Ok(None);
            }
            match self.wait(self.secs(1), Some(&mut t.child)) {
                Woke::Time => {}
                Woke::Over => return Err(self.asked(Stop::Asked(None), t)),
                Woke::Died(code) => return Err(self.explain(&format!("exit code {code}")).into()),
            }
        }
    }
    /// A stop in the middle of connecting still has to leave nothing behind.
    fn asked(&self, e: Stop, t: &mut Tunnel) -> Stop {
        let Stop::Asked(_) = e else { return e };
        t.child.kill();
        Stop::Asked(self.leftover())
    }

    /// Returns when the tunnel has to be made again: with the exit code when sing-box ended,
    /// with nothing when the network changed or the server went silent.
    fn watch(&self, t: &mut Tunnel, abroad: bool) -> Result<Option<i32>, Stop> {
        let (mut round, mut silent) = (0, 0);
        loop {
            match self.wait(
                self.secs(if t.relays.is_empty() && !abroad {
                    3600
                } else {
                    20
                }),
                Some(&mut t.child),
            ) {
                Woke::Over => return Err(Stop::Asked(None)),
                Woke::Died(code) => return Ok(Some(code)),
                Woke::Time => {}
            }
            // sing-box follows a change by itself, the relays can't.
            if !t.relays.is_empty() {
                let now = net::own_address(&(self.s.world.cards)());
                if now.is_none() {
                    continue;
                }
                if now != Some(t.card) {
                    self.s.note("The network changed, connecting again");
                    return Ok(None);
                }
            }
            if !abroad {
                continue;
            }
            round += 1;
            if silent == 0 && round % 3 != 0 {
                continue;
            }
            if self.fetch(singbox::TRACE, self.secs(8))?.is_some() {
                silent = 0;
                continue;
            }
            silent += 1;
            // When nothing at all works, it is the network, and starting over won't help.
            if silent >= 3 && self.fetch(crate::check::EVERYDAY, self.secs(8))?.is_some() {
                self.s.note("Your server went silent, connecting again");
                return Ok(None);
            }
        }
    }

    /// Stops the tunnel. Says so when something stayed behind.
    fn close(&self, t: Tunnel) -> Option<String> {
        let Tunnel { child, relays, .. } = t;
        drop(relays);
        self.adapter_gone(child)
    }
    fn adapter_gone(&self, child: Child) -> Option<String> {
        if !child.stop() {
            return Some("sing-box didn't stop. Restarting Windows ends it.".into());
        }
        self.leftover()
    }
    fn leftover(&self) -> Option<String> {
        // Windows removes the adapter by itself, a moment after sing-box is gone.
        let end = Instant::now() + self.secs(3);
        while (self.s.world.cards)()
            .iter()
            .any(|c| c.name == singbox::ADAPTER)
        {
            if Instant::now() > end {
                return Some("SplitPass is off, but its network adapter is still there. Restarting Windows removes it.".into());
            }
            std::thread::sleep(self.secs(1) / 5);
        }
        None
    }
}

/// Unexpected ends in a row.
#[derive(Default)]
struct Retry(u32);

struct Tunnel {
    child: Child,
    /// They sit on the address of one network card.
    relays: Vec<Relay>,
    card: Ipv4Addr,
    endpoint: Endpoint,
    /// The WARP server was seen working, so it is worth remembering.
    warp: bool,
    country: Option<String>,
}
/// GoodbyeDPI while it runs. It splits up the start of a secure connection, so the
/// provider's filter can't read which site is being opened. Only the listed sites are touched.
struct Dpi<'a> {
    child: Child,
    s: &'a Shared,
    _files: Vec<std::fs::File>,
}
impl<'a> Dpi<'a> {
    fn start(run: &Run<'a>, method: usize, domains: &[String]) -> Result<Dpi<'a>, Stop> {
        let w = &run.s.world;
        if !(w.admin)() {
            return Err(NOT_ADMIN.into());
        }
        let files = (w.check)("goodbyedpi")?;
        if (w.other_dpi)() {
            return Err("Another copy of GoodbyeDPI is already running, maybe as a Windows service. Stop it first: two of them \
                break each other."
                .into());
        }
        let cant = |e| format!("Couldn't save the list of sites ({e}).");
        // One site per line; its subdomains count too.
        write_whole(&w.blacklist, format!("{}\n", domains.join("\n")).as_bytes()).map_err(cant)?;
        let job = Job {
            exe: w.engines.join("goodbyedpi\\goodbyedpi.exe"),
            args: dpi_args(method, &w.blacklist.to_string_lossy()),
            input: String::new(),
        };
        let mut child = run.launch(&job)?;
        match run.wait(run.secs(2), Some(&mut child)) {
            Woke::Time => Ok(Dpi {
                child,
                s: run.s,
                _files: files,
            }),
            Woke::Over => {
                drop(Dpi {
                    child,
                    s: run.s,
                    _files: files,
                });
                Err(Stop::Asked(None))
            }
            Woke::Died(code) => Err(run.explain(&format!("exit code {code}")).into()),
        }
    }
}
impl Drop for Dpi<'_> {
    /// WinDivert, its driver, stays loaded until someone stops it. It does nothing by itself,
    /// so this only tidies up.
    fn drop(&mut self) {
        self.child.kill();
        let w = &self.s.world;
        if (w.other_dpi)() {
            return self
                .s
                .note("WinDivert stays loaded because another GoodbyeDPI uses it");
        }
        let end = Instant::now() + w.secs(3);
        while !(w.unload)() {
            if Instant::now() > end {
                return self.s.note("The WinDivert driver is still loaded. It does nothing on its own and goes away when Windows restarts.");
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}
/// Plain DNS goes to Cloudflare, so a false answer from the provider can't send apps astray.
fn dpi_args(method: usize, blacklist: &str) -> Vec<String> {
    let dns = [
        "--dns-addr",
        "1.1.1.1",
        "--dns-port",
        "53",
        "--dnsv6-addr",
        "2606:4700:4700::1111",
        "--dnsv6-port",
        "53",
    ];
    [METHODS[method].1, "--blacklist", blacklist]
        .into_iter()
        .chain(dns)
        .map(String::from)
        .collect()
}

/// Turns what an engine printed before it ended into something to act on.
fn explain<'a>(lines: impl Iterator<Item = &'a str>) -> String {
    let text = lines.collect::<Vec<_>>().join("\n").to_lowercase();
    let says = |all: &[&str]| all.iter().any(|w| text.contains(w));
    if says(&["access is denied", "requires elevation", "os error 740"]) {
        return NOT_ADMIN.into();
    }
    if says(&["windivert"]) && says(&["in use", "error 87", "error 577", "error 1275"]) {
        return "The WinDivert driver is busy or blocked. Close other tools that use it (such as another GoodbyeDPI or zapret), \
            or restart Windows."
            .into();
    }
    if says(&["wintun", "configure tun", "create tun", "tun interface"]) {
        return "Windows wouldn't create the tunnel adapter. Close other VPN apps and try again. If it keeps happening, restart Windows.".into();
    }
    if says(&[
        "only one usage of each socket address",
        "address already in use",
    ]) {
        return "Another program is using a network port SplitPass needs. Close other VPN or proxy apps and try again.".into();
    }
    if says(&["decode config", "unmarshal", "unknown field"]) {
        return "The tunnel settings were rejected. Please report this with the logs from Settings.".into();
    }
    "The connection stopped unexpectedly. Try again, or switch mode. The logs in Settings show what happened.".into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{secret, testing::Dir};
    use serde_json::Value;
    use std::sync::atomic::{AtomicU32, Ordering::SeqCst};

    /// Remembers what was started and answers like the internet would.
    #[derive(Default)]
    struct Fake {
        /// The settings each sing-box got, or the arguments of each GoodbyeDPI.
        started: Mutex<Vec<Value>>,
        /// The page for an address, given the settings in use.
        web: Mutex<Option<fn(&str, &Value) -> Option<String>>>,
        /// Programs end right away while this is above zero.
        crash: AtomicU32,
        /// Programs run for only a second.
        short: AtomicBool,
        say: Mutex<&'static str>,
        cards: Mutex<Vec<Card>>,
        stuck: AtomicBool,
    }
    struct Rig {
        fake: Arc<Fake>,
        engine: Engine,
        seen: Arc<Mutex<Vec<State>>>,
        dir: Dir,
    }
    fn wifi(ip: &str) -> Card {
        Card {
            name: "Wi-Fi".into(),
            v4: ip.parse().ok(),
            gateway: true,
            metric: 1,
        }
    }
    fn rig(
        name: &str,
        web: fn(&str, &Value) -> Option<String>,
        change: impl FnOnce(&mut World),
    ) -> Rig {
        let dir = Dir::new(&format!("engine-{name}"));
        let fake = Arc::new(Fake::default());
        *fake.web.lock().unwrap() = Some(web);
        *fake.cards.lock().unwrap() = vec![wifi("127.0.0.1")];
        let (f1, f2, f3) = (fake.clone(), fake.clone(), fake.clone());
        let mut w = World {
            engines: dir.0.clone(),
            blacklist: dir.0.join("blacklist.txt"),
            fetch: Arc::new(move |url, _| {
                let now = f1
                    .started
                    .lock()
                    .unwrap()
                    .last()
                    .cloned()
                    .unwrap_or_default();
                let web = f1.web.lock().unwrap().unwrap();
                web(url, &now)
                    .map(|body| Reply { status: 200, body })
                    .ok_or(Trouble::Timeout)
            }),
            launch: Box::new(move |job, say| {
                let v: Value =
                    serde_json::from_str(&job.input).unwrap_or_else(|_| job.args.clone().into());
                f2.started.lock().unwrap().push(v);
                let crash = f2.crash.load(SeqCst) > 0;
                say(Some(*f2.say.lock().unwrap()));
                if !crash {
                    say(Some("INFO[0000] sing-box started (0.10s)"));
                }
                if crash {
                    f2.crash.fetch_sub(1, SeqCst);
                }
                let ping = PathBuf::from(std::env::var_os("SystemRoot").unwrap())
                    .join("System32\\ping.exe");
                let short = f2.short.load(SeqCst);
                let args = if crash {
                    "-n 1 127.0.0.1"
                } else if short {
                    "-n 2 127.0.0.1"
                } else {
                    "-n 60 127.0.0.1"
                };
                Child::start(
                    &Job {
                        exe: ping,
                        args: args.split(' ').map(Into::into).collect(),
                        input: String::new(),
                    },
                    say,
                )
            }),
            cards: Box::new(move || {
                let mut c = f3.cards.lock().unwrap().clone();
                if f3.stuck.load(SeqCst) {
                    c.push(Card {
                        name: singbox::ADAPTER.into(),
                        ..wifi("172.19.0.1")
                    });
                }
                c
            }),
            check: Box::new(|_| Ok(vec![])),
            firewall: |_| Ok(()),
            identity: || Some(warp::sample()),
            register: || Err(Refusal::Unreachable),
            exit: || Some(exit::sample()),
            admin: || true,
            other_dpi: || false,
            unload: || true,
            pace: 0.1,
        };
        change(&mut w);
        let seen = Arc::new(Mutex::new(vec![]));
        let slot: Arc<Mutex<Option<Arc<Shared>>>> = Arc::default();
        let (s, l) = (seen.clone(), slot.clone());
        let engine = Engine::new(w, move || {
            if let Some(e) = &*l.lock().unwrap() {
                s.lock().unwrap().push(e.status.lock().unwrap().state);
            }
        });
        *slot.lock().unwrap() = Some(engine.shared.clone());
        Rig {
            fake,
            engine,
            seen,
            dir,
        }
    }
    impl Rig {
        fn until(&self, want: State) -> Status {
            let t = Instant::now();
            loop {
                let s = self.engine.status();
                if s.state == want {
                    return s;
                }
                assert!(
                    t.elapsed().as_secs() < 20,
                    "still {s:?}, wanted {want:?}: {:#?}",
                    self.engine.log()
                );
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        fn started(&self) -> Vec<Value> {
            self.fake.started.lock().unwrap().clone()
        }
    }
    impl Drop for Rig {
        fn drop(&mut self) {
            self.engine.quit();
        }
    }
    fn profile(mode: Mode, abroad: bool) -> Profile {
        let t = Target {
            id: "a".into(),
            name: "A".into(),
            processes: vec!["game.exe".into()],
            domains: vec!["game.com".into()],
        };
        Profile::new(mode, 0, &[t], None, abroad)
    }
    fn all_good(url: &str, now: &Value) -> Option<String> {
        let abroad = now["endpoints"].as_array().is_some_and(|e| e.len() > 1);
        let out = abroad && url == singbox::TRACE;
        Some(
            if out {
                "loc=NL\nwarp=off\n"
            } else {
                "loc=BR\nwarp=on\n"
            }
            .into(),
        )
    }
    fn host(v: &Value) -> String {
        v["endpoints"][0]["peers"][0]["address"]
            .as_str()
            .unwrap()
            .into()
    }
    fn port(v: &Value) -> u64 {
        v["endpoints"][0]["peers"][0]["port"].as_u64().unwrap()
    }

    #[test]
    fn full_mode_moves_on_to_a_server_that_answers() {
        let r = rig(
            "next",
            |_, now| (port(now) == 500).then(|| "loc=BR\nwarp=on\n".into()),
            |_| {},
        );
        r.engine.start(profile(Mode::Full, false));
        let s = r.until(State::On);
        assert_eq!(
            (s.endpoint.unwrap().port, s.country.as_deref(), s.exit),
            (500, Some("BR"), None)
        );
        assert_eq!(
            r.started().iter().skip(2).map(port).collect::<Vec<_>>(),
            [2408, 500]
        );
        r.engine.stop();
        r.until(State::Off);
        assert_eq!(
            *r.seen.lock().unwrap(),
            [State::Starting, State::On, State::Stopping, State::Off]
        );
    }
    #[test]
    fn says_when_no_server_answers() {
        let r = rig("none", |_, _| None, |_| {});
        r.engine.start(profile(Mode::Full, false));
        assert_eq!(r.until(State::Failed).problem.as_deref(), Some(NO_WARP));
        // The first two through the relay.
        let hosts: Vec<_> = r.started().iter().map(host).collect();
        assert_eq!(
            (hosts.len(), &hosts[1][..], &hosts[3][..]),
            (7, "127.0.0.1", "162.159.192.1")
        );
        // Trying again from a failure works.
        *r.fake.web.lock().unwrap() = Some(all_good);
        r.engine.start(profile(Mode::Full, false));
        r.until(State::On);
    }
    #[test]
    fn goes_abroad_directly_through_the_relay() {
        let r = rig("direct", all_good, |_| {});
        r.engine.start(profile(Mode::Full, true));
        let s = r.until(State::On);
        assert_eq!(
            (s.exit.as_deref(), s.country.as_deref()),
            (Some("NL-FREE#104"), Some("NL"))
        );
        let all = r.started();
        let e = &all[0]["endpoints"][1];
        assert_eq!(
            (
                all.len(),
                e["peers"][0]["address"].as_str(),
                e.get("detour")
            ),
            (1, Some("127.0.0.1"), None)
        );
        // Moving to another network makes a new connection from the new address.
        *r.fake.cards.lock().unwrap() = vec![wifi("127.0.0.2")];
        let t = Instant::now();
        while r.started().len() < 2 {
            assert!(t.elapsed().as_secs() < 10);
            std::thread::sleep(Duration::from_millis(10));
        }
        r.until(State::On);
        assert_eq!(
            r.started()[1]["endpoints"][1]["peers"][0]["address"],
            "127.0.0.2"
        );
    }
    #[test]
    fn own_server_works_without_warp() {
        let r = rig(
            "no-warp",
            |url, now| all_good(url, now).filter(|_| url != singbox::WARP_TRACE),
            |_| {},
        );
        let mut p = profile(Mode::Full, true);
        p.domains.push("rbxcdn.com".into());
        r.engine.start(p);
        assert_eq!(r.until(State::On).country.as_deref(), Some("NL"));
        let all = r.started();
        assert_eq!(all.len(), 3);
        assert!(
            !all[2]["route"]["rules"]
                .to_string()
                .contains(r#""domain_suffix":["rbxcdn.com"]"#)
        );
        // A PC that is just waking up has no address for a moment.
        let r = rig("waking", all_good, |_| {});
        let up = std::mem::take(&mut *r.fake.cards.lock().unwrap());
        r.engine.start(profile(Mode::Full, false));
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(r.engine.status().state, State::Starting);
        *r.fake.cards.lock().unwrap() = up;
        r.until(State::On);
    }
    #[test]
    fn goes_abroad_inside_warp_when_the_direct_way_is_blocked() {
        fn web(url: &str, now: &Value) -> Option<String> {
            let nested = now["endpoints"][1]["detour"] == "warp";
            if url == singbox::TRACE && !nested {
                None
            } else {
                all_good(url, now)
            }
        }
        let r = rig("nested", web, |_| {});
        r.engine.start(profile(Mode::Full, true));
        r.until(State::On);
        assert_eq!(r.started().len(), 2);
    }
    #[test]
    fn never_settles_for_warp_when_abroad_was_asked_for() {
        let r = rig("strict", |_, _| Some("loc=BR\nwarp=on\n".into()), |_| {});
        r.engine.start(profile(Mode::Full, true));
        assert_eq!(r.until(State::Failed).problem.as_deref(), Some(EXIT_SILENT));
        let r = rig("unreadable", all_good, |w| w.exit = || None);
        r.engine.start(profile(Mode::Full, true));
        assert_eq!(
            r.until(State::Failed).problem.as_deref(),
            Some(NO_EXIT_FILE)
        );
        assert!(r.started().is_empty());
    }
    #[test]
    fn a_stop_wins_at_any_moment() {
        let r = rig("stop", |_, _| None, |w| w.pace = 1.0);
        for wait in [0, 30, 1200] {
            r.engine.start(profile(Mode::Full, false));
            std::thread::sleep(Duration::from_millis(wait));
            let t = Instant::now();
            r.engine.stop();
            r.until(State::Off);
            assert!(t.elapsed().as_secs() < 2, "took {:?}", t.elapsed());
        }
    }
    #[test]
    fn restarts_three_times_and_then_gives_up() {
        let r = rig("restart", all_good, |_| {});
        r.fake.short.store(true, SeqCst);
        r.engine.start(profile(Mode::Full, false));
        assert!(
            r.until(State::Failed)
                .problem
                .unwrap()
                .contains("unexpectedly")
        );
        assert_eq!(r.started().len(), 4);
        assert_eq!(
            r.seen
                .lock()
                .unwrap()
                .iter()
                .filter(|s| **s == State::On)
                .count(),
            4
        );
    }
    #[test]
    fn a_crash_while_starting_is_explained() {
        let r = rig("crash", all_good, |w| w.pace = 1.0);
        *r.fake.say.lock().unwrap() = "FATAL configure tun interface: something";
        r.fake.crash.store(1, SeqCst);
        // Ends while it is still starting: another try wouldn't help.
        r.engine.start(profile(Mode::Full, false));
        assert!(
            r.until(State::Failed)
                .problem
                .unwrap()
                .contains("tunnel adapter")
        );
        assert_eq!(r.started().len(), 1);
        let r = rig("busy", all_good, |_| {});
        *r.fake.say.lock().unwrap() =
            "FATAL configure tun interface: set ipv4 address: Element not found.";
        r.fake.crash.store(1, SeqCst);
        r.engine.start(profile(Mode::Full, false));
        r.until(State::On);
        assert_eq!(r.started().len(), 2);
    }
    #[test]
    fn a_leftover_adapter_is_reported() {
        let r = rig("adapter", all_good, |_| {});
        r.engine.start(profile(Mode::Full, false));
        r.until(State::On);
        r.fake.stuck.store(true, SeqCst);
        r.engine.stop();
        assert!(
            r.until(State::Failed)
                .problem
                .unwrap()
                .contains("still there")
        );
    }
    #[test]
    fn light_mode_writes_the_list_and_runs() {
        let r = rig("light", |_, _| None, |_| {});
        r.engine.start(Profile {
            method: 2,
            ..profile(Mode::Light, false)
        });
        r.until(State::On);
        let args = r.started()[0].clone();
        assert_eq!(
            (args[0].as_str(), args[1].as_str(), args[4].as_str()),
            (Some("-5"), Some("--blacklist"), Some("1.1.1.1"))
        );
        assert_eq!(
            std::fs::read_to_string(r.dir.0.join("blacklist.txt")).unwrap(),
            "game.com\n"
        );
    }
    #[test]
    fn refuses_to_start_when_it_cannot_work() {
        let why = |name: &str, mode, change: fn(&mut World)| {
            let r = rig(name, all_good, change);
            r.engine.start(profile(mode, false));
            let p = r.until(State::Failed).problem.unwrap();
            assert!(r.started().is_empty());
            p
        };
        assert_eq!(why("admin1", Mode::Full, |w| w.admin = || false), NOT_ADMIN);
        assert_eq!(
            why("admin2", Mode::Light, |w| w.admin = || false),
            NOT_ADMIN
        );
        assert_eq!(
            why("files", Mode::Full, |w| w.check =
                Box::new(|_| Err("changed".into()))),
            "changed"
        );
        assert!(why("dpi", Mode::Light, |w| w.other_dpi = || true).contains("Another copy"));
        let vpn = |w: &mut World| {
            w.cards = Box::new(|| {
                vec![Card {
                    name: "ProtonVPN".into(),
                    ..wifi("10.2.0.2")
                }]
            })
        };
        assert!(why("vpn", Mode::Full, vpn).contains("ProtonVPN"));
        assert!(
            why("rejected", Mode::Full, |w| {
                w.identity = || None;
                w.register = || Err(Refusal::Rejected("HTTP 429".into()));
            })
            .contains("429")
        );
    }
    #[test]
    fn goodbyedpi_helps_when_registration_is_blocked() {
        static TRIES: AtomicU32 = AtomicU32::new(0);
        let r = rig("help", all_good, |w| {
            w.identity = || None;
            w.register = || {
                if TRIES.fetch_add(1, SeqCst) == 0 {
                    Err(Refusal::Unreachable)
                } else {
                    Ok(warp::sample())
                }
            };
        });
        r.engine.start(profile(Mode::Full, false));
        r.until(State::On);
        let all = r.started();
        assert_eq!(
            (all.len(), all[0][0].as_str(), all[1].is_object()),
            (2, Some("-9"), true)
        );
        assert_eq!(
            std::fs::read_to_string(r.dir.0.join("blacklist.txt")).unwrap(),
            "cloudflareclient.com\n"
        );
    }
    #[test]
    fn keys_never_reach_the_log() {
        let r = rig("log", all_good, |_| {});
        r.engine.start(profile(Mode::Full, true));
        r.until(State::On);
        let log = r.engine.log().join("\n");
        assert!(
            log.contains("Trying your server")
                && !log.contains(&secret::b64(&[1; 32]))
                && !log.contains(&secret::b64(&[7; 32]))
        );
    }
    #[test]
    fn explains_engine_errors() {
        for (said, want) in [
            ("open windivert: error 577", "WinDivert"),
            ("Access is denied.", "administrator"),
            (
                "listen udp: only one usage of each socket address",
                "network port",
            ),
            ("FATAL decode config at stdin", "rejected"),
            ("???", "unexpectedly"),
        ] {
            assert!(explain([said].into_iter()).contains(want), "{said}");
        }
    }

    /// The real thing, for an administrator: the test program copied to a folder with the
    /// engines, named splitpass.exe. `LIVE_CONF` is a WireGuard file, `APPDATA` a spare folder.
    #[test]
    #[ignore]
    fn live() {
        use crate::{check, net, singbox, targets};
        let say = |l: String| println!("{l}");
        let picked: Vec<_> = targets::presets()
            .into_iter()
            .filter(|t| t.id == "roblox")
            .collect();
        // Only the country, never the address.
        let curl = |url: &str| {
            let a = [
                "-s",
                "-m",
                "12",
                "-w",
                "\nstatus=%{http_code} time=%{time_total}",
                url,
            ];
            let o = std::process::Command::new("curl.exe")
                .args(a)
                .output()
                .unwrap();
            let t = String::from_utf8_lossy(&o.stdout).into_owned();
            format!(
                "{:?} {}",
                singbox::country(&t),
                t.lines().last().unwrap_or("")
            )
        };
        let vpn = || net::cards().iter().any(|c| c.name == singbox::ADAPTER);
        let e = Engine::new(World::real(), || {});
        let only = std::env::var("LIVE_ONLY").is_ok();
        let mut modes = if only {
            vec![]
        } else {
            vec![(Mode::Light, false), (Mode::Full, false)]
        };
        if let Some(f) = std::env::var_os("LIVE_CONF") {
            say(format!("import: {:?}", crate::exit::import(f.as_ref())));
            modes.push((Mode::Full, true));
        }
        let mut at = None;
        for (mode, exit) in modes {
            say(format!("== {mode:?}, own server {exit}"));
            let from = Instant::now();
            e.start(Profile::new(mode, 0, &picked, at.clone(), exit));
            while !matches!(e.status().state, State::On | State::Failed)
                && from.elapsed().as_secs() < 90
            {
                std::thread::sleep(Duration::from_millis(50));
            }
            let s = e.status();
            say(format!(
                "{:?} after {:?}, {:?}, exit {:?}, {:?}",
                s.state,
                from.elapsed(),
                s.country,
                s.exit,
                s.problem
            ));
            say(format!(
                "other programs: {}",
                curl("https://cloudflare.com/cdn-cgi/trace")
            ));
            say(format!(
                "roblox.com: {}",
                curl("https://www.roblox.com/robots.txt")
            ));
            at = s.endpoint.clone().or(at);
            let ask = check::Ask {
                sites: vec!["roblox.com".into()],
                mode,
                on: true,
                exit: s.exit,
                home: None,
            };
            for l in check::run(&ask, &net::get) {
                say(format!("  {:?} {}: {}", l.mark, l.title, l.detail));
            }
            let from = Instant::now();
            e.stop();
            while e.status().state != State::Off && from.elapsed().as_secs() < 20 {
                std::thread::sleep(Duration::from_millis(50));
            }
            say(format!(
                "off after {:?}, adapter left {}, driver runs {}",
                from.elapsed(),
                vpn(),
                proc::service_runs("WinDivert", false)
            ));
        }
        e.quit();
        say(e.log().join("\n"));
    }

    /// Which servers answer from here, without the adapter or administrator rights.
    /// `ENGINES` is the engines folder. Uses the saved WARP device and server file.
    #[test]
    #[ignore]
    fn reach() {
        use std::{io::Write, process::*};
        let me = warp::load().unwrap();
        let sing =
            PathBuf::from(std::env::var_os("ENGINES").unwrap()).join("sing-box\\sing-box.exe");
        let run = |name: String, mut v: Value, out: &str, port: u16| {
            v["inbounds"] =
                serde_json::json!([{"type": "mixed", "listen": "127.0.0.1", "listen_port": port}]);
            v["route"]["final"] = out.into();
            v["route"]["rules"] = serde_json::json!([]);
            let mut c = Command::new(&sing)
                .args(["run", "-c", "stdin", "--disable-color"])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap();
            c.stdin
                .take()
                .unwrap()
                .write_all(v.to_string().as_bytes())
                .unwrap();
            let from = Instant::now();
            while std::net::TcpStream::connect(("127.0.0.1", port)).is_err() {
                assert!(from.elapsed().as_secs() < 20, "sing-box didn't start");
                std::thread::sleep(Duration::from_millis(50));
            }
            let proxy = format!("socks5h://127.0.0.1:{port}");
            let mut said = String::new();
            for _ in 0..3 {
                let a = [
                    "-s",
                    "-m",
                    "4",
                    "-x",
                    &proxy,
                    "-w",
                    "\ntime=%{time_total}",
                    singbox::TRACE,
                ];
                let o = Command::new("curl.exe").args(a).output().unwrap();
                let t = String::from_utf8_lossy(&o.stdout);
                said += &format!(
                    " {:?} {}",
                    singbox::country(&t),
                    t.lines().last().unwrap_or("")
                );
            }
            let _ = (c.kill(), c.wait());
            println!("{name}:{said}");
        };
        let none: [String; 0] = [];
        let card = net::own_address(&net::cards()).unwrap();
        let list = std::env::var("SERVERS").unwrap_or("188.114.97.1:2408 162.159.192.1:854".into());
        for (n, ep) in list.split(' ').filter_map(Endpoint::parse).enumerate() {
            let relay = Relay::start(card, ep.host.parse().unwrap(), &[ep.port]).unwrap();
            let at = Endpoint {
                host: relay.at.ip().to_string(),
                port: relay.at.port(),
            };
            let n = 21080 + 2 * n as u16;
            run(
                format!("{ep} plain"),
                singbox::config(&none, &none, &me, &ep, Way::Warp),
                "warp",
                n,
            );
            run(
                format!("{ep} relay"),
                singbox::config(&none, &none, &me, &at, Way::Warp),
                "warp",
                n + 1,
            );
        }
        if let Some(e) = exit::load() {
            let relay = Relay::start(card, e.host, &[e.port, 443, 500]).unwrap();
            let ep = &endpoints(None)[0];
            run(
                "own server".into(),
                singbox::config(&none, &none, &me, ep, Way::Direct(&e, relay.at, true)),
                "exit",
                21090,
            );
        }
    }
}
