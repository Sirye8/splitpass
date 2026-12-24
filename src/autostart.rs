//! Start with Windows, through a Task Scheduler task with administrator rights, so there is
//! no admin prompt at every sign-in.
use std::{os::windows::process::CommandExt, path::Path, process::Command};

const TASK: &str = "SplitPass";
/// What the task starts the app with: it opens in the tray.
pub const TRAY: &str = "--tray";

/// Makes the task, or points an old one at this copy of the app.
pub fn enable() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let var = |k| std::env::var(k).unwrap_or_default();
    let user = [var("USERDOMAIN"), var("USERNAME")].join("\\");
    let mut id = [0u8; 8];
    crate::secret::random(&mut id);
    // An unguessable name, so nobody can put their own task there first.
    let file = std::env::temp_dir().join(format!(
        "splitpass-task-{:016x}.xml",
        u64::from_ne_bytes(id)
    ));
    // Task Scheduler reads UTF-16.
    let xml: Vec<u8> = format!("\u{FEFF}{}", task(&exe, user.trim_start_matches('\\')))
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let done = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&file)
        .and_then(|mut f| std::io::Write::write_all(&mut f, &xml))
        .map_err(|e| e.to_string())
        .and_then(|_| {
            schtasks(&[
                "/Create",
                "/TN",
                TASK,
                "/XML",
                &file.to_string_lossy(),
                "/F",
            ])
        });
    let _ = std::fs::remove_file(file);
    done.map_err(|e| format!("Windows wouldn't set up the start-up task ({e})."))
}
pub fn disable() -> Result<(), String> {
    match schtasks(&["/Delete", "/TN", TASK, "/F"]) {
        Err(e) if schtasks(&["/Query", "/TN", TASK]).is_ok() => {
            Err(format!("Windows wouldn't remove the start-up task ({e})."))
        }
        _ => Ok(()),
    }
}

fn schtasks(args: &[&str]) -> Result<(), String> {
    // By its full path, so a same-named program elsewhere never runs as administrator.
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    let exe = Path::new(&root).join("System32\\schtasks.exe");
    let o = Command::new(exe)
        .args(args)
        .creation_flags(0x0800_0000)
        .output()
        .map_err(|e| e.to_string())?;
    if o.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&o.stderr).trim().to_string())
    }
}

/// Battery and run-time limits are off, so a laptop never skips it or ends it after three days.
fn task(exe: &Path, user: &str) -> String {
    let safe = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    let folder = exe
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let (user, exe, folder) = (safe(user), safe(&exe.to_string_lossy()), safe(&folder));
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Starts SplitPass in the tray when you sign in.</Description></RegistrationInfo>
  <Triggers>
    <LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId><Delay>PT5S</Delay></LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>7</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec><Command>{exe}</Command><Arguments>{TRAY}</Arguments><WorkingDirectory>{folder}</WorkingDirectory></Exec>
  </Actions>
</Task>
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_task_starts_this_copy_in_the_tray() {
        let t = task(
            Path::new(r"C:\Apps & Games\SplitPass\splitpass.exe"),
            r"PC\Sam <1>",
        );
        for part in [
            r"<Command>C:\Apps &amp; Games\SplitPass\splitpass.exe</Command>",
            r"<WorkingDirectory>C:\Apps &amp; Games\SplitPass</WorkingDirectory>",
            r"<UserId>PC\Sam &lt;1&gt;</UserId>",
            "<Arguments>--tray</Arguments>",
            "<RunLevel>HighestAvailable</RunLevel>",
        ] {
            assert!(t.contains(part), "{part}");
        }
    }
}
