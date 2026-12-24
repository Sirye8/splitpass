//! Small jobs for Windows: the file picker, the clipboard and memory.
use std::path::PathBuf;
use windows::Win32::{
    Foundation::*,
    System::{Com::*, DataExchange::*, Memory::*, Ole::CF_UNICODETEXT, Threading::*},
    UI::Shell::{Common::COMDLG_FILTERSPEC, *},
};
use windows::core::*;

/// Asks for a file on a thread of its own, so the window keeps drawing meanwhile.
pub fn pick_file(
    owner: HWND,
    title: PCWSTR,
    kind: PCWSTR,
    pattern: PCWSTR,
    then: impl FnOnce(PathBuf) + Send + 'static,
) {
    let (owner, title, kind, pattern) = (
        owner.0 as isize,
        title.0 as usize,
        kind.0 as usize,
        pattern.0 as usize,
    );
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let ask = || -> Result<PathBuf> {
            let d: IFileDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            d.SetTitle(PCWSTR(title as _))?;
            let pat = PCWSTR(pattern as _);
            d.SetFileTypes(&[COMDLG_FILTERSPEC {
                pszName: PCWSTR(kind as _),
                pszSpec: pat,
            }])?;
            d.Show(Some(HWND(owner as _)))?;
            let p = d.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let s = p.to_hstring();
            CoTaskMemFree(Some(p.0 as _));
            Ok(PathBuf::from(s.to_os_string()))
        };
        if let Ok(p) = ask() {
            then(p);
        }
        CoUninitialize();
    });
}

struct Clipboard;
impl Clipboard {
    fn open() -> Option<Clipboard> {
        // Another program may hold it for a moment.
        (0..10).find_map(|n| {
            if n > 0 {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            unsafe { OpenClipboard(None) }.is_ok().then_some(Clipboard)
        })
    }
}
impl Drop for Clipboard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}
pub fn copy(text: &str) -> bool {
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let Some(_c) = Clipboard::open() else {
        return false;
    };
    unsafe {
        let put = || -> Result<()> {
            EmptyClipboard()?;
            let g = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2)?;
            let p = GlobalLock(g) as *mut u16;
            if p.is_null() {
                return Err(E_OUTOFMEMORY.into());
            }
            p.copy_from_nonoverlapping(wide.as_ptr(), wide.len());
            let _ = GlobalUnlock(g);
            // From here on the clipboard owns the memory.
            SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(g.0)))?;
            Ok(())
        };
        put().is_ok()
    }
}
pub fn copied() -> Option<String> {
    let _c = Clipboard::open()?;
    unsafe {
        let g = HGLOBAL(GetClipboardData(CF_UNICODETEXT.0 as u32).ok()?.0);
        let p = GlobalLock(g) as *const u16;
        if p.is_null() {
            return None;
        }
        let all = std::slice::from_raw_parts(p, GlobalSize(g) / 2);
        let text = String::from_utf16_lossy(all.split(|c| *c == 0).next().unwrap_or(&[]));
        let _ = GlobalUnlock(g);
        Some(text)
    }
}

/// Hands memory that isn't needed right now back to Windows.
pub fn trim_memory() {
    unsafe {
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}
