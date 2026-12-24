# Build from source

## Prerequisites

- Windows 10 or 11, x64
- [Rust](https://rustup.rs), the current stable version, with the MSVC toolchain (the default on Windows)
- Visual Studio or its Build Tools, with the **Desktop development with C++** workload

## Build

```powershell
git clone https://github.com/Sirye8/splitpass.git
cd splitpass
.\tools\fetch_engines.ps1
cargo test
cargo build --release
.\tools\package.ps1
```

This puts the setup file, the portable zip and a `.sha256` checksum for each in `dist\`. The first release build takes several minutes, because the Windows bindings are compiled for size.

## Where things are

| Path | What it does |
| --- | --- |
| `src/engine.rs` | One thread that runs a connection from start to finish: light mode, full mode, retries, errors |
| `src/singbox.rs`, `src/warp.rs`, `src/exit.rs`, `src/relay.rs` | The sing-box config, the WARP identity, the imported server file, and the relay in front of it |
| `src/proc.rs` | Starts the engines in a job object, so they can't outlive the app, and checks their hashes |
| `src/check.rs` | The connection check |
| `src/config.rs`, `src/targets.rs`, `src/secret.rs` | Settings, presets, and what is stored encrypted |
| `src/app.rs`, `src/view.rs`, `src/model.rs` | The window and tray, the pages, and what their buttons do |
| `src/setup.rs`, `src/pack.rs` | Installing, updating and removing, and the format of the setup file |
| `src/ui.rs`, `src/gfx.rs`, `src/theme.rs` | Controls, drawing with Direct2D, and colours |

## Engines

The engine binaries are never committed. `tools/fetch_engines.ps1` downloads the versions pinned in `tools/engines.json`, checks the SHA-256 of each archive and each file, and puts them in `engines\`. It stops on any mismatch, and running it again changes nothing. SplitPass looks for that folder next to `splitpass.exe`.

To update an engine, change its `version`, `url` and hashes in `tools/engines.json` (and its license in `licenses/` if that changed), then run the script.

If PowerShell refuses to run the script, use `powershell -ExecutionPolicy Bypass -File tools\fetch_engines.ps1`.

## Run and debug

Release builds ask for admin rights at start, because WinDivert and the tunnel adapter need them. Debug builds don't, so `cargo run` opens the window from a normal terminal, and pressing Connect says that admin rights are missing.

Test helpers:

- `cargo test shots -- --ignored` draws every page and setup step into `target\shots\` as pictures.
- `$env:UPDATE_GOLDENS=1; cargo test` rewrites the expected sing-box configs in `tests\fixtures\` after a change you meant to make.
- `reach` and `live` in `src/engine.rs` try the real servers. The comments above them say what they need.

## Package

`tools\package.ps1` checks every engine file against `tools/engines.json`, then writes two packages with the same files:

- `dist\SplitPass-1.0-portable.zip`. Its `portable.txt` tells the app to keep its settings in its own folder.
- `dist\SplitPass-1.0-setup.exe`. This is `splitpass.exe` with the other files compressed behind it. When it finds them there, it opens the setup window instead of the app.

To check that a setup file holds the program you just built:

```powershell
$env:SETUP = 'dist\SplitPass-1.0-setup.exe'; cargo test setup_file -- --ignored
```

| Command | What it does |
| --- | --- |
| `SplitPass-1.0-setup.exe --silent` | Installs or updates without asking. The exit code is 0 when it worked. |
| `splitpass.exe --uninstall` | Undoes its changes to Windows, and removes the installed version |
| `splitpass.exe --uninstall --silent` | The same without asking. Your settings stay. |

## Release

1. Set the version in `Cargo.toml` (`1.1.0`) and in the file names in `README.md` and `docs/`, run `cargo check` so `Cargo.lock` follows, and commit it as `chore(release): set version to 1.1`.
2. Write the release notes in `.github/release-notes/v1.1.md`, with `## What's new`, `## What's fixed` and `## Upgrade` sections, and leave out any that are empty.
3. Tag and push: `git tag -a v1.1 -m v1.1` then `git push origin v1.1`.

`.github/workflows/release.yml` checks that the tag matches the version and that the notes exist. Then it runs the tests, builds, packages, and opens a **draft** release with the setup file, the portable zip and their checksums. Read the draft over, then publish it.

## CI

`.github/workflows/ci.yml` runs on every push:

- `check` on `ubuntu-24.04` checks the formatting, then runs `sing-box check` on the expected configs in `tests/fixtures/`, so a config sing-box would reject never reaches users.
- `windows` on `windows-latest` runs the linter and the tests, which call Windows itself, then builds and packages the app and checks the setup file.
