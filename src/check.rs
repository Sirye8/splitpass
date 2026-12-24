//! The connection check: do the picked sites open, does everything else still work, and
//! where do the picked apps come out?
use crate::{
    config::Mode,
    net::{Reply, Trouble},
    singbox::{self, TRACE, WARP_TRACE},
};
use std::time::Duration;

/// Windows' own test page. It is on no preset, so it shows that the rest still works.
pub const EVERYDAY: &str = "http://www.msftconnecttest.com/connecttest.txt";
const TIMEOUT: Duration = Duration::from_secs(6);
/// More would keep the user waiting.
const MOST_SITES: usize = 4;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mark {
    Good,
    Note,
    Bad,
}
#[derive(Clone, PartialEq, Debug)]
pub struct Line {
    pub mark: Mark,
    pub title: String,
    pub detail: String,
}
fn line(mark: Mark, title: impl Into<String>, detail: impl Into<String>) -> Line {
    Line {
        mark,
        title: title.into(),
        detail: detail.into(),
    }
}

pub struct Ask {
    /// The first site of every picked app.
    pub sites: Vec<String>,
    pub mode: Mode,
    pub on: bool,
    /// Name of the server abroad, when it is in use.
    pub exit: Option<String>,
    /// The country of the normal connection, if known.
    pub home: Option<String>,
}

type Get<'a> = &'a (dyn Fn(&str, Duration) -> Result<Reply, Trouble> + Sync);

/// Everything at once, so it takes as long as the slowest answer.
pub fn run(a: &Ask, get: Get) -> Vec<Line> {
    std::thread::scope(|s| {
        let mut jobs = vec![];
        if a.on {
            jobs.push(s.spawn(|| vec![everyday(get)]));
        }
        for h in a.sites.iter().take(MOST_SITES) {
            jobs.push(s.spawn(move || vec![site(h, a.mode, get)]));
        }
        if a.mode == Mode::Full && a.on {
            jobs.push(s.spawn(|| tunnel(a, get)));
        }
        let mut out: Vec<Line> = jobs
            .into_iter()
            .flat_map(|j| j.join().unwrap_or_default())
            .collect();
        if a.sites.is_empty() {
            out.push(line(
                Mark::Note,
                "No websites to test",
                "Only programs are picked. Start the game to see if it connects.",
            ));
        }
        if a.mode == Mode::Full && !a.on {
            out.push(line(
                Mark::Note,
                "WARP not tested",
                "Connect first, then check again to test the tunnel.",
            ));
        }
        out
    })
}

fn everyday(get: Get) -> Line {
    match get(EVERYDAY, TIMEOUT) {
        Ok(r) if r.status < 500 => line(
            Mark::Good,
            "Everyday sites work",
            "Everything you didn't pick keeps its normal connection.",
        ),
        _ => line(
            Mark::Bad,
            "Everyday sites don't open",
            "SplitPass may be getting in the way of your normal connection. Disconnect, and send the logs from Settings with a bug report.",
        ),
    }
}

fn site(host: &str, mode: Mode, get: Get) -> Line {
    match get(&format!("https://{host}/"), TIMEOUT) {
        Ok(r) if r.status < 500 => line(
            Mark::Good,
            format!("{host} opens"),
            format!("It answered ({}).", r.status),
        ),
        Ok(r) => line(
            Mark::Note,
            format!("{host} answered with an error"),
            format!(
                "The site's own server reported {}. That's on their side.",
                r.status
            ),
        ),
        Err(Trouble::NoName) => line(
            Mark::Bad,
            format!("Can't find {host}"),
            "The name lookup failed. Your provider may block it. Connect first, or try the other mode.",
        ),
        Err(Trouble::Timeout) if mode == Mode::Light => line(
            Mark::Bad,
            format!("{host} doesn't answer"),
            "It looks blocked by address, which light mode can't get around. Try full mode.",
        ),
        Err(Trouble::Timeout) => line(
            Mark::Bad,
            format!("{host} doesn't answer"),
            "No answer within 6 seconds. It looks blocked.",
        ),
        Err(Trouble::Cut(_)) => line(
            Mark::Bad,
            format!("{host} doesn't open"),
            "The connection was cut. It looks blocked.",
        ),
    }
}

fn tunnel(a: &Ask, get: Get) -> Vec<Line> {
    let trace = |url| {
        get(url, TIMEOUT)
            .ok()
            .filter(|r| r.status == 200)
            .map(|r| r.body)
    };
    let mut out = vec![];
    let warp = match trace(if a.exit.is_some() { WARP_TRACE } else { TRACE }) {
        None => {
            let why = "The tunnel is up but nothing comes back. Disconnect and connect again to try another server.";
            out.push(line(Mark::Bad, "WARP doesn't answer", why));
            None
        }
        Some(b) if !singbox::says_warp(&b) => {
            let why = "Traffic leaves without the tunnel. Disconnect and connect again.";
            out.push(line(Mark::Bad, "Not going through WARP", why));
            None
        }
        Some(b) => {
            let c = singbox::country(&b);
            let how = c.as_ref().map_or("The tunnel works.".into(), |c| {
                format!("The tunnel works and comes out in {c}.")
            });
            out.push(line(Mark::Good, "WARP works", how));
            c
        }
    };
    if let Some(name) = &a.exit {
        out.push(match trace(TRACE) {
            Some(b) if !singbox::says_warp(&b) => {
                let place = singbox::country(&b).unwrap_or_else(|| "another country".into());
                line(
                    Mark::Good,
                    format!("{name} works"),
                    format!("Your picked apps come out in {place}."),
                )
            }
            _ => line(
                Mark::Bad,
                format!("{name} doesn't answer"),
                "Disconnect and connect again. If it stays silent, import a new file in Settings.",
            ),
        });
    } else if warp.is_some() && warp == a.home {
        let why = "Apps still see your country. Roblox may refuse some games (error 524) or hide them, and voice may stay off. \
            Reconnecting rarely changes this. Your own server abroad does: see Settings.";
        out.push(line(Mark::Note, "WARP comes out in your own country", why));
    }
    out
}

/// The country of the normal connection. Only right while nothing is connected.
pub fn home(get: Get) -> Option<String> {
    let r = get(TRACE, TIMEOUT).ok().filter(|r| r.status == 200)?;
    singbox::country(&r.body)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ask(mode: Mode, on: bool, exit: Option<&str>) -> Ask {
        Ask {
            sites: vec!["roblox.com".into()],
            mode,
            on,
            exit: exit.map(Into::into),
            home: Some("BR".into()),
        }
    }
    fn page(status: u32, body: &str) -> Result<Reply, Trouble> {
        Ok(Reply {
            status,
            body: body.into(),
        })
    }
    fn marks(l: &[Line]) -> Vec<Mark> {
        l.iter().map(|l| l.mark).collect()
    }
    #[test]
    fn light_mode_names_the_kind_of_block() {
        let with = |r: fn() -> Result<Reply, Trouble>| {
            run(&ask(Mode::Light, false, None), &move |_, _| r()).remove(0)
        };
        assert_eq!(with(|| page(403, "")).mark, Mark::Good);
        assert_eq!(with(|| page(503, "")).mark, Mark::Note);
        assert!(with(|| Err(Trouble::NoName)).title.contains("Can't find"));
        assert!(with(|| Err(Trouble::Timeout)).detail.contains("full mode"));
        assert!(with(|| Err(Trouble::Cut(12030))).detail.contains("cut"));
    }
    #[test]
    fn warp_near_home_gets_a_hint() {
        let l = run(&ask(Mode::Full, true, None), &|u, _| {
            page(200, if u == TRACE { "loc=BR\nwarp=on\n" } else { "" })
        });
        assert_eq!(marks(&l), [Mark::Good, Mark::Good, Mark::Good, Mark::Note]);
        assert!(l[3].detail.contains("524"));
        let l = run(&ask(Mode::Full, true, None), &|_, _| {
            page(200, "loc=FR\nwarp=on\n")
        });
        assert_eq!(l.len(), 3);
    }
    #[test]
    fn a_server_abroad_is_checked_by_itself() {
        let get = |u: &str, _| {
            page(
                200,
                if u == TRACE {
                    "loc=NL\nwarp=off\n"
                } else {
                    "loc=BR\nwarp=on\n"
                },
            )
        };
        let l = run(&ask(Mode::Full, true, Some("NL-FREE#104")), &get);
        assert_eq!(marks(&l), [Mark::Good; 4]);
        assert!(l[3].title.contains("NL-FREE#104") && l[3].detail.contains("NL"));
        // Everything through WARP means the server abroad isn't used.
        let l = run(&ask(Mode::Full, true, Some("x")), &|_, _| {
            page(200, "loc=BR\nwarp=on\n")
        });
        assert_eq!(l[3].mark, Mark::Bad);
    }
    #[test]
    fn says_when_there_is_nothing_to_test_or_everything_broke() {
        let l = run(
            &Ask {
                sites: vec![],
                ..ask(Mode::Full, false, None)
            },
            &|_, _| page(200, ""),
        );
        assert_eq!(marks(&l), [Mark::Note, Mark::Note]);
        let l = run(&ask(Mode::Full, true, None), &|_, _| Err(Trouble::Timeout));
        assert_eq!(marks(&l), [Mark::Bad, Mark::Bad, Mark::Bad]);
    }
}
