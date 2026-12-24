//! The sing-box 1.12 settings for full mode, and reading Cloudflare's trace page.
use crate::{exit::Exit, targets::Endpoint, warp::Identity};
use serde_json::{Value, json};
use std::net::SocketAddrV4;

/// The network adapter sing-box makes. A fixed name, so a leftover one can be found.
pub const ADAPTER: &str = "SplitPass";
/// Goes out the way the picked apps do.
pub const TRACE: &str = "https://www.cloudflare.com/cdn-cgi/trace";
/// Goes through WARP, also when the picked apps leave abroad.
pub const WARP_TRACE: &str = "https://one.one.one.one/cdn-cgi/trace";
const SELF: &str = "splitpass.exe";

/// Updates and game files only need unblocking, and WARP brings them faster.
const HEAVY_APPS: &[&str] = &["robloxplayerinstaller.exe"];
const HEAVY_SITES: &[&str] = &["rbxcdn.com"];

/// How the picked apps leave.
#[derive(Clone, Copy)]
pub enum Way<'a> {
    Warp,
    /// Through the server abroad, by way of our relay. The last one says whether WARP works
    /// too, and can carry the heavy downloads.
    Direct(&'a Exit, SocketAddrV4, bool),
    /// The server abroad, inside WARP: slower, for when the relay can't get through.
    Nested(&'a Exit),
}

/// Matches programs by file name in any case. sing-box's own `process_name` compares exactly,
/// and Windows says `RobloxPlayerBeta.exe` where we hold `robloxplayerbeta.exe`.
fn programs<S: AsRef<str>>(names: &[S]) -> String {
    let safe = |n: &str| {
        n.chars().fold(String::new(), |mut o, c| {
            if ".^$+(){}[]\\*?|".contains(c) {
                o.push('\\');
            }
            o.push(c);
            o
        })
    };
    let all: Vec<String> = names.iter().map(|n| safe(n.as_ref())).collect();
    format!("(?i)(?:^|[\\\\/])(?:{})$", all.join("|"))
}

/// Did the user pick something that is better off in WARP?
pub fn heavy(processes: &[String], domains: &[String]) -> bool {
    let has = |all: &[&str], mine: &[String]| all.iter().any(|x| mine.iter().any(|m| m == x));
    has(HEAVY_APPS, processes) || has(HEAVY_SITES, domains)
}

pub fn config(
    processes: &[String],
    domains: &[String],
    me: &Identity,
    ep: &Endpoint,
    way: Way,
) -> Value {
    let out = if matches!(way, Way::Warp) {
        "warp"
    } else {
        "exit"
    };
    let mut endpoints = vec![json!({
        "type": "wireguard", "tag": "warp", "mtu": 1280,
        "address": [format!("{}/32", me.v4), format!("{}/128", me.v6)],
        "private_key": me.private_key,
        "peers": [{
            "address": ep.host, "port": ep.port, "public_key": me.peer_key,
            "allowed_ips": ["0.0.0.0/0", "::/0"], "reserved": me.reserved,
        }],
    })];
    let abroad = match way {
        Way::Warp => None,
        Way::Direct(e, relay, _) => Some((e, relay.ip().to_string(), relay.port(), 1420)),
        Way::Nested(e) => Some((e, e.host.to_string(), e.port, 1220)),
    };
    if let Some((e, host, port, mtu)) = abroad {
        let mut peer = json!({
            "address": host, "port": port, "public_key": e.peer_key,
            "allowed_ips": ["0.0.0.0/0"], "persistent_keepalive_interval": 25,
        });
        if let Some(k) = &e.shared_key {
            peer["pre_shared_key"] = json!(k);
        }
        let mut v = json!({
            "type": "wireguard", "tag": "exit", "mtu": mtu, "address": [format!("{}/32", e.address)],
            "private_key": e.private_key, "peers": [peer],
        });
        if matches!(way, Way::Nested(_)) {
            v["detour"] = json!("warp");
        }
        endpoints.push(v);
    }

    let mut rules = vec![
        json!({"action": "sniff"}),
        json!({"protocol": "dns", "action": "hijack-dns"}),
    ];
    let to = |out: &str, apps: &[&str], sites: &[&str]| {
        let mut r = json!({"action": "route", "outbound": out});
        if !apps.is_empty() {
            r["process_path_regex"] = json!([programs(apps)]);
        }
        if !sites.is_empty() {
            r["domain_suffix"] = json!(sites);
        }
        r
    };
    if out == "exit" {
        rules.push(to("warp", &[SELF], &["one.one.one.one"]));
        let picked = |all: &[&'static str], mine: &[String]| -> Vec<&str> {
            all.iter()
                .copied()
                .filter(|x| mine.iter().any(|m| m == x))
                .collect()
        };
        let (apps, sites) = (picked(HEAVY_APPS, processes), picked(HEAVY_SITES, domains));
        let warp = !matches!(way, Way::Direct(_, _, false));
        if warp && !apps.is_empty() {
            rules.push(to("warp", &apps, &[]));
        }
        if warp && !sites.is_empty() {
            rules.push(to("warp", &[], &sites));
        }
    }
    // A rule with an empty list matches everything, which would tunnel the whole PC.
    let mut dns = vec![];
    if !processes.is_empty() {
        rules.push(json!({"process_path_regex": [programs(processes)], "action": "route", "outbound": out}));
    }
    if !domains.is_empty() {
        rules.push(json!({"domain_suffix": domains, "action": "route", "outbound": out}));
        dns.push(json!({"domain_suffix": domains, "action": "route", "server": "cf"}));
    }
    // Our own checks. Both conditions must match, so nothing else of ours is tunneled.
    rules.push(to(
        out,
        &[SELF],
        if out == "exit" {
            &["cloudflare.com"]
        } else {
            &["cloudflare.com", "one.one.one.one"]
        },
    ));

    json!({
        "log": {"level": "info", "timestamp": false},
        "dns": {
            "servers": [
                {"type": "https", "tag": "cf", "server": "1.1.1.1", "detour": out},
                // Not the `local` type: it asked the network's own server from behind the
                // tunnel, and every lookup on the PC timed out.
                {"type": "udp", "tag": "plain", "server": "1.1.1.1"},
            ],
            // Many home networks have no IPv6, and apps given such an address couldn't connect.
            "strategy": "ipv4_only",
            "rules": dns,
            "final": "plain",
        },
        "inbounds": [{
            "type": "tun", "tag": "tun-in", "interface_name": ADAPTER,
            "address": ["172.19.0.1/30", "fdfe:dcba:9876::1/126"],
            "auto_route": true, "strict_route": true, "stack": "system",
        }],
        "endpoints": endpoints,
        "outbounds": [{"type": "direct", "tag": "direct"}],
        "route": {
            // Without this the WireGuard packets would loop back into the tunnel.
            "auto_detect_interface": true,
            "default_domain_resolver": "plain",
            "rules": rules,
            "final": "direct",
        },
    })
}

fn line<'a>(trace: &'a str, key: &str) -> Option<&'a str> {
    trace
        .lines()
        .find_map(|l| l.strip_prefix(key)?.strip_prefix('='))
        .map(str::trim)
}
pub fn says_warp(trace: &str) -> bool {
    matches!(line(trace, "warp"), Some("on" | "plus"))
}
/// The country a trace came out in, such as `NL`.
pub fn country(trace: &str) -> Option<String> {
    line(trace, "loc")
        .filter(|l| l.len() == 2 && l.bytes().all(|b| b.is_ascii_uppercase()))
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{exit, warp};
    fn list(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }
    fn made(way: Way) -> Value {
        let ep = Endpoint {
            host: "engage.cloudflareclient.com".into(),
            port: 2408,
        };
        let apps = list(&[
            "discord.exe",
            "robloxplayerbeta.exe",
            "robloxplayerinstaller.exe",
        ]);
        config(
            &apps,
            &list(&["discord.gg", "rbxcdn.com", "roblox.com"]),
            &warp::sample(),
            &ep,
            way,
        )
    }
    /// Set `UPDATE_GOLDENS=1` to rewrite the files after a wanted change. CI loads them into sing-box.
    fn golden(name: &str, v: &Value) {
        let path = format!("{}/tests/fixtures/{name}.json", env!("CARGO_MANIFEST_DIR"));
        if std::env::var("UPDATE_GOLDENS").is_ok() {
            std::fs::write(&path, format!("{v:#}\n")).unwrap();
        }
        let want: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(*v, want, "{name}");
    }
    #[test]
    fn matches_the_golden_files() {
        let e = exit::sample();
        golden("singbox_warp", &made(Way::Warp));
        golden(
            "singbox_exit",
            &made(Way::Direct(&e, "192.168.1.5:40000".parse().unwrap(), true)),
        );
        golden("singbox_exit_nested", &made(Way::Nested(&e)));
    }
    #[test]
    fn empty_lists_never_match_everything() {
        let ep = Endpoint {
            host: "1.2.3.4".into(),
            port: 1,
        };
        let e = exit::sample();
        for way in [Way::Warp, Way::Nested(&e)] {
            for (apps, sites) in [
                (list(&["game.exe"]), vec![]),
                (vec![], list(&["example.com"])),
            ] {
                let v = config(&apps, &sites, &warp::sample(), &ep, way);
                for r in v["route"]["rules"].as_array().unwrap() {
                    let o = r.as_object().unwrap();
                    assert!(
                        o.values()
                            .all(|x| x.as_array().is_none_or(|a| !a.is_empty())),
                        "{r}"
                    );
                    assert!(
                        o.len() > 2 || r["action"] != "route",
                        "{r} matches everything"
                    );
                }
                assert_eq!(v["dns"]["rules"].as_array().unwrap().len(), sites.len());
                assert_eq!(v["route"]["final"], "direct");
            }
        }
    }
    #[test]
    fn abroad_only_heavy_downloads_and_our_check_use_warp() {
        let e = exit::sample();
        let v = made(Way::Nested(&e));
        let rules = v["route"]["rules"].as_array().unwrap();
        let first = |key: &str, has: &str| {
            let hit = |r: &&Value| r[key].to_string().contains(has) && r["outbound"].is_string();
            rules.iter().find(hit).unwrap()["outbound"]
                .as_str()
                .unwrap()
                .to_string()
        };
        assert_eq!(first("process_path_regex", "robloxplayerinstaller"), "warp");
        assert_eq!(first("process_path_regex", "robloxplayerbeta"), "exit");
        assert_eq!(
            (
                first("domain_suffix", "rbxcdn.com"),
                first("domain_suffix", "roblox.com")
            ),
            ("warp".into(), "exit".into())
        );
        assert_eq!(
            (
                first("domain_suffix", "one.one"),
                first("domain_suffix", "cloudflare.com")
            ),
            ("warp".into(), "exit".into())
        );
        assert_eq!(v["dns"]["servers"][0]["detour"], "exit");
        // Without WARP they go abroad with the rest.
        let v = made(Way::Direct(&e, "192.168.1.5:40000".parse().unwrap(), false));
        let rules = v["route"]["rules"].as_array().unwrap();
        let warp: Vec<_> = rules.iter().filter(|r| r["outbound"] == "warp").collect();
        assert!(warp.len() == 1 && warp[0]["domain_suffix"][0] == "one.one.one.one");
    }
    #[test]
    fn program_names_are_plain_text() {
        assert_eq!(programs(&["a+b.exe"]), r"(?i)(?:^|[\\/])(?:a\+b\.exe)$");
    }
    #[test]
    fn traces() {
        let t = "fl=1\nip=1.2.3.4\nloc=NL\nwarp=on\n";
        assert!(
            says_warp(t)
                && says_warp("warp=plus")
                && !says_warp("warp=off")
                && !says_warp("nothing")
        );
        assert_eq!(
            (country(t).as_deref(), country("loc=\n"), country("loc=<b>")),
            (Some("NL"), None, None)
        );
    }
}
