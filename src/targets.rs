//! What gets unblocked: the ready-made presets, the user's own apps and sites, and WARP's servers.
use serde_json::{Value, json};
use std::fmt;
use std::net::Ipv4Addr;

/// A named set of apps and sites, such as "Roblox". Light mode uses only the domains.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub id: String,
    pub name: String,
    pub processes: Vec<String>,
    pub domains: Vec<String>,
}

impl Target {
    pub fn is_empty(&self) -> bool {
        self.processes.is_empty() && self.domains.is_empty()
    }
    /// Entries that aren't a valid program or domain are dropped.
    pub fn from_json(v: &Value) -> Option<Target> {
        let text = |k: &str| v[k].as_str().map(str::to_string);
        let list = |k: &str, fix: fn(&str) -> Option<String>| {
            let mut out: Vec<String> = vec![];
            for s in v[k]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .filter_map(fix)
            {
                if !out.contains(&s) {
                    out.push(s);
                }
            }
            out
        };
        let t = Target {
            id: text("id")?,
            name: text("name")?,
            processes: list("processes", normalize_process),
            domains: list("domains", normalize_domain),
        };
        (!t.is_empty()).then_some(t)
    }
    pub fn to_json(&self) -> Value {
        json!({"id": self.id, "name": self.name, "processes": self.processes, "domains": self.domains})
    }
}

/// One JSON file per app. A new preset needs a file and a line here.
const PRESETS: &[&str] = &[
    include_str!("../assets/presets/discord.json"),
    include_str!("../assets/presets/roblox.json"),
];

pub fn presets() -> Vec<Target> {
    PRESETS
        .iter()
        .filter_map(|p| Target::from_json(&serde_json::from_str(p).ok()?))
        .collect()
}

/// A program's file name in lower case, from a name or a full path.
pub fn normalize_process(input: &str) -> Option<String> {
    let name = input.trim().rsplit(['\\', '/']).next()?.to_lowercase();
    let bad = |c: char| c.is_control() || "<>:\"|?*".contains(c);
    (name.ends_with(".exe") && name.len() > 4 && !name.contains(bad)).then_some(name)
}

/// Turns `https://www.Example.com/path` or `*.example.com` into a bare domain.
pub fn normalize_domain(input: &str) -> Option<String> {
    let s = input.trim().to_lowercase();
    let s = s.split_once("://").map_or(s.as_str(), |x| x.1);
    let s = s.split(['/', '?', '#']).next()?;
    let s = match s.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => host,
        _ => s,
    };
    let s = s.strip_prefix('*').unwrap_or(s);
    let s = s.strip_prefix('.').unwrap_or(s);
    let s = s.strip_suffix('.').unwrap_or(s);
    let labels: Vec<&str> = s.split('.').collect();
    let good = |l: &&str| {
        (1..=63).contains(&l.len())
            && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            && !l.starts_with('-')
            && !l.ends_with('-')
    };
    let last = labels.last()?;
    let ok = labels.len() > 1
        && s.len() <= 253
        && labels.iter().all(good)
        && last.len() > 1
        && last.as_bytes()[0].is_ascii_alphabetic();
    ok.then(|| s.to_string())
}

/// A WARP server.
#[derive(Clone, Debug, PartialEq)]
pub struct Endpoint {
    pub host: String,
    pub port: u16,
}
impl Endpoint {
    pub fn parse(s: &str) -> Option<Endpoint> {
        let (host, port) = s.rsplit_once(':')?;
        let port = port.parse().ok().filter(|p| *p > 0)?;
        (!host.is_empty()).then(|| Endpoint {
            host: host.into(),
            port,
        })
    }
}
impl fmt::Display for Endpoint {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}:{}", self.host, self.port)
    }
}

/// Cloudflare's servers, in an order that mixes ports and ways of getting there.
const ENDPOINTS: &[(&str, u16)] = &[
    ("188.114.97.1", 2408),
    ("188.114.96.1", 1701),
    ("engage.cloudflareclient.com", 2408),
    ("162.159.192.1", 500),
    ("162.159.192.1", 1701),
    ("162.159.192.1", 4500),
    ("162.159.192.1", 854),
];
impl Endpoint {
    /// The address to reach through the relay. Measured in December 2026: 188.114 answers
    /// every handshake that comes with random packets, 162.159 ignores most of them.
    pub fn by_relay(&self) -> Option<Ipv4Addr> {
        self.host
            .parse()
            .ok()
            .filter(|a: &Ipv4Addr| a.octets()[..2] == [188, 114])
    }
}
/// The servers to try, the one that worked last time first.
pub fn endpoints(first: Option<&Endpoint>) -> Vec<Endpoint> {
    let all = ENDPOINTS.iter().map(|(h, p)| Endpoint {
        host: h.to_string(),
        port: *p,
    });
    first
        .cloned()
        .into_iter()
        .chain(all.filter(|e| Some(e) != first))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn presets_load() {
        let p = presets();
        assert_eq!(
            p.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(),
            ["Discord", "Roblox"]
        );
        assert!(
            p[1].processes
                .contains(&"robloxplayerinstaller.exe".to_string())
        );
        assert!(
            p.iter()
                .all(|t| !t.processes.is_empty() && !t.domains.is_empty())
        );
    }
    #[test]
    fn programs() {
        assert_eq!(
            normalize_process(r"C:\Games\My Game\Play.EXE").as_deref(),
            Some("play.exe")
        );
        assert_eq!(normalize_process(" a.exe ").as_deref(), Some("a.exe"));
        for bad in [
            "",
            ".exe",
            "game",
            "game.exe.bak",
            "a|b.exe",
            "a\"b.exe",
            "a\nb.exe",
        ] {
            assert_eq!(normalize_process(bad), None, "{bad:?}");
        }
    }
    #[test]
    fn domains() {
        for (from, to) in [
            ("https://www.Example.com/path?q=1", "www.example.com"),
            ("*.example.com", "example.com"),
            (".example.com.", "example.com"),
            ("example.com:8080", "example.com"),
            ("xn--bcher-kva.example", "xn--bcher-kva.example"),
        ] {
            assert_eq!(normalize_domain(from).as_deref(), Some(to), "{from}");
        }
        for bad in [
            "",
            "localhost",
            "a b.com",
            "-a.com",
            "a-.com",
            "1.2.3.4",
            "exa_mple.com",
            "a..com",
            "a.c",
            "a.com\nb.com",
        ] {
            assert_eq!(normalize_domain(bad), None, "{bad:?}");
        }
    }
    #[test]
    fn endpoint_order_and_parsing() {
        let e = Endpoint::parse("162.159.192.1:1701").unwrap();
        let all = endpoints(Some(&e));
        assert_eq!((all.len(), &all[0]), (ENDPOINTS.len(), &e));
        assert_eq!(endpoints(None)[0].to_string(), "188.114.97.1:2408");
        assert!(all[1].by_relay().is_some() && all[0].by_relay().is_none());
        for bad in ["", "host", ":80", "h:0", "h:99999", "h:x"] {
            assert_eq!(Endpoint::parse(bad), None, "{bad}");
        }
    }
}
