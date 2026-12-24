//! Programs we start, and what Windows says about other programs and drivers.
use std::{
    fs::File,
    io::{self, BufRead, BufReader, Write},
    os::windows::{
        fs::OpenOptionsExt,
        io::{AsHandle, AsRawHandle},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Arc, OnceLock},
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::*,
    Security::*,
    System::{
        Diagnostics::ToolHelp::*, JobObjects::*, Services::*, SystemInformation, Threading::*,
    },
};
use windows::core::*;

/// What to start. `input` goes to the program's stdin and nowhere else.
pub struct Job {
    pub exe: PathBuf,
    pub args: Vec<String>,
    pub input: String,
}

pub struct Child(std::process::Child);
impl Child {
    /// Every line the program prints goes to `say`; `None` means it ended.
    pub fn start(job: &Job, say: Arc<dyn Fn(Option<&str>) + Send + Sync>) -> io::Result<Child> {
        let mut c = Command::new(&job.exe);
        // Its own folder, not one others can write to: it runs as administrator.
        c.current_dir(job.exe.parent().unwrap_or(Path::new(".")))
            .args(&job.args)
            .creation_flags(CREATE_NO_WINDOW.0);
        let mut p = c
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        die_with_us(&p);
        if let Some(mut i) = p.stdin.take() {
            // A program that is gone already shows up as an exit right after.
            let _ = i.write_all(job.input.as_bytes());
        }
        let out: [Option<Box<dyn io::Read + Send>>; 2] = [
            p.stdout.take().map(|x| Box::new(x) as _),
            p.stderr.take().map(|x| Box::new(x) as _),
        ];
        for o in out.into_iter().flatten() {
            let say = say.clone();
            std::thread::spawn(move || {
                let (mut r, mut line) = (BufReader::new(o), vec![]);
                while r.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
                    say(Some(String::from_utf8_lossy(&line).trim_end()));
                    line.clear();
                }
            });
        }
        let gone = p.as_handle().try_clone_to_owned()?;
        std::thread::spawn(move || {
            unsafe { WaitForSingleObject(HANDLE(gone.as_raw_handle()), INFINITE) };
            say(None);
        });
        Ok(Child(p))
    }
    /// The exit code, once it is gone.
    pub fn exited(&mut self) -> Option<i32> {
        self.0
            .try_wait()
            .ok()
            .flatten()
            .map(|s| s.code().unwrap_or(-1))
    }
    /// False when it is still there after five seconds.
    pub fn stop(mut self) -> bool {
        self.kill()
    }
    pub fn kill(&mut self) -> bool {
        let _ = self.0.kill();
        let t = Instant::now();
        while self.exited().is_none() {
            if t.elapsed() > Duration::from_secs(5) {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        true
    }
}
impl Drop for Child {
    fn drop(&mut self) {
        self.kill();
    }
}

/// Windows ends every program in this group when we are gone, however we ended.
fn die_with_us(p: &std::process::Child) {
    static GROUP: OnceLock<isize> = OnceLock::new();
    let group = GROUP.get_or_init(|| unsafe {
        let Ok(j) = CreateJobObjectW(None, None) else {
            return 0;
        };
        let mut i = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        i.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let _ = SetInformationJobObject(
            j,
            JobObjectExtendedLimitInformation,
            &i as *const _ as _,
            size_of_val(&i) as u32,
        );
        // Never closed on purpose: Windows does that when we exit.
        j.0 as isize
    });
    unsafe {
        let _ = AssignProcessToJobObject(HANDLE(*group as _), HANDLE(p.as_raw_handle()));
    }
}

/// Asked from Windows, because anyone can change a variable.
pub fn system_dir() -> PathBuf {
    let mut dir = [0u16; 260];
    let n = unsafe { SystemInformation::GetSystemDirectoryW(Some(&mut dir)) } as usize;
    PathBuf::from(String::from_utf16_lossy(&dir[..n.min(dir.len())]))
}

/// Runs one of Windows' own command line tools and waits for it.
pub fn tool(name: &str, args: &[&str]) -> std::result::Result<(), String> {
    // By its full path, so a same-named program elsewhere never runs as administrator.
    let o = Command::new(system_dir().join(name))
        .args(args)
        .creation_flags(CREATE_NO_WINDOW.0)
        .output()
        .map_err(|e| e.to_string())?;
    if o.status.success() {
        return Ok(());
    }
    // netsh writes its errors to the normal output.
    let said = if o.stderr.is_empty() {
        o.stdout
    } else {
        o.stderr
    };
    Err(String::from_utf8_lossy(&said).trim().to_string())
}

/// Lets `exe` through Windows Firewall. Windows asks about sing-box when it first runs, and
/// the answer often blocks it on public networks. Our own adapter counts as one, so nothing
/// in the tunnel would work. A block always wins, so old rules for this file go first.
pub fn open_firewall(exe: &Path) -> std::result::Result<(), String> {
    close_firewall(exe);
    let program = format!("program={}", exe.display());
    let add = [
        "advfirewall",
        "firewall",
        "add",
        "rule",
        "name=SplitPass",
        "dir=in",
        "action=allow",
        "profile=any",
        &program,
    ];
    tool("netsh.exe", &add)
}
/// Removes every firewall rule for `exe`. netsh complains when there is none.
pub fn close_firewall(exe: &Path) {
    let program = format!("program={}", exe.display());
    let _ = tool(
        "netsh.exe",
        &[
            "advfirewall",
            "firewall",
            "delete",
            "rule",
            "name=all",
            &program,
        ],
    );
}

pub fn is_admin() -> bool {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let (mut e, mut n) = (TOKEN_ELEVATION::default(), 0);
        let size = size_of::<TOKEN_ELEVATION>() as u32;
        let r = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut e as *mut _ as _),
            size,
            &mut n,
        );
        let _ = CloseHandle(token);
        r.is_ok() && e.TokenIsElevated != 0
    }
}

pub fn is_running(name: &str) -> bool {
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return false;
        };
        let mut e = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(snap, &mut e).is_ok();
        let mut found = false;
        while more && !found {
            let end = e
                .szExeFile
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(e.szExeFile.len());
            found = String::from_utf16_lossy(&e.szExeFile[..end]).eq_ignore_ascii_case(name);
            more = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
        found
    }
}

/// Is this Windows service or driver running? With `stop`, ask it to stop as well.
pub fn service_runs(name: &str, stop: bool) -> bool {
    unsafe {
        let Ok(m) = OpenSCManagerW(None, None, SC_MANAGER_CONNECT) else {
            return false;
        };
        let want = if stop {
            SERVICE_QUERY_STATUS | SERVICE_STOP
        } else {
            SERVICE_QUERY_STATUS
        };
        let mut on = false;
        if let Ok(s) = OpenServiceW(m, &HSTRING::from(name), want) {
            let mut st = SERVICE_STATUS::default();
            if stop {
                let _ = ControlService(s, SERVICE_CONTROL_STOP, &mut st);
            }
            on = QueryServiceStatus(s, &mut st).is_ok() && st.dwCurrentState != SERVICE_STOPPED;
            let _ = CloseServiceHandle(s);
        }
        let _ = CloseServiceHandle(m);
        on
    }
}

/// Checks the files of `engine` against their pinned hashes. The files stay open, so nothing
/// can swap them between the check and the start; keep the result while the engine runs.
///
/// This can't help when the whole folder is in the wrong hands: whoever can replace an engine
/// can also replace `splitpass.exe`.
pub fn check_files(folder: &Path, engine: &str) -> std::result::Result<Vec<File>, String> {
    let pins: serde_json::Value =
        serde_json::from_str(include_str!("../tools/engines.json")).map_err(|e| e.to_string())?;
    let files = pins["engines"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| e["files"].as_array())
        .flatten();
    let mut open = vec![];
    for f in files {
        let (to, want) = (
            f["to"].as_str().unwrap_or(""),
            f["sha256"].as_str().unwrap_or(""),
        );
        if !to.starts_with(&format!("{engine}/")) {
            continue;
        }
        let path = folder.join(to.replace('/', "\\"));
        let gone = |_| {
            format!(
                "{to} is missing from the app folder. An antivirus may have removed it. Download SplitPass again, then install it or unzip the whole folder."
            )
        };
        // Others may read it, not write it.
        let mut file = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&path)
            .map_err(gone)?;
        let mut data = vec![];
        io::Read::read_to_end(&mut file, &mut data).map_err(gone)?;
        if crate::secret::sha256(&data).is_none_or(|h| h != want) {
            return Err(format!(
                "{to} in the app folder has been changed or damaged, so SplitPass won't run it. \
                 Download SplitPass again from its release page."
            ));
        }
        open.push(file);
    }
    if open.is_empty() {
        Err(format!("No files are known for {engine}."))
    } else {
        Ok(open)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Dir;
    use std::sync::Mutex;
    fn cmd(line: &str) -> Job {
        let exe = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32\\cmd.exe");
        Job {
            exe,
            args: vec!["/d".into(), "/c".into(), line.into()],
            input: "hello\n".into(),
        }
    }
    #[test]
    fn children_get_input_talk_and_stop() {
        let said = Arc::new(Mutex::new(vec![]));
        let s = said.clone();
        let say = Arc::new(move |l: Option<&str>| s.lock().unwrap().push(l.map(str::to_string)));
        let mut c = Child::start(&cmd("findstr h& exit 7"), say.clone()).unwrap();
        let t = Instant::now();
        while said.lock().unwrap().len() < 2 {
            assert!(t.elapsed().as_secs() < 10);
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(c.exited(), Some(7));
        assert!(said.lock().unwrap().contains(&Some("hello".into())));
        let mut c = Child::start(&cmd("ping -n 30 127.0.0.1 >nul"), say.clone()).unwrap();
        assert_eq!(c.exited(), None);
        assert!(c.stop());
        assert!(
            Child::start(
                &Job {
                    exe: "C:\\none.exe".into(),
                    args: vec![],
                    input: String::new()
                },
                say
            )
            .is_err()
        );
    }
    #[test]
    fn knows_what_runs() {
        let me = std::env::current_exe().unwrap();
        assert!(is_running(
            &me.file_name().unwrap().to_string_lossy().to_uppercase()
        ));
        assert!(!is_running("no-such-program.exe") && !service_runs("NoSuchService", false));
        assert!(service_runs("RpcSs", false));
    }
    #[test]
    fn changed_engines_never_run() {
        let d = Dir::new("engines");
        assert!(
            check_files(&d.0, "sing-box")
                .err()
                .unwrap()
                .contains("missing")
        );
        std::fs::create_dir_all(d.0.join("sing-box")).unwrap();
        std::fs::write(d.0.join("sing-box\\sing-box.exe"), "not it").unwrap();
        assert!(
            check_files(&d.0, "sing-box")
                .err()
                .unwrap()
                .contains("changed")
        );
        assert!(check_files(&d.0, "other").is_err());
    }
}
