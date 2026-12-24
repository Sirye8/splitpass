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
pub mod proc;
pub mod relay;
pub mod secret;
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
