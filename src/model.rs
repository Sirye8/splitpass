//! What the window shows and what its buttons do.
use crate::{
    app::{Ev, post},
    autostart, check,
    config::{self, Mode, Settings},
    engine::{Engine, Profile, State, Status, World},
    exit, net,
    targets::{Target, normalize_domain, normalize_process, presets},
};
use std::path::{Path, PathBuf};

pub struct Model {
    pub settings: Settings,
    pub presets: Vec<Target>,
    pub status: Status,
    pub engine: Engine,
    /// The country of the normal connection.
    pub home: Option<String>,
    /// Results of the connection check; nothing while it runs.
    pub checked: Option<Vec<check::Line>>,
    /// The start-up task is being changed.
    pub task_busy: bool,
    pub task_error: Option<String>,
    pub app_error: Option<&'static str>,
    pub site_error: Option<&'static str>,
    pub server_error: Option<String>,
    /// Couldn't save the settings.
    pub save_error: bool,
    path: PathBuf,
}

const TWICE: &str = "That one is already on the list.";

impl Model {
    pub fn new(path: PathBuf, world: World) -> Model {
        let settings = config::load(&path);
        Model {
            settings,
            presets: presets(),
            engine: Engine::new(world, || post(Ev::Engine)),
            status: Status::new(State::Off),
            home: None,
            checked: None,
            task_busy: false,
            task_error: None,
            app_error: None,
            site_error: None,
            server_error: None,
            save_error: false,
            path,
        }
    }
    pub fn change(&mut self, f: impl FnOnce(&mut Settings)) {
        let mut s = self.settings.clone();
        f(&mut s);
        if s != self.settings {
            self.settings = s;
            self.save_error = config::save(&self.path, &self.settings).is_err();
        }
    }
    pub fn light(&self) -> bool {
        self.settings.mode == Mode::Light
    }
    pub fn active(&self) -> Vec<Target> {
        self.settings.active(&self.presets)
    }
    /// The server abroad that the next connection uses, or the current one does.
    pub fn exit(&self) -> Option<&str> {
        if self.status.state == State::On {
            return self.status.exit.as_deref();
        }
        (!self.light() && self.settings.use_exit)
            .then_some(self.settings.exit_name.as_deref())
            .flatten()
    }
    /// Names of the picked apps the current mode can do something for.
    pub fn routed(&self) -> Vec<String> {
        self.active()
            .into_iter()
            .filter(|t| !self.light() || !t.domains.is_empty())
            .map(|t| t.name)
            .collect()
    }
    /// Why Connect can't be pressed.
    pub fn blocked(&self) -> Option<&'static str> {
        if self.active().is_empty() {
            Some(
                "Turn on Roblox, Discord or your own app on the Apps tab, then come back and connect.",
            )
        } else if self.routed().is_empty() {
            Some("Light mode only helps websites. Add a website, or switch back to full mode.")
        } else {
            None
        }
    }
    pub fn toggle(&mut self) {
        match self.status.state {
            State::On | State::Starting => self.engine.stop(),
            State::Stopping => {}
            State::Off | State::Failed if self.blocked().is_some() => {}
            State::Off | State::Failed => {
                let s = &self.settings;
                self.engine.start(Profile::new(
                    s.mode,
                    s.method,
                    &self.active(),
                    s.endpoint.clone(),
                    s.use_exit,
                ));
            }
        }
        self.status = self.engine.status();
    }
    pub fn set_light(&mut self, light: bool) {
        if self.status.busy() {
            return;
        }
        self.change(|s| s.mode = if light { Mode::Light } else { Mode::Full });
        // An old failure says nothing about the other mode.
        self.engine.stop();
    }
    /// The engine said something new.
    pub fn refresh(&mut self) {
        let was = self.status.state;
        self.status = self.engine.status();
        if self.status.state == State::On && self.status.endpoint.is_some() {
            let e = self.status.endpoint.clone();
            self.change(|s| s.endpoint = e);
        }
        if self.status.state == State::Off && was != State::Off {
            self.learn_home();
        }
    }
    /// Asks where the normal connection comes out. Right only while nothing is tunneled.
    pub fn learn_home(&self) {
        if !self.status.busy() {
            std::thread::spawn(|| {
                if let Some(c) = check::home(&net::get) {
                    post(Ev::Home(c));
                }
            });
        }
    }
    pub fn check(&mut self) {
        self.checked = None;
        let ask = check::Ask {
            sites: self
                .active()
                .iter()
                .filter_map(|t| t.domains.first().cloned())
                .collect(),
            mode: self.settings.mode,
            on: self.status.state == State::On,
            exit: self.exit().map(str::to_string),
            home: self.home.clone(),
        };
        std::thread::spawn(move || post(Ev::Checked(check::run(&ask, &net::get))));
    }

    // ---- apps ----

    pub fn set_preset(&mut self, id: &str, on: bool) {
        self.change(|s| {
            s.presets.retain(|p| p != id);
            if on {
                s.presets.push(id.into());
            }
        });
    }
    pub fn add_app(&mut self, path: &Path) {
        self.app_error = match normalize_process(&path.to_string_lossy()) {
            None => Some("Pick a program that ends in .exe."),
            Some(p)
                if self
                    .settings
                    .custom
                    .iter()
                    .any(|t| t.processes.contains(&p)) =>
            {
                Some(TWICE)
            }
            Some(p) => {
                let name = p.trim_end_matches(".exe");
                let first = name
                    .chars()
                    .next()
                    .map(|c| c.to_uppercase().to_string())
                    .unwrap_or_default();
                let name = first + name.chars().next().map_or("", |c| &name[c.len_utf8()..]);
                self.add(name, vec![p], vec![]);
                None
            }
        };
    }
    /// True when it was added.
    pub fn add_site(&mut self, text: &str) -> bool {
        self.site_error = match normalize_domain(text) {
            None => Some("That doesn't look like a website. Try something like example.com."),
            Some(d) if self.settings.custom.iter().any(|t| t.domains.contains(&d)) => Some(TWICE),
            Some(d) => {
                self.add(d.clone(), vec![], vec![d]);
                None
            }
        };
        self.site_error.is_none()
    }
    fn add(&mut self, name: String, processes: Vec<String>, domains: Vec<String>) {
        // Unique because the same program or site is never on the list twice.
        let id = format!(
            "custom-{}",
            processes.first().or(domains.first()).unwrap_or(&name)
        );
        self.change(|s| {
            s.custom.push(Target {
                id,
                name,
                processes,
                domains,
            })
        });
    }
    pub fn remove(&mut self, id: &str) {
        self.change(|s| s.custom.retain(|t| t.id != id));
    }

    // ---- the server abroad ----

    pub fn import(&mut self, path: PathBuf) {
        // Encrypting may wait on Windows, so not on the window's thread.
        std::thread::spawn(move || post(Ev::Server(exit::import(&path))));
    }
    pub fn imported(&mut self, r: Result<String, String>) {
        match r {
            Ok(name) => {
                self.server_error = None;
                self.change(|s| (s.use_exit, s.exit_name) = (true, Some(name)));
            }
            Err(e) => self.server_error = Some(e),
        }
    }
    pub fn forget_server(&mut self) {
        exit::forget();
        self.server_error = None;
        self.change(|s| (s.use_exit, s.exit_name) = (false, None));
    }

    // ---- start with Windows ----

    pub fn set_autostart(&mut self, on: bool) {
        if !std::mem::replace(&mut self.task_busy, true) {
            self.task_error = None;
            std::thread::spawn(move || {
                post(Ev::Task(
                    on,
                    if on {
                        autostart::enable()
                    } else {
                        autostart::disable()
                    },
                ))
            });
        }
    }
    pub fn autostart_done(&mut self, on: bool, r: Result<(), String>) {
        self.task_busy = false;
        match r {
            Ok(()) => self.change(|s| s.autostart = on),
            Err(e) => self.task_error = Some(e),
        }
    }
}

#[cfg(test)]
pub fn sample(dir: &Path) -> Model {
    let mut m = Model::new(dir.join("settings.json"), World::real());
    m.settings.presets = vec!["roblox".into(), "discord".into()];
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Dir;
    #[test]
    fn apps_and_sites_are_added_once_and_saved() {
        let d = Dir::new("model-add");
        let mut m = sample(&d.0);
        m.add_app(Path::new(r"C:\Games\MyGame.exe"));
        assert_eq!(
            (m.app_error, m.settings.custom[0].name.as_str()),
            (None, "Mygame")
        );
        m.add_app(Path::new(r"D:\other\mygame.EXE"));
        assert_eq!(m.app_error, Some(TWICE));
        m.add_app(Path::new("notes.txt"));
        assert!(m.app_error.unwrap().contains(".exe"));
        assert!(
            m.add_site("https://Example.com/x")
                && !m.add_site("example.com")
                && !m.add_site("nope")
        );
        assert_eq!(config::load(&d.0.join("settings.json")).custom.len(), 2);
        let id = m.settings.custom[0].id.clone();
        m.remove(&id);
        assert_eq!(m.settings.custom[0].name, "example.com");
    }
    #[test]
    fn says_why_connect_is_off() {
        let d = Dir::new("model-blocked");
        let mut m = sample(&d.0);
        assert_eq!(m.blocked(), None);
        m.settings.presets.clear();
        assert!(m.blocked().unwrap().contains("Apps tab"));
        m.toggle();
        assert_eq!(m.status.state, State::Off);
        m.add_app(Path::new("game.exe"));
        assert_eq!(m.blocked(), None);
        m.set_light(true);
        assert!(m.blocked().unwrap().contains("only helps websites"));
    }
    #[test]
    fn importing_a_server_turns_it_on_and_a_bad_file_keeps_the_old_one() {
        let d = Dir::new("model-exit");
        let mut m = sample(&d.0);
        m.imported(Ok("NL#1".into()));
        assert_eq!(m.exit(), Some("NL#1"));
        m.imported(Err("bad".into()));
        assert_eq!(
            (m.exit(), m.server_error.as_deref()),
            (Some("NL#1"), Some("bad"))
        );
        m.set_light(true);
        assert_eq!(m.exit(), None);
    }
}
