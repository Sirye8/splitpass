<p align="center">
  <img src="docs/images/logo.svg" alt="" width="88">
</p>

<h1 align="center">SplitPass</h1>

<p align="center">
  <b>Get blocked apps and games working again, voice chat included.</b><br>
  One button, two engines, and only the apps you pick are touched.
</p>

<p align="center">
  <a href="https://github.com/Sirye8/splitpass/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/Sirye8/splitpass?label=release"></a>
  <a href="LICENSE"><img alt="License: AGPL-3.0" src="https://img.shields.io/badge/license-AGPL--3.0-blue"></a>
  <a href="https://github.com/Sirye8/splitpass/releases"><img alt="Downloads" src="https://img.shields.io/github/downloads/Sirye8/splitpass/total"></a>
  <img alt="Windows 10 and 11" src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-lightgrey">
</p>

<p align="center">
  <a href="#why">Why</a> ·
  <a href="#highlights">Highlights</a> ·
  <a href="#install">Install</a> ·
  <a href="#usage">Usage</a> ·
  <a href="#faq">FAQ</a> ·
  <a href="docs/user-guide.md">User guide</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/hero-dark.png">
    <img src="docs/images/hero-light.png" alt="SplitPass connected in full mode, with the Apps and Settings tabs behind it" width="880">
  </picture>
</p>

## Why

Some internet providers block apps and games like Roblox or Discord. [GoodbyeDPI](https://github.com/ValdikSS/GoodbyeDPI) can often bring the website back, but the app itself, game traffic and voice chat need a tunnel. A normal VPN would do it, but it also slows down everything else on your PC. SplitPass puts both fixes behind one button and only sends the apps you pick through the tunnel.

## Highlights

- **Presets or your own list.** Turn on Roblox or Discord, or add any program (`.exe`) or website yourself.
- **Full mode.** Sends only your picked apps and sites through a free Cloudflare WARP tunnel, so games and voice chat work. Your browser, downloads and everything else stay on your normal connection.
- **Exit in another country.** Some games refuse your country even through WARP. Import a WireGuard file, for example from a free Proton VPN account, and only your picked apps come out there. [How to get one](docs/server-file.md).
- **Light mode.** Runs GoodbyeDPI so blocked websites, sign-in pages and launchers load again. Nothing goes through a tunnel.
- **No account to set up.** SplitPass registers a free WARP identity the first time you connect and keeps it encrypted on your PC.
- **Says what's wrong.** Check connection tests each site and the tunnel, and errors come in plain words with one next step.
- **Checks its own engines.** Every engine file is checked against pinned SHA-256 hashes before it runs.
- **Stays out of the way.** Lives in the tray, can start when you sign in and connect on its own.
- **Small, installed or portable.** One `splitpass.exe` under 1 MB, written in Rust, plus the two engines. Use the setup file, or unzip the portable version and keep everything in one folder.
- **Themes.** Light, dark or pure black, with the Windows accent, eight ready-made colours or any colour you pick.

<table>
  <tr>
    <td><img src="screenshots/apps.png" alt="Apps tab with Discord and Roblox turned on and a custom game added" width="280"></td>
    <td><img src="screenshots/check.png" alt="Connection check with every test passed" width="280"></td>
    <td><img src="screenshots/home-on-black.png" alt="Home screen in pure black with a purple accent" width="280"></td>
  </tr>
  <tr>
    <td align="center">Pick your apps and sites</td>
    <td align="center">Check what works</td>
    <td align="center">Pure black, any accent</td>
  </tr>
</table>

## Install

1. Download `SplitPass-1.0-setup.exe` from the [latest release](https://github.com/Sirye8/splitpass/releases/latest) and run it. It goes in Program Files and the Start menu.
2. Windows asks for admin rights, since both engines need them. It may also say it doesn't know the program, because it isn't signed. Choose **More info**, then **Run anyway**.
3. Open SplitPass, turn on the apps you want on the **Apps** tab, and press the big button on **Home**.

**No installation wanted?** Download `SplitPass-1.0-portable.zip`, unzip it into a folder of its own and run `splitpass.exe`. Its settings stay in that folder.

**Updating?** Run the new setup file. Your apps, settings and server file stay.

**Removing it?** Use Windows' list of installed apps. This also takes away the start-up task and the firewall rule. For the portable version, run `splitpass.exe --uninstall`, then delete the folder.

SplitPass needs 64-bit Windows 10 or 11. To check a download, compare its hash with the `.sha256` file from the release:

```powershell
Get-FileHash .\SplitPass-1.0-setup.exe -Algorithm SHA256
```

## Usage

1. On the **Apps** tab, turn on a preset, or add your own apps and sites.
2. On **Home**, press the big button. SplitPass starts in full mode, which covers games and voice. If only a website is blocked, press **Use light mode** under the button first.
3. Start your game or app. Only what you picked goes through the tunnel.
4. If something doesn't work, press **Check connection**.

Changes on the Apps tab apply the next time you connect. The [user guide](docs/user-guide.md) covers every screen and setting, plus what to do when something fails.

## How it works

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/route-dark.svg">
    <img src="docs/images/route-light.svg" alt="Discord, Roblox and the apps you add go through the tunnel. The browser, downloads and everything else keep your normal connection." width="760">
  </picture>
</p>

| | Light mode | Full mode |
| --- | --- | --- |
| Engine | GoodbyeDPI with WinDivert | sing-box with a WARP WireGuard tunnel |
| What it fixes | Websites, sign-in pages, launchers | Websites, the app itself, game traffic, voice chat |
| What it touches | The picked sites' traffic, changed in place on your PC | Only the picked programs and sites, sent through WARP |
| Everything else | Unchanged | Your normal connection |
| Speed cost | None | Only for the picked apps |

In full mode, sing-box makes a network adapter named `SplitPass` and routes traffic by program name and domain. The WireGuard key reaches sing-box on standard input and is only ever saved encrypted. With your own server file, the picked apps go to that server instead of WARP. Some providers recognise WireGuard by its first packets and block it, so a small relay inside SplitPass sends a few random ones ahead of them. It does this for your own server and for the WARP servers that accept it. If your own server still can't be reached, SplitPass tries it through WARP. The adapter goes away when you disconnect or close the app.

## FAQ

<details>
<summary><b>My antivirus flags it.</b></summary>

WinDivert is a packet driver, and some antivirus products flag it in any program that ships it. GoodbyeDPI has the same problem. SplitPass bundles both unmodified, at the versions pinned in [tools/engines.json](tools/engines.json), and checks their hashes before each start. You can build it yourself from this repository if you'd rather not trust the download.

</details>

<details>
<summary><b>Will it get my game account banned?</b></summary>

SplitPass doesn't touch the game. It only changes how traffic leaves your PC, the same way a VPN does. Some games do flag VPN users, so check your game's rules.

</details>

<details>
<summary><b>I already use a VPN.</b></summary>

Turn it off before you connect in full mode. Two tunnels fight over the same traffic, so SplitPass won't start and tells you which VPN it found. Light mode doesn't mind another VPN.

</details>

<details>
<summary><b>Roblox says "You do not have permission to join this experience" (error 524), or games are missing.</b></summary>

Roblox decides which games you can join and find from the country your connection seems to come from. Cloudflare places WARP's exits in or near your own country, so Roblox still sees your country through the tunnel. Check connection shows where WARP exits and warns when it's your own country.

To come out somewhere else, import a WireGuard server file under **Exit in another country** in Settings. A free Proton VPN account can make one, and so can several other services. [Get a server file](docs/server-file.md) has the steps. Only your picked apps use it.

</details>

<details>
<summary><b>Voice chat or game servers feel far away.</b></summary>

WARP picks its exit itself, usually near you but not always in your own city. Check connection shows which one. Games that pick a server by region may place you near that exit, not near you. SplitPass tries the WARP endpoints in turn and remembers the one that worked, so reconnecting sometimes helps.

</details>

<details>
<summary><b>Is this legal?</b></summary>

That depends on where you live. Getting around a block may break local rules, so check before you use it. SplitPass isn't affiliated with Cloudflare or with any app it has a preset for.

</details>

## Documentation

| Guide | Contents |
| --- | --- |
| [User guide](docs/user-guide.md) | Every screen and setting, and fixes for common problems |
| [Get a server file](docs/server-file.md) | Free and paid services, step by step, and what to do when a file is refused |
| [Release notes](https://github.com/Sirye8/splitpass/releases) | What changed in each version |
| [Build from source](docs/build.md) | Prerequisites, engines, running, packaging and releases |
| [Design](DESIGN.md) | Colours, type, components, motion and accessibility |

## License

[GNU Affero General Public License v3.0 or later](LICENSE). See [NOTICE](NOTICE).

<details>
<summary>Third-party notices</summary>

Release packages bundle these programs unmodified, each under its own license in [licenses/](licenses). The Rust libraries built into `splitpass.exe` are listed in [NOTICE](NOTICE).

- [GoodbyeDPI](https://github.com/ValdikSS/GoodbyeDPI) uses Apache-2.0.
- [WinDivert](https://github.com/basil00/WinDivert) uses LGPL-3.0.
- [sing-box](https://github.com/SagerNet/sing-box) uses GPL-3.0-or-later.

Cloudflare WARP is a free service from Cloudflare. SplitPass isn't affiliated with Cloudflare, Proton or any app it has a preset for.

</details>
