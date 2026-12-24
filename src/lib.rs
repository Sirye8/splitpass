//! SplitPass gets blocked apps working again and leaves the rest of the PC alone.
pub mod app;
pub mod autostart;
pub mod check;
pub mod config;
pub mod engine;
pub mod exit;
pub mod gfx;
pub mod model;
pub mod net;
pub mod pack;
pub mod proc;
pub mod relay;
pub mod secret;
pub mod setup;
pub mod singbox;
pub mod sys;
pub mod targets;
pub mod theme;
pub mod ui;
pub mod view;
pub mod warp;

#[cfg(test)]
pub mod testing {
    use std::path::PathBuf;
    use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};
    use windows::core::w;
    /// A hidden window to draw for.
    pub fn window() -> HWND {
        unsafe {
            CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP,
                w!("STATIC"),
                None,
                WS_POPUP,
                0,
                0,
                420,
                640,
                None,
                None,
                None,
                None,
            )
            .unwrap()
        }
    }
    /// Saves pixels as a plain BMP in target/shots, top row first.
    pub fn bmp(name: &str, w: u32, h: u32, px: &[u8]) {
        let out = std::path::Path::new("target/shots");
        std::fs::create_dir_all(out).unwrap();
        let up = (h as i32).wrapping_neg() as u32;
        let mut b = b"BM".to_vec();
        for x in [
            54 + px.len() as u32,
            0,
            54,
            40,
            w,
            up,
            1 | 32 << 16,
            0,
            0,
            0,
            0,
            0,
            0,
        ] {
            b.extend(x.to_le_bytes());
        }
        b.extend(px);
        std::fs::write(out.join(format!("{name}.bmp")), b).unwrap();
    }
    /// A folder of its own for one test, removed afterwards.
    pub struct Dir(pub PathBuf);
    impl Dir {
        pub fn new(name: &str) -> Dir {
            let d =
                std::env::temp_dir().join(format!("splitpass-test-{}-{name}", std::process::id()));
            std::fs::create_dir_all(&d).unwrap();
            Dir(d)
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}
