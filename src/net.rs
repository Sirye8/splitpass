//! Web requests through WinHTTP (the system's own TLS and certificates) and the list of network cards.
use std::{ffi::c_void, net::Ipv4Addr, time::Duration};
use windows::Win32::{
    Foundation::ERROR_BUFFER_OVERFLOW,
    NetworkManagement::{IpHelper::*, Ndis::IfOperStatusUp},
    Networking::{WinHttp::*, WinSock::*},
};
use windows::core::*;

struct Handle(*mut c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}
impl Handle {
    fn new(h: *mut c_void) -> std::result::Result<Handle, Trouble> {
        if h.is_null() {
            Err(Trouble::from(Error::from_thread()))
        } else {
            Ok(Handle(h))
        }
    }
}

/// Why no answer came.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Trouble {
    Timeout,
    /// The name couldn't be looked up.
    NoName,
    /// Refused, reset, a bad certificate, or anything else.
    Cut(u32),
}
impl From<Error> for Trouble {
    fn from(e: Error) -> Self {
        match (e.code().0 as u32) & 0xFFFF {
            12002 => Trouble::Timeout,
            12007 => Trouble::NoName,
            n => Trouble::Cut(n),
        }
    }
}

pub struct Reply {
    pub status: u32,
    pub body: String,
}

/// `https://host/path` or `http://host/path`, split into (tls, host, path).
fn split(url: &str) -> Option<(bool, &str, &str)> {
    let (tls, rest) = match url.split_once("://")? {
        ("https", r) => (true, r),
        ("http", r) => (false, r),
        _ => return None,
    };
    let cut = rest.find('/').unwrap_or(rest.len());
    let (host, path) = rest.split_at(cut);
    (!host.is_empty()).then_some((tls, host, if path.is_empty() { "/" } else { path }))
}

/// Blocking; call from a worker thread. `timeout` counts for each step on its own.
/// Never uses a proxy: the checks must see this PC's own connection.
pub fn request(
    method: &str,
    url: &str,
    headers: &str,
    body: &[u8],
    timeout: Duration,
) -> std::result::Result<Reply, Trouble> {
    let (tls, host, path) = split(url).ok_or(Trouble::NoName)?;
    let ms = timeout.as_millis() as i32;
    unsafe {
        let session = Handle::new(WinHttpOpen(
            None,
            WINHTTP_ACCESS_TYPE_NO_PROXY,
            None,
            None,
            0,
        ))?;
        WinHttpSetTimeouts(session.0, ms, ms, ms, ms)?;
        let port = if tls { 443 } else { 80 };
        let conn = Handle::new(WinHttpConnect(session.0, &HSTRING::from(host), port, 0))?;
        let flags = if tls {
            WINHTTP_FLAG_SECURE
        } else {
            WINHTTP_OPEN_REQUEST_FLAGS(0)
        };
        let (method, path) = (HSTRING::from(method), HSTRING::from(path));
        let req = Handle::new(WinHttpOpenRequest(
            conn.0,
            &method,
            &path,
            None,
            None,
            std::ptr::null(),
            flags,
        ))?;
        // Tokens go to the address they were meant for and nowhere else.
        if !headers.is_empty() {
            let never = WINHTTP_OPTION_REDIRECT_POLICY_NEVER.to_ne_bytes();
            WinHttpSetOption(Some(req.0), WINHTTP_OPTION_REDIRECT_POLICY, Some(&never))?;
        }
        let wide: Vec<u16> = headers.encode_utf16().collect();
        let head = (!wide.is_empty()).then_some(&wide[..]);
        let data = (!body.is_empty()).then_some(body.as_ptr() as *const c_void);
        WinHttpSendRequest(req.0, head, data, body.len() as u32, body.len() as u32, 0)?;
        WinHttpReceiveResponse(req.0, std::ptr::null_mut())?;
        let (mut status, mut size) = (0u32, 4u32);
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            None,
            Some(&mut status as *mut _ as _),
            &mut size,
            std::ptr::null_mut(),
        )?;
        let (mut out, mut buf) = (Vec::new(), [0u8; 8192]);
        // The answers we care about are tiny. The rest of a home page isn't needed.
        while out.len() < 64 * 1024 {
            let mut n = 0;
            WinHttpReadData(req.0, buf.as_mut_ptr() as _, buf.len() as u32, &mut n)?;
            if n == 0 {
                break;
            }
            out.extend_from_slice(&buf[..n as usize]);
        }
        Ok(Reply {
            status,
            body: String::from_utf8_lossy(&out).into_owned(),
        })
    }
}
pub fn get(url: &str, timeout: Duration) -> std::result::Result<Reply, Trouble> {
    request("GET", url, "", &[], timeout)
}

/// A network adapter that is up.
#[derive(Clone, Debug)]
pub struct Card {
    pub name: String,
    pub v4: Option<Ipv4Addr>,
    /// Has a way out, so it isn't a virtual switch or a printer link.
    pub gateway: bool,
    pub metric: u32,
}

pub fn cards() -> Vec<Card> {
    let mut size = 32 * 1024u32;
    let mut out = vec![];
    unsafe {
        loop {
            // u64 because the entries must sit on 8-byte boundaries.
            let mut buf = vec![0u64; size as usize / 8 + 1];
            let first = buf.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH;
            let r = GetAdaptersAddresses(
                AF_UNSPEC.0 as u32,
                GAA_FLAG_INCLUDE_GATEWAYS,
                None,
                Some(first),
                &mut size,
            );
            if r == ERROR_BUFFER_OVERFLOW.0 {
                continue;
            }
            let mut at = if r == 0 {
                first as *const IP_ADAPTER_ADDRESSES_LH
            } else {
                std::ptr::null()
            };
            while let Some(a) = at.as_ref() {
                at = a.Next;
                if a.OperStatus != IfOperStatusUp || a.IfType == IF_TYPE_SOFTWARE_LOOPBACK {
                    continue;
                }
                let (mut v4, mut gateway) = (None, false);
                let mut u = a.FirstUnicastAddress as *const IP_ADAPTER_UNICAST_ADDRESS_LH;
                while let Some(x) = u.as_ref() {
                    v4 = v4.or_else(|| ipv4(&x.Address));
                    u = x.Next;
                }
                let mut g = a.FirstGatewayAddress as *const IP_ADAPTER_GATEWAY_ADDRESS_LH;
                while let Some(x) = g.as_ref() {
                    gateway |= ipv4(&x.Address).is_some();
                    g = x.Next;
                }
                out.push(Card {
                    name: a.FriendlyName.to_string().unwrap_or_default(),
                    v4,
                    gateway,
                    metric: a.Ipv4Metric,
                });
            }
            return out;
        }
    }
}
unsafe fn ipv4(a: &SOCKET_ADDRESS) -> Option<Ipv4Addr> {
    unsafe {
        let s = a.lpSockaddr.as_ref()?;
        (s.sa_family == AF_INET).then(|| {
            Ipv4Addr::from(u32::from_be(
                (*(a.lpSockaddr as *const SOCKADDR_IN)).sin_addr.S_un.S_addr,
            ))
        })
    }
}
/// The address of the card this PC goes online with, leaving our own tunnel out.
pub fn own_address(cards: &[Card]) -> Option<Ipv4Addr> {
    let real = cards
        .iter()
        .filter(|c| c.gateway && c.name != crate::singbox::ADAPTER);
    real.filter_map(|c| Some((c.metric, c.v4?)))
        .min()
        .map(|c| c.1)
}

/// Other VPN apps that are on right now. Two tunnels that both take over routing break
/// each other, and it looks like our fault.
pub fn other_vpns(cards: &[Card]) -> Vec<String> {
    const KNOWN: &[&str] = &[
        "wireguard",
        "wintun",
        "openvpn",
        "tap-windows",
        "nordlynx",
        "proton",
        "cloudflare warp",
        "cloudflarewarp",
        "mullvad",
        "expressvpn",
        "surfshark",
        "windscribe",
        "tailscale",
        "zerotier",
        "hamachi",
    ];
    let vpn = |name: &str| {
        let n = name.to_lowercase();
        KNOWN.iter().any(|k| n.contains(k))
            || n.split(|c: char| !c.is_alphanumeric()).any(|w| w == "vpn")
    };
    cards
        .iter()
        .map(|c| c.name.clone())
        .filter(|n| n != crate::singbox::ADAPTER && vpn(n))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn card(name: &str, v4: &str, gateway: bool, metric: u32) -> Card {
        Card {
            name: name.into(),
            v4: v4.parse().ok(),
            gateway,
            metric,
        }
    }
    #[test]
    fn picks_the_card_that_goes_online() {
        let all = [
            card("SplitPass", "172.19.0.1", true, 0),
            card("vEthernet (WSL)", "172.30.0.1", false, 5),
            card("Wi-Fi", "192.168.1.5", true, 50),
            card("Ethernet", "192.168.1.6", true, 25),
            card("Dead", "", true, 1),
        ];
        assert_eq!(own_address(&all), Some(Ipv4Addr::new(192, 168, 1, 6)));
        assert_eq!(own_address(&all[..2]), None);
        // The real list on this PC reads without trouble.
        assert!(cards().iter().all(|c| !c.name.is_empty()));
    }
    #[test]
    fn spots_other_vpns() {
        let names = [
            "ProtonVPN TUN",
            "NordLynx",
            "Home VPN",
            "Cloudflare WARP",
            "Wi-Fi",
            "Ethernet 2",
            "SplitPass",
            "vpnless",
        ];
        let all: Vec<Card> = names.iter().map(|n| card(n, "", false, 0)).collect();
        assert_eq!(other_vpns(&all), names[..4]);
    }
    #[test]
    fn urls() {
        assert_eq!(split("https://a.b/x?y=1"), Some((true, "a.b", "/x?y=1")));
        assert_eq!(split("http://a.b"), Some((false, "a.b", "/")));
        for bad in ["a.b", "ftp://a.b/", "https:///x"] {
            assert_eq!(split(bad), None, "{bad}");
        }
    }
}
