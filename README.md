<h1 align="center">SplitPass</h1>

<p align="center">
  <b>Get blocked apps and games working again, voice chat included.</b><br>
  One button, two engines, and only the apps you pick are touched.
</p>

<p align="center">
  <a href="https://github.com/Sirye8/splitpass/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/Sirye8/splitpass?label=release"></a>
  <a href="LICENSE"><img alt="License: AGPL-3.0" src="https://img.shields.io/badge/license-AGPL--3.0-blue"></a>
  <img alt="Windows" src="https://img.shields.io/badge/platform-Windows-lightgrey">
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="#usage">Usage</a> ·
  <a href="#documentation">Documentation</a> ·
  <a href="#license">License</a>
</p>

> **Work in progress.** There is no release yet. The plan lives in [plans/splitpass-v1.md](plans/splitpass-v1.md).

## Why

Some internet providers block apps and games such as Roblox or Discord. You can often get the website back with [GoodbyeDPI](https://github.com/ValdikSS/GoodbyeDPI), but the app itself, game traffic and voice chat need a tunnel, and a normal VPN slows down everything else on your PC. SplitPass puts both fixes behind one button and sends only the apps you choose through the tunnel.

## Highlights

- **Presets or your own list.** Tick a ready-made preset such as Roblox or Discord, or add any app (`.exe`) or website yourself.
- **Light mode.** Runs GoodbyeDPI so blocked websites, sign-in pages and launchers load again. Nothing is tunneled.
- **Full mode.** Sends only the chosen apps and domains through a free Cloudflare WARP tunnel, so games and voice chat work. Your browser, downloads and everything else stay on your normal connection.
- **One button.** Pick a mode and press Connect. The app sets up the WARP account for you.
- **Tells you what's wrong.** The Check button tests the website, the tunnel and the exit country, and explains any failure in plain words.

## Install

Releases aren't out yet. When they are:

1. Download `splitpass-windows-x64.zip` from the [latest release](https://github.com/Sirye8/splitpass/releases/latest).
2. Unzip it anywhere and run `splitpass.exe`. Windows asks for admin rights because both engines need them.

## Usage

1. On the **Apps** tab, tick a preset or add your own apps and sites.
2. Choose **Light** if only the website is blocked, or **Full** for games and voice chat.
3. Press **Connect**, then start the app.
4. If something doesn't work, press **Check**.

## Documentation

| Guide | Contents |
| --- | --- |
| [Build from source](docs/build.md) | Prerequisites, running and debugging, CI |
| [Construction plan](plans/splitpass-v1.md) | How the app is being built, step by step |

## License

[GNU Affero General Public License v3.0 or later](LICENSE). See [NOTICE](NOTICE).

<details>
<summary>Third-party notices</summary>

Release builds will bundle these unmodified programs, each under its own license in [licenses/](licenses):

- [GoodbyeDPI](https://github.com/ValdikSS/GoodbyeDPI) uses Apache-2.0.
- [WinDivert](https://github.com/basil00/WinDivert) uses LGPL-3.0.
- [sing-box](https://github.com/SagerNet/sing-box) uses GPL-3.0-or-later.

SplitPass isn't affiliated with Cloudflare or with any app it has a preset for. Getting around a block may break local rules where you live, so check before you use it.

</details>
