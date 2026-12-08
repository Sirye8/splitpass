# Build from source

## Prerequisites

- Windows 10 or 11, x64
- [Flutter](https://docs.flutter.dev/get-started/install/windows) 3.35 or newer, stable channel
- Visual Studio 2022 with the **Desktop development with C++** workload. Run `flutter doctor` to check. Flutter 3.35 can't use Visual Studio 2026 yet.

## Build

```powershell
git clone https://github.com/Sirye8/splitpass.git
cd splitpass
flutter pub get
flutter test
.\tools\fetch_engines.ps1
flutter build windows --release
```

The app ends up in `build\windows\x64\runner\Release\`, with the engines in its `engines\` folder.

### With Visual Studio 2026 only

`flutter build windows` stops with a Visual Studio error, but by then it has written the files CMake needs. Build with the CMake that ships with Visual Studio instead, from a **Developer PowerShell for VS**:

```powershell
cmake -S windows -B build\vs18 -G "Visual Studio 18 2026" -A x64
cmake --build build\vs18 --config Release --target INSTALL
```

The app lands in `build\vs18\runner\Release\`.

## Engines

The engine binaries are never committed. `tools/fetch_engines.ps1` downloads the versions pinned in `tools/engines.json`, checks the SHA-256 of each archive and each file, and puts them in `windows\engines\`. It stops on any mismatch, and running it again changes nothing. The build copies that folder next to `splitpass.exe`. Without it the app still builds, but neither mode can start.

To update an engine, change its `version`, `url` and hashes in `tools/engines.json` (and its license in `licenses/` if that changed), then run the script.

If PowerShell refuses to run the script, use `powershell -ExecutionPolicy Bypass -File tools\fetch_engines.ps1`.

## Run and debug

SplitPass asks for admin rights at start, because WinDivert and the TUN adapter need them. `flutter run` from a normal terminal fails with error 740. Open PowerShell or VS Code with **Run as administrator** first, then:

```powershell
flutter run -d windows
```

## Package

```powershell
.\tools\package.ps1
```

It checks every engine file in the build against the hashes in `tools/engines.json`, then writes `dist\splitpass-windows-x64.zip` with the app, `LICENSE`, `NOTICE` and `licenses\`, plus a `.sha256` file next to it. Use `-Build` to package another build folder, such as `build\vs18\runner\Release`.

## Release

1. Set the version in `pubspec.yaml` (`1.1.0+1`) and `appVersion` in `lib/main.dart` (`'1.1'`), and commit it as `chore(release): set version to 1.1`.
2. Write the release notes in `.github/release-notes/v1.1.md`, with `## What's new`, `## What's fixed` and `## Upgrade` sections, and leave out any that are empty.
3. Tag and push: `git tag -a v1.1 -m v1.1` then `git push origin v1.1`.

`.github/workflows/release.yml` checks that the tag matches both version numbers and that the notes exist. Then it runs the tests, builds, packages, and opens a **draft** release with the zip and its checksum. Read the draft over, then publish it.

## CI

`.github/workflows/ci.yml` runs on every push:

- `analyze-test` on `ubuntu-24.04` runs `flutter analyze` and `flutter test`, then runs `sing-box check` on `test/fixtures/singbox_golden.json`, so a config sing-box would reject fails CI and never reaches users.
- `windows-build` on `windows-2022` fetches the engines, runs `flutter build windows --release` and checks that the engines landed in the build, since Windows builds can't run on Linux. It's pinned to 2022 because Flutter 3.35 doesn't detect the newer Visual Studio on `windows-latest`.
