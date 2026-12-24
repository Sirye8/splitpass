fn main() {
    for f in [
        "splitpass.rc",
        "splitpass.manifest",
        "splitpass.ico",
        "tray/tray_on.ico",
        "tray/tray_off.ico",
    ] {
        println!("cargo:rerun-if-changed=assets/{f}");
    }
    let var = |k| std::env::var(k).unwrap_or_default();
    let (major, minor) = (
        var("CARGO_PKG_VERSION_MAJOR"),
        var("CARGO_PKG_VERSION_MINOR"),
    );
    println!("cargo:rustc-env=APP_VERSION={major}.{minor}");
    let mut defines = vec![
        format!("MAJOR={major}"),
        format!("MINOR={minor}"),
        format!("VERSION=\"{major}.{minor}\""),
    ];
    // Debug builds start without the admin prompt, to work on the window.
    if var("PROFILE") == "release" {
        defines.push("ADMIN".into());
    }
    // Only for the program: the tests must not ask for administrator rights.
    embed_resource::compile_for("assets/splitpass.rc", ["splitpass"], &defines)
        .manifest_optional()
        .unwrap();
}
