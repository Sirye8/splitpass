//! A free Cloudflare WARP device: registered once, then kept encrypted.
use crate::{
    config::data_dir,
    net::{self, Trouble},
    secret::{self, Vault, b64, is_key, unb64},
};
use serde_json::{Value, json};
use std::{net::Ipv4Addr, net::Ipv6Addr, time::Duration};

/// Everything sing-box needs to open the tunnel. The private key and token are never logged.
#[derive(Clone, PartialEq)]
pub struct Identity {
    pub id: String,
    pub token: String,
    pub private_key: String,
    pub peer_key: String,
    pub v4: Ipv4Addr,
    pub v6: Ipv6Addr,
    /// Three bytes WARP expects in every packet.
    pub reserved: [u8; 3],
}

impl Identity {
    pub fn from_json(v: &Value) -> Option<Identity> {
        let text = |k: &str| v[k].as_str().filter(|s| !s.is_empty()).map(str::to_string);
        let key = |k: &str| text(k).filter(|s| is_key(s));
        let bytes: Vec<u8> = v["reserved"]
            .as_array()?
            .iter()
            .map(|b| b.as_u64()?.try_into().ok())
            .collect::<Option<_>>()?;
        Some(Identity {
            id: text("id")?,
            token: text("token")?,
            private_key: key("privateKey")?,
            peer_key: key("peerPublicKey")?,
            v4: text("addressV4")?.parse().ok()?,
            v6: text("addressV6")?.parse().ok()?,
            reserved: bytes.try_into().ok()?,
        })
    }
    pub fn to_json(&self) -> Value {
        json!({
            "version": 1, "id": self.id, "token": self.token, "privateKey": self.private_key,
            "peerPublicKey": self.peer_key, "addressV4": self.v4.to_string(),
            "addressV6": self.v6.to_string(), "reserved": self.reserved,
        })
    }
    /// Reads Cloudflare's answer, or says what is wrong with it.
    pub fn from_answer(reg: &Value, private_key: &str) -> Result<Identity, String> {
        let c = &reg["config"];
        let peer = &c["peers"][0];
        let (v4, v6) = (
            &c["interface"]["addresses"]["v4"],
            &c["interface"]["addresses"]["v6"],
        );
        let reserved = c["client_id"]
            .as_str()
            .and_then(unb64)
            .ok_or("the answer is missing a field")?;
        Identity::from_json(&json!({
            "id": reg["id"], "token": reg["token"], "privateKey": private_key, "peerPublicKey": peer["public_key"],
            "addressV4": v4, "addressV6": v6, "reserved": reserved,
        }))
        .ok_or_else(|| "the answer is missing a field".into())
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Refusal {
    /// Blocked, offline or timed out. Worth another try with GoodbyeDPI's help.
    Unreachable,
    Rejected(String),
}

/// The same registration call every open-source WARP client makes.
const API: &str = "https://api.cloudflareclient.com/v0a2158/reg";
/// Generic values; nothing about the user or the PC goes along.
const HEADERS: &str = "User-Agent: okhttp/3.12.1\r\nCF-Client-Version: a-6.11-2158\r\nContent-Type: application/json; charset=UTF-8\r\n";
/// What GoodbyeDPI touches while it helps with the registration.
pub const API_DOMAIN: &str = "cloudflareclient.com";

pub fn key_pair() -> (String, String) {
    let mut seed = [0u8; 32];
    secret::random(&mut seed);
    let private = x25519_dalek::StaticSecret::from(seed);
    let public = x25519_dalek::PublicKey::from(&private);
    (b64(&private.to_bytes()), b64(public.as_bytes()))
}

/// `2026-12-07T16:00:00.000Z`
fn utc_now() -> String {
    let t = unsafe { windows::Win32::System::SystemInformation::GetSystemTime() };
    format!(
        "{}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds
    )
}

type Send<'a> = &'a dyn Fn(&str, &str, &str, &[u8]) -> Result<net::Reply, Trouble>;

pub fn register() -> Result<Identity, Refusal> {
    register_with(&|m, u, h, b| net::request(m, u, h, b, Duration::from_secs(15)))
}
fn register_with(send: Send) -> Result<Identity, Refusal> {
    let ask = |method: &str, url: &str, headers: &str, body: Value| {
        // A bad certificate is what a provider reading along looks like; that counts as blocked too.
        let r = send(method, url, headers, body.to_string().as_bytes())
            .map_err(|_| Refusal::Unreachable)?;
        if !(200..300).contains(&r.status) {
            return Err(Refusal::Rejected(format!("HTTP {}", r.status)));
        }
        serde_json::from_str::<Value>(&r.body)
            .map_err(|_| Refusal::Rejected("the answer was not valid JSON".into()))
    };
    let (private, public) = key_pair();
    let body = json!({"key": public, "install_id": "", "fcm_token": "", "tos": utc_now(), "type": "Android", "locale": "en_US"});
    let reg = ask("POST", API, HEADERS, body)?;
    let mut me = Identity::from_answer(&reg, &private).map_err(Refusal::Rejected)?;
    // New devices can come back with WARP switched off.
    if reg["warp_enabled"] == false {
        let plain = |s: &str| s.bytes().all(|b| b.is_ascii_graphic());
        if !plain(&me.id) || !plain(&me.token) || me.id.contains(['/', '?', '#']) {
            return Err(Refusal::Rejected("the answer has an odd device id".into()));
        }
        let headers = format!("{HEADERS}Authorization: Bearer {}\r\n", me.token);
        let mut on = ask(
            "PATCH",
            &format!("{API}/{}", me.id),
            &headers,
            json!({"warp_enabled": true}),
        )?;
        if on["config"].is_object() {
            (on["id"], on["token"]) = (json!(me.id), json!(me.token));
            me = Identity::from_answer(&on, &private).map_err(Refusal::Rejected)?;
        }
    }
    Ok(me)
}

fn vault() -> Vault {
    Vault(data_dir().join("warp.json"))
}
pub fn load() -> Option<Identity> {
    vault().read(Identity::from_json)
}
pub fn save(me: &Identity) -> Result<(), String> {
    vault().write(&me.to_json())
}

#[cfg(test)]
pub fn sample() -> Identity {
    Identity {
        id: "test-device".into(),
        token: "test-token".into(),
        private_key: b64(&[1; 32]),
        peer_key: b64(&[2; 32]),
        v4: "172.16.0.2".parse().unwrap(),
        v6: "2606:4700:110:8a36::2".parse().unwrap(),
        reserved: [1, 2, 3],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    const ANSWER: &str = include_str!("../tests/fixtures/warp_reg.json");
    #[test]
    fn keys_match_the_standard() {
        // RFC 7748, section 6.1.
        let hex = |s: &str| -> [u8; 32] {
            std::array::from_fn(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        };
        let a = x25519_dalek::StaticSecret::from(hex(
            "5dab087e624a8a4b79e17f8b83800ee66f3bb1292618b6fd1c2f8b27ff88e0eb",
        ));
        let want = hex("de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f");
        assert_eq!(x25519_dalek::PublicKey::from(&a).as_bytes(), &want);
        let ((p, q), (p2, _)) = (key_pair(), key_pair());
        assert!(is_key(&p) && is_key(&q) && p != p2);
    }
    #[test]
    fn registers_and_keeps_the_private_key_home() {
        let seen = RefCell::new(vec![]);
        let me = register_with(&|m, u, h, b| {
            seen.borrow_mut().push((
                m.to_string(),
                u.to_string(),
                h.to_string(),
                String::from_utf8(b.to_vec()).unwrap(),
            ));
            Ok(net::Reply {
                status: 200,
                body: ANSWER.into(),
            })
        });
        let me = me.ok().unwrap();
        assert_eq!(
            (me.reserved, me.v4.to_string().as_str()),
            ([1, 2, 3], "172.16.0.2")
        );
        let seen = seen.borrow();
        assert_eq!(
            (seen.len(), seen[0].0.as_str(), seen[0].1.as_str()),
            (1, "POST", API)
        );
        let body: Value = serde_json::from_str(&seen[0].3).unwrap();
        assert!(
            body["type"] == "Android"
                && body["install_id"] == ""
                && body["tos"].as_str().unwrap().ends_with('Z')
        );
        assert!(!seen[0].3.contains(&me.private_key));
    }
    #[test]
    fn switches_warp_on_when_it_comes_back_off() {
        let off = ANSWER.replace("\"warp_enabled\": true", "\"warp_enabled\": false");
        let seen = RefCell::new(vec![]);
        let me = register_with(&|m, _, h, _| {
            seen.borrow_mut()
                .push((m.to_string(), h.contains("Bearer test-token-not-real")));
            Ok(net::Reply {
                status: 200,
                body: if m == "POST" {
                    off.clone()
                } else {
                    ANSWER.into()
                },
            })
        });
        assert!(me.is_ok());
        assert_eq!(
            *seen.borrow(),
            [("POST".to_string(), false), ("PATCH".to_string(), true)]
        );
    }
    #[test]
    fn says_why_it_failed() {
        let with = |r: Result<net::Reply, Trouble>| {
            let r = RefCell::new(Some(r));
            register_with(&|_, _, _, _| r.borrow_mut().take().unwrap())
                .err()
                .unwrap()
        };
        let reply = |status, body: &str| {
            Ok(net::Reply {
                status,
                body: body.into(),
            })
        };
        assert_eq!(with(Err(Trouble::Timeout)), Refusal::Unreachable);
        assert_eq!(with(Err(Trouble::Cut(12175))), Refusal::Unreachable);
        assert_eq!(with(reply(429, "")), Refusal::Rejected("HTTP 429".into()));
        for bad in [
            "<html>",
            "{}",
            &ANSWER.replace("AQID", "AQ=="),
            &ANSWER.replace("172.16.0.2", "evil\\\","),
        ] {
            assert!(
                matches!(with(reply(200, bad)), Refusal::Rejected(_)),
                "{bad}"
            );
        }
    }
    #[test]
    fn saved_form_round_trips() {
        let me = sample();
        assert!(Identity::from_json(&me.to_json()) == Some(me.clone()));
        let mut v = me.to_json();
        v["reserved"] = json!([1, 2, 300]);
        assert!(Identity::from_json(&v).is_none());
    }
}
