//! The way out abroad: a WireGuard server from the user's own file (a free Proton VPN
//! account hands one out). WARP always comes out near home, which some sites refuse.
use crate::{
    config::data_dir,
    secret::{Vault, is_key},
};
use serde_json::{Value, json};
use std::{net::Ipv4Addr, path::Path};

#[derive(Clone, PartialEq)]
pub struct Exit {
    /// Such as `NL-FREE#104`.
    pub name: String,
    pub private_key: String,
    pub peer_key: String,
    pub shared_key: Option<String>,
    /// Our own address inside the tunnel.
    pub address: Ipv4Addr,
    /// Never a host name: looking one up from inside the tunnel's own setup locks sing-box up.
    pub host: Ipv4Addr,
    pub port: u16,
}

const NOT_ONE: &str =
    "That isn't a WireGuard file. Download one from your VPN account and pick it here.";

impl Exit {
    /// Reads a WireGuard `.conf`. The error can be shown as it is and never holds a key.
    pub fn parse(text: &str, file_name: &str) -> Result<Exit, String> {
        let (mut section, mut peers, mut comment) = (String::new(), 0, None);
        let mut values: Vec<(String, String)> = vec![];
        for line in text.trim_start_matches('\u{FEFF}').lines().map(str::trim) {
            if let Some(c) = line.strip_prefix('#') {
                // Proton writes the server's name as the first comment of [Peer].
                if section == "peer" && comment.is_none() {
                    comment = Some(c.trim().to_string());
                }
            } else if let Some(s) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                section = s.trim().to_lowercase();
                peers += (section == "peer") as u32;
            } else if let Some((k, v)) = line.split_once('=') {
                values.push((
                    format!("{section}.{}", k.trim().to_lowercase()),
                    v.trim().to_string(),
                ));
            }
        }
        let value = |k: &str| values.iter().find(|v| v.0 == k).map(|v| v.1.clone());
        let Some(private_key) = value("interface.privatekey").filter(|_| peers > 0) else {
            return Err(NOT_ONE.into());
        };
        if peers > 1 {
            return Err("That file lists several servers. Pick one with a single server.".into());
        }
        let (peer_key, shared_key) = (
            value("peer.publickey").unwrap_or_default(),
            value("peer.presharedkey"),
        );
        if !is_key(&private_key)
            || !is_key(&peer_key)
            || shared_key.as_ref().is_some_and(|k| !is_key(k))
        {
            return Err("A key in that file is damaged. Download the file again.".into());
        }
        let own = value("interface.address").unwrap_or_default();
        let address: Option<Ipv4Addr> = own
            .split(',')
            .find_map(|a| a.trim().split('/').next()?.parse().ok());
        let server: Option<(Ipv4Addr, u16)> = value("peer.endpoint").and_then(|e| {
            let (h, p) = e.rsplit_once(':')?;
            Some((h.parse().ok()?, p.parse().ok().filter(|p| *p > 0)?))
        });
        let (Some(address), Some((host, port))) = (address, server) else {
            return Err("That file has no server SplitPass can use. It needs an IPv4 address, such as 1.2.3.4:51820.".into());
        };
        let clean = |s: &str| {
            Some(
                s.trim()
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(40)
                    .collect::<String>(),
            )
            .filter(|s| !s.is_empty())
        };
        let file = file_name.strip_suffix(".conf").unwrap_or(file_name);
        let name = comment
            .as_deref()
            .and_then(clean)
            .or_else(|| clean(file))
            .unwrap_or_else(|| host.to_string());
        Ok(Exit {
            name,
            private_key,
            peer_key,
            shared_key,
            address,
            host,
            port,
        })
    }
    fn from_json(v: &Value) -> Option<Exit> {
        let text = |k: &str| v[k].as_str().map(str::to_string);
        Some(Exit {
            name: text("name")?,
            private_key: text("privateKey")?,
            peer_key: text("publicKey")?,
            shared_key: text("presharedKey"),
            address: text("addressV4")?.parse().ok()?,
            host: text("host")?.parse().ok()?,
            port: v["port"].as_u64()?.try_into().ok()?,
        })
    }
    fn to_json(&self) -> Value {
        json!({
            "name": self.name, "privateKey": self.private_key, "publicKey": self.peer_key,
            "presharedKey": self.shared_key, "addressV4": self.address.to_string(),
            "host": self.host.to_string(), "port": self.port,
        })
    }
}

fn vault() -> Vault {
    Vault(data_dir().join("exit.json"))
}
pub fn load() -> Option<Exit> {
    vault().read(Exit::from_json)
}
pub fn forget() {
    vault().delete();
}
/// Reads the file at `path` and keeps an encrypted copy. Returns the server's name.
pub fn import(path: &Path) -> Result<String, String> {
    import_to(path, &vault())
}
fn import_to(path: &Path, vault: &Vault) -> Result<String, String> {
    let cant = |_| "SplitPass couldn't open that file.".to_string();
    // Real files are under 1 KB; don't read a video picked by mistake.
    if std::fs::metadata(path).map_err(cant)?.len() > 64 * 1024 {
        return Err(NOT_ONE.into());
    }
    let text = String::from_utf8_lossy(&std::fs::read(path).map_err(cant)?).into_owned();
    let exit = Exit::parse(
        &text,
        &path.file_name().unwrap_or_default().to_string_lossy(),
    )?;
    vault.write(&exit.to_json())?;
    Ok(exit.name)
}

#[cfg(test)]
pub fn sample() -> Exit {
    Exit::parse(&tests::conf(""), "").unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{secret::b64, testing::Dir};
    /// The shape of a file from Proton's download page, with made-up keys.
    pub fn conf(extra: &str) -> String {
        format!(
            "[Interface]\n# Key for SplitPass\n# VPN Accelerator = on\nPrivateKey = {}\nAddress = 10.2.0.2/32, 2a07:b944::2:2/128\n\
             DNS = 10.2.0.1\n\n[Peer]\n# NL-FREE#104\nPublicKey = {}\nAllowedIPs = 0.0.0.0/0, ::/0\nEndpoint = 203.0.113.5:51820\n\n\
             # Uncomment the following line to use IPv6.\n# Endpoint = [2001:db8::10]:51820\nPersistentKeepalive = 25\n{extra}",
            b64(&[7; 32]),
            b64(&[9; 32])
        )
    }
    #[test]
    fn reads_a_proton_file() {
        // Windows line ends and a byte order mark, as Notepad saves it.
        let e = Exit::parse(
            &format!("\u{FEFF}{}", conf("").replace('\n', "\r\n")),
            "x.conf",
        )
        .ok()
        .unwrap();
        assert_eq!(
            (e.name.as_str(), e.address.to_string().as_str()),
            ("NL-FREE#104", "10.2.0.2")
        );
        assert_eq!(
            (e.host.to_string().as_str(), e.port, e.shared_key.is_none()),
            ("203.0.113.5", 51820, true)
        );
        assert!(Exit::from_json(&e.to_json()) == Some(e));
    }
    #[test]
    fn names_the_server_after_the_file() {
        let plain: String = conf("")
            .lines()
            .filter(|l| !l.starts_with('#'))
            .map(|l| format!("{l}\n"))
            .collect();
        assert_eq!(Exit::parse(&plain, "home.conf").ok().unwrap().name, "home");
        assert_eq!(Exit::parse(&plain, "").ok().unwrap().name, "203.0.113.5");
    }
    #[test]
    fn refuses_what_it_cannot_use_without_showing_the_key() {
        let key = b64(&[7; 32]);
        for (text, why) in [
            ("hello".to_string(), "isn't a WireGuard"),
            (conf("").replace(&key, "abc"), "damaged"),
            (conf("").replace("203.0.113.5", "vpn.example.com"), "IPv4"),
            (conf("").replace("203.0.113.5", "[2001:db8::1]"), "IPv4"),
            (conf("").replace(":51820", ":99999"), "IPv4"),
            (conf("").replace("10.2.0.2/32, ", ""), "IPv4"),
            (conf("[Peer]\nPublicKey = x\n"), "several servers"),
        ] {
            let e = Exit::parse(&text, "").err().unwrap();
            assert!(e.contains(why) && !e.contains(&key), "{e}");
        }
    }
    #[test]
    fn a_bad_file_leaves_the_saved_server_alone() {
        let d = Dir::new("exit");
        let v = Vault(d.0.join("exit.json"));
        let (good, bad) = (d.0.join("a.conf"), d.0.join("b.conf"));
        std::fs::write(&good, conf("")).unwrap();
        std::fs::write(&bad, [0xFF, 0xFE, 1, 2]).unwrap();
        assert_eq!(import_to(&good, &v).unwrap(), "NL-FREE#104");
        assert!(import_to(&bad, &v).is_err() && import_to(&d.0.join("none"), &v).is_err());
        assert!(
            !std::fs::read_to_string(v.path())
                .unwrap()
                .contains(&b64(&[7; 32]))
        );
        assert_eq!(v.read(Exit::from_json).unwrap().port, 51820);
    }
}
