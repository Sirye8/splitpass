#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use splitpass_app::{app, setup};
use windows::Win32::{
    Foundation::{ERROR_ALREADY_EXISTS, GetLastError},
    System::Threading::CreateMutexW,
    UI::HiDpi::*,
};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        if args.iter().any(|a| a == "--uninstall") || setup::wanted() {
            std::process::exit(setup::run(&args));
        }
        // Two copies would fight over the same adapter and driver.
        let _one = CreateMutexW(None, false, app::LOCK);
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // The other copy may still be starting up.
            for _ in 0..20 {
                if app::wake_other() {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            return;
        }
        let _ = app::run(app::starts_hidden(&args));
    }
}
