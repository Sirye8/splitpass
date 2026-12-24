//! The user's choices, saved as JSON in `%APPDATA%\SplitPass\settings.json`,
//! or in the `data` folder of the portable version.
use crate::targets::{Endpoint, Target};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    /// GoodbyeDPI: websites only, nothing is tunneled.
    Light,
    /// sing-box: the picked apps go through WARP.
    Full,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Look {
    System,
    Light,
    Dark,
}

/// A GoodbyeDPI ready-made method, and how it is saved.
pub const METHODS: &[(&str, &str, &str)] = &[
    ("mode9", "-9", "Standard (-9)"),
    ("mode7", "-7", "Alternative (-7)"),
    ("mode5", "-5", "Compatible (-5)"),
];

#[derive(Clone, PartialEq, Debug)]
pub struct Settings {
    pub mode: Mode,
    /// Index into `METHODS`.
    pub method: usize,
    pub presets: Vec<String>,
    pub custom: Vec<Target>,
    /// The last WARP server that worked.
    pub endpoint: Option<Endpoint>,
    pub look: Look,
    /// Nothing follows the Windows accent.
    pub accent: Option<u32>,
    pub pure_black: bool,
    pub autostart: bool,
    pub close_to_tray: bool,
    pub connect_on_start: bool,
    /// Send the picked apps through the imported server.
    pub use_exit: bool,
    /// Name of the imported server; its keys are kept apart, encrypted.
    pub exit_name: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            mode: Mode::Full,
            method: 0,
            presets: vec![],
            custom: vec![],
            endpoint: None,
            look: Look::System,
            accent: None,
            pure_black: false,
            autostart: false,
            close_to_tray: true,
            connect_on_start: false,
            use_exit: false,
            exit_name: None,
        }
    }
}

/// `#RRGGBB` or `RRGGBB`.
pub fn parse_hex(s: &str) -> Option<u32> {
    let s = s.trim();
    let s = s.strip_prefix('#').unwrap_or(s);
    (s.len() == 6 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| u32::from_str_radix(s, 16).ok())?
}

impl Settings {
    /// Anything missing or not understood falls back to its default, so an older or
    /// hand-edited file never stops the app.
    pub fn from_json(v: &Value) -> Settings {
        let d = Settings::default();
        let flag = |k: &str, d: bool| v[k].as_bool().unwrap_or(d);
        let texts = |k: &str| {
            v[k].as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_string)
        };
        Settings {
            mode: if v["mode"] == "light" {
                Mode::Light
            } else {
                d.mode
            },
            method: METHODS
                .iter()
                .position(|m| v["strategy"] == m.0)
                .unwrap_or(d.method),
            presets: texts("enabledPresets").collect(),
            custom: v["customTargets"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Target::from_json)
                .collect(),
            endpoint: v["endpoint"].as_str().and_then(Endpoint::parse),
            look: match v["theme"].as_str() {
                Some("light") => Look::Light,
                Some("dark") => Look::Dark,
                _ => d.look,
            },
            accent: v["accent"].as_str().and_then(parse_hex),
            pure_black: flag("pureBlack", d.pure_black),
            autostart: flag("autostart", d.autostart),
            close_to_tray: flag("closeToTray", d.close_to_tray),
            connect_on_start: flag("connectOnStart", d.connect_on_start),
            use_exit: flag("useExit", d.use_exit),
            exit_name: v["exitName"].as_str().map(str::to_string),
        }
    }
    pub fn to_json(&self) -> Value {
        let look = match self.look {
            Look::System => "system",
            Look::Light => "light",
            Look::Dark => "dark",
        };
        json!({
            "version": 1,
            "mode": if self.mode == Mode::Light { "light" } else { "full" },
            "strategy": METHODS[self.method].0,
            "enabledPresets": self.presets,
            "customTargets": self.custom.iter().map(Target::to_json).collect::<Vec<_>>(),
            "endpoint": self.endpoint.as_ref().map(Endpoint::to_string),
            "theme": look,
            "accent": self.accent.map(|c| format!("#{c:06X}")),
            "pureBlack": self.pure_black,
            "autostart": self.autostart,
            "closeToTray": self.close_to_tray,
            "connectOnStart": self.connect_on_start,
            "useExit": self.use_exit,
            "exitName": self.exit_name,
        })
    }
    pub fn active(&self, presets: &[Target]) -> Vec<Target> {
        presets
            .iter()
            .filter(|p| self.presets.contains(&p.id))
            .chain(&self.custom)
            .cloned()
            .collect()
    }
}

/// The portable version has `portable.txt` beside it and keeps everything in its own folder.
fn portable(exe: &Path) -> Option<PathBuf> {
    let here = exe.parent()?;
    here.join("portable.txt")
        .exists()
        .then(|| here.join("data"))
}
pub fn data_dir() -> PathBuf {
    if let Some(d) = std::env::current_exe().ok().and_then(|e| portable(&e)) {
        return d;
    }
    std::env::var_os("APPDATA")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join("SplitPass")
}

/// Write beside the file and swap it in, so a crash never leaves half a file.
pub fn write_whole(path: &Path, data: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let temp = path.with_extension("tmp");
    std::fs::write(&temp, data)?;
    std::fs::rename(&temp, path)
}

/// A file that can't be read is kept as `.bad` for support.
pub fn load(path: &Path) -> Settings {
    let Ok(text) = std::fs::read(path) else {
        return Settings::default();
    };
    match serde_json::from_slice::<Value>(&text) {
        Ok(v) if v.is_object() => Settings::from_json(&v),
        _ => {
            let _ = std::fs::rename(path, path.with_extension("json.bad"));
            Settings::default()
        }
    }
}
pub fn save(path: &Path, s: &Settings) -> std::io::Result<()> {
    write_whole(path, format!("{:#}\n", s.to_json()).as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Dir;
    #[test]
    fn a_settings_file_from_the_first_version_still_loads() {
        // Written by the Flutter version of the app.
        let old = json!({
            "version": 1, "mode": "light", "strategy": "mode5", "enabledPresets": ["roblox"],
            "customTargets": [{"id": "custom-1-0", "name": "Game", "processes": ["game.exe"], "domains": []}],
            "endpoint": "162.159.192.1:500", "theme": "dark", "accent": "#00897B", "pureBlack": true,
            "autostart": true, "closeToTray": false, "connectOnStart": true
        });
        let s = Settings::from_json(&old);
        assert_eq!(
            (s.mode, s.method, s.look, s.accent),
            (Mode::Light, 2, Look::Dark, Some(0x00897B))
        );
        assert_eq!(
            (
                s.presets.len(),
                s.custom[0].name.as_str(),
                s.endpoint.unwrap().port
            ),
            (1, "Game", 500)
        );
        assert!(
            s.pure_black && s.autostart && !s.close_to_tray && s.connect_on_start && !s.use_exit
        );
    }
    #[test]
    fn survives_a_round_trip_and_nonsense() {
        let s = Settings {
            use_exit: true,
            exit_name: Some("NL#1".into()),
            accent: Some(0x0000FF),
            ..Default::default()
        };
        assert_eq!(Settings::from_json(&s.to_json()), s);
        let junk = json!({"mode": 3, "strategy": [], "enabledPresets": "x", "customTargets": [1, {"id": "a"}],
            "endpoint": 4, "theme": "pink", "accent": "#12", "pureBlack": "yes"});
        assert_eq!(Settings::from_json(&junk), Settings::default());
    }
    #[test]
    fn the_portable_version_keeps_its_data_beside_it() {
        let d = Dir::new("portable");
        let exe = d.0.join("splitpass.exe");
        assert_eq!(portable(&exe), None);
        std::fs::write(d.0.join("portable.txt"), "").unwrap();
        assert_eq!(portable(&exe), Some(d.0.join("data")));
    }
    #[test]
    fn a_broken_file_is_kept_aside() {
        let d = Dir::new("config");
        let p = d.0.join("settings.json");
        std::fs::write(&p, "{oops").unwrap();
        assert_eq!(load(&p), Settings::default());
        assert!(d.0.join("settings.json.bad").exists() && !p.exists());
        let s = Settings {
            pure_black: true,
            ..Default::default()
        };
        save(&p, &s).unwrap();
        assert_eq!(load(&p), s);
    }
}
