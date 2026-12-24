//! Carries WireGuard packets between sing-box and the server abroad, unchanged.
//!
//! Some providers recognise the first packet of a WireGuard connection (the handshake) and
//! drop everything after it. A few random packets just before it, from the same socket,
//! stop them from recognising it.
use std::{
    io,
    net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

/// Four were enough on port 51820, but not on 443.
const JUNK: usize = 8;

/// Which port of the server to use.
struct Ports {
    all: Vec<u16>,
    at: usize,
    /// Handshakes sent since the last answer.
    silent: u32,
    worked: bool,
}
impl Ports {
    /// The file's own port first, then two that VPN servers often listen on as well.
    fn new(first: u16) -> Ports {
        let mut all = vec![first, 443, 500];
        all.dedup();
        Ports {
            all,
            at: 0,
            silent: 0,
            worked: false,
        }
    }
    fn now(&self) -> u16 {
        self.all[self.at]
    }
    /// Before each handshake: move on when the last ones got no answer. A port that worked
    /// gets more tries, since losing one packet is normal.
    fn handshake(&mut self) {
        if self.silent >= if self.worked { 3 } else { 1 } {
            self.at = (self.at + 1) % self.all.len();
            self.silent = 0;
        }
        self.silent += 1;
    }
    fn answered(&mut self) {
        (self.worked, self.silent) = (true, 0);
    }
}

fn is_handshake(p: &[u8]) -> bool {
    p.len() == 148 && p[0] == 1
}
fn is_answer(p: &[u8]) -> bool {
    p.len() == 92 && p[0] == 2
}

pub struct Relay {
    /// What sing-box should talk to instead of the server.
    pub at: SocketAddrV4,
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
}

impl Relay {
    /// Both sockets sit on `card`, the network card's own address: sing-box is tied to the
    /// card and can't reach 127.0.0.1, and packets from there don't go back into the tunnel.
    pub fn start(card: Ipv4Addr, server: Ipv4Addr, port: u16) -> io::Result<Relay> {
        let (near, far) = (UdpSocket::bind((card, 0))?, UdpSocket::bind((card, 0))?);
        for s in [&near, &far] {
            s.set_read_timeout(Some(Duration::from_millis(200)))?;
        }
        let SocketAddr::V4(at) = near.local_addr()? else {
            return Err(io::ErrorKind::Unsupported.into());
        };
        let stop = Arc::new(AtomicBool::new(false));
        let ports = Arc::new(Mutex::new(Ports::new(port)));
        let client = Arc::new(Mutex::new(None::<SocketAddr>));
        let (near, far) = (Arc::new(near), Arc::new(far));

        let up = {
            let (near, far, stop, ports, client) = (
                near.clone(),
                far.clone(),
                stop.clone(),
                ports.clone(),
                client.clone(),
            );
            move || {
                let (mut buf, mut to) = (vec![0u8; 65535], (server, port));
                while !stop.load(Relaxed) {
                    // Errors are about an earlier packet, or a network that is briefly gone.
                    // WireGuard sends again.
                    let Ok((n, from)) = near.recv_from(&mut buf) else {
                        continue;
                    };
                    // Only this PC may use the relay.
                    if from.ip() != card {
                        continue;
                    }
                    *client.lock().unwrap() = Some(from);
                    if is_handshake(&buf[..n]) {
                        let mut p = ports.lock().unwrap();
                        p.handshake();
                        to = (server, p.now());
                        drop(p);
                        send_junk(&far, to);
                    }
                    let _ = far.send_to(&buf[..n], to);
                }
            }
        };
        let down = {
            let stop = stop.clone();
            move || {
                let mut buf = vec![0u8; 65535];
                while !stop.load(Relaxed) {
                    let Ok((n, from)) = far.recv_from(&mut buf) else {
                        continue;
                    };
                    if from.ip() != server {
                        continue;
                    }
                    if is_answer(&buf[..n]) {
                        ports.lock().unwrap().answered();
                    }
                    if let Some(c) = *client.lock().unwrap() {
                        let _ = near.send_to(&buf[..n], c);
                    }
                }
            }
        };
        Ok(Relay {
            at,
            stop,
            threads: vec![thread::spawn(up), thread::spawn(down)],
        })
    }
}
impl Drop for Relay {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

fn send_junk(s: &UdpSocket, to: (Ipv4Addr, u16)) {
    let mut junk = [0u8; 902];
    for _ in 0..JUNK {
        crate::secret::random(&mut junk);
        let size = 40 + u16::from_le_bytes([junk[900], junk[901]]) as usize % 860;
        let _ = s.send_to(&junk[..size], to);
        thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ports_move_on_when_nothing_answers() {
        assert_eq!(
            (Ports::new(51820).all, Ports::new(443).all),
            (vec![51820, 443, 500], vec![443, 500])
        );
        let mut p = Ports::new(51820);
        let used: Vec<u16> = (0..4)
            .map(|_| {
                p.handshake();
                p.now()
            })
            .collect();
        assert_eq!(used, [51820, 443, 500, 51820]);
        p.answered();
        let used: Vec<u16> = (0..4)
            .map(|_| {
                p.handshake();
                p.now()
            })
            .collect();
        assert_eq!(used, [51820, 51820, 51820, 443]);
    }
    #[test]
    fn carries_packets_both_ways_with_junk_only_before_a_handshake() {
        let home = Ipv4Addr::LOCALHOST;
        let (server, client) = (
            UdpSocket::bind((home, 0)).unwrap(),
            UdpSocket::bind((home, 0)).unwrap(),
        );
        for s in [&server, &client] {
            s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        }
        let relay = Relay::start(home, home, server.local_addr().unwrap().port()).unwrap();
        let (mut hello, mut buf) = ([0u8; 148], [0u8; 2000]);
        hello[0] = 1;
        client.send_to(&hello, relay.at).unwrap();
        let mut from = None;
        for _ in 0..JUNK {
            let (n, f) = server.recv_from(&mut buf).unwrap();
            assert!(
                (40..900).contains(&n) && from.is_none_or(|x| x == f),
                "all from one socket"
            );
            from = Some(f);
        }
        let (n, f) = server.recv_from(&mut buf).unwrap();
        assert_eq!((&buf[..n], Some(f)), (&hello[..], from));
        // The biggest packet a 1420 tunnel makes, there and back, with no junk.
        client.send_to(&[4; 1452], relay.at).unwrap();
        assert_eq!(server.recv_from(&mut buf).unwrap().0, 1452);
        server.send_to(&[5; 1452], f).unwrap();
        let (n, back) = client.recv_from(&mut buf).unwrap();
        assert_eq!((n, buf[0], back), (1452, 5, relay.at.into()));
        let at = relay.at;
        drop(relay);
        UdpSocket::bind(at).expect("the port is free again");
    }
    #[test]
    fn needs_an_address_this_pc_has() {
        assert!(Relay::start(Ipv4Addr::new(203, 0, 113, 7), Ipv4Addr::LOCALHOST, 1).is_err());
    }
}
