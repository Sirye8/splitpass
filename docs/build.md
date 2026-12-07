# Build from source

## Prerequisites

- Windows 10 or 11, x64
- [Flutter](https://docs.flutter.dev/get-started/install/windows) 3.35 or newer, stable channel
- Visual Studio 2022 with the **Desktop development with C++** workload. Run `flutter doctor` to check.

## Build

```powershell
git clone https://github.com/Sirye8/splitpass.git
cd splitpass
flutter pub get
flutter test
flutter build windows --release
```

The app ends up in `build\windows\x64\runner\Release\`.

## Run and debug

SplitPass asks for admin rights at start, because WinDivert and the TUN adapter need them. `flutter run` from a normal terminal fails with error 740. Open PowerShell or VS Code with **Run as administrator** first, then:

```powershell
flutter run -d windows
```

## CI

`.github/workflows/ci.yml` runs on every push and pull request:

- `analyze-test` on `ubuntu-24.04` runs `flutter analyze` and `flutter test`.
- `windows-build` on `windows-2022` runs `flutter build windows --release`, since Windows builds can't run on Linux. It's pinned to 2022 because Flutter 3.35 doesn't detect the newer Visual Studio on `windows-latest`.
