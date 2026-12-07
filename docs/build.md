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

## Engines

The engine binaries are never committed. `tools/fetch_engines.ps1` downloads the versions pinned in `tools/engines.json`, checks the SHA-256 of each archive and each file, and puts them in `windows\engines\`. It stops on any mismatch, and running it again changes nothing. The build copies that folder next to `splitpass.exe`. Without it the app still builds, but neither mode can start.

To update an engine, change its `version`, `url` and hashes in `tools/engines.json` (and its license in `licenses/` if that changed), then run the script.

If PowerShell refuses to run the script, use `powershell -ExecutionPolicy Bypass -File tools\fetch_engines.ps1`.

## Run and debug

SplitPass asks for admin rights at start, because WinDivert and the TUN adapter need them. `flutter run` from a normal terminal fails with error 740. Open PowerShell or VS Code with **Run as administrator** first, then:

```powershell
flutter run -d windows
```

## CI

`.github/workflows/ci.yml` runs on every push:

- `analyze-test` on `ubuntu-24.04` runs `flutter analyze` and `flutter test`.
- `windows-build` on `windows-2022` fetches the engines, runs `flutter build windows --release` and checks that the engines landed in the build, since Windows builds can't run on Linux. It's pinned to 2022 because Flutter 3.35 doesn't detect the newer Visual Studio on `windows-latest`.
