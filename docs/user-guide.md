# User guide

SplitPass has three tabs: Home, Apps and Settings. The last part of this guide is for when something fails.

## First run

1. Run `SplitPass-1.0-setup.exe` and press **Install**, then **Open SplitPass**. With the portable version, unzip `SplitPass-1.0-portable.zip` into a folder of its own and run `splitpass.exe`.
2. Approve the admin prompt. Both engines need admin rights: GoodbyeDPI loads the WinDivert driver, and full mode creates a network adapter.
3. Home says **Nothing to connect yet**. Press **Open Apps** and turn something on.

The first time you connect in full mode, SplitPass registers a free WARP identity with Cloudflare. This takes a few seconds. If Cloudflare is blocked too, SplitPass runs GoodbyeDPI for a moment to get through, then stops it. The identity is saved in `%APPDATA%\SplitPass\warp.json`, encrypted with your Windows account (DPAPI), so it is only readable on this PC and under your user.

### Installed or portable?

| | Installed | Portable |
| --- | --- | --- |
| Where it lives | Program Files, with a Start menu entry | Any folder you like |
| Settings, WARP identity, server file | `%APPDATA%\SplitPass` | The `data` folder next to `splitpass.exe` |
| Updating | Run the new setup file | Replace everything except `data` |
| Removing | Windows' installed apps | `splitpass.exe --uninstall`, then delete the folder |

Pick the installed version if you aren't sure. SplitPass runs with admin rights, and in Program Files other programs can't swap its files. Keep a portable copy in a folder only you can change.

The WARP identity and server file are encrypted for your Windows account. If you take the portable version to another PC, it makes a new identity there, and you import the server file again. Where this guide names a file in `%APPDATA%\SplitPass`, the portable version has it in `data`.

## Home

<img src="../screenshots/home-on-light.png" alt="Home screen, connected through a server in the Netherlands" width="300">

- **The button.** Press it to connect, and again to disconnect. While it connects it shows a spinner. Once it's on it turns your accent colour and shows **Connected**. If something goes wrong it shows **Try again**.
- **Mode line.** Under the button. It says which mode is on and has a link to switch to the other one. You can only switch while disconnected.
- **Route map.** Shows what goes where: your picked apps on the top lane, everything else on the bottom one.
- **Status card.** The mode, the country your picked apps come out in, and how long you've been connected.
- **Check connection.** Opens a sheet that tests each picked site (does its name resolve, does it answer) and, in full mode, whether traffic really goes through WARP and which country it exits in. Each line has a check mark, a note or a warning sign, with a short reason.

### Which mode?

| Use | When |
| --- | --- |
| Full mode (the default) | The app, a game or voice chat doesn't connect. Only your picked programs and sites go through the WARP tunnel. |
| Light mode | Only websites or sign-in pages are blocked. Nothing is tunneled, so there is no speed cost, but it can't help game traffic or voice. Light mode needs at least one website, so programs on their own aren't enough. |

## Apps

- **Ready-made.** Presets list the programs and sites an app needs, such as Roblox or Discord. The line under each name says how many of each.
- **Add an app.** Pick a game or app's `.exe` file. SplitPass matches it by file name, so it keeps working after the app updates or moves.
- **Website.** Type a blocked site, such as `example.com`, and press **Add website**. Its subdomains are covered too.
- Remove your own entries with the **×** next to them.

Changes made while you're connected apply the next time you connect.

## Exit in another country

WARP comes out in or near your own country. That is fine for most blocks, but some games look at the country and refuse to let you in (Roblox shows error 524). For those, you can give SplitPass a WireGuard file from a server somewhere else. Your picked apps then come out where that server is, and everything else stays on your normal connection.

Any WireGuard `.conf` file works. This is how to get one from Proton VPN, which is free:

1. Make a free account at [account.protonvpn.com](https://account.protonvpn.com). Use your own: a free account allows one connection at a time, so a shared one keeps cutting people off.
2. Open **Downloads**, then **WireGuard configuration**. Pick Windows, give it a name, choose a free server near you but outside your country, and press **Create**, then **Download**.
3. In SplitPass, open **Settings** and press **Import a server file**. Pick the file you downloaded.
4. Delete the downloaded file. It holds your private key as plain text. SplitPass keeps its own copy in `%APPDATA%\SplitPass\exit.json`, encrypted with your Windows account.
5. Go to Home and connect in full mode. A new key can take a few minutes before the server knows it, so try again if the first attempt fails.

A closer server gives a lower ping. Try a second one if the first feels slow.

The switch next to the server's name goes back to plain WARP without forgetting the file. **Replace file** imports another one, and **Remove** deletes it from SplitPass. If the server doesn't answer, SplitPass says so and stops. It never moves your apps to WARP on its own. Only Roblox updates and game files use WARP next to your server, since that is faster, and only while WARP works.

## Settings

<img src="../screenshots/settings.png" alt="Settings tab with the theme and accent colours" width="300"> <img src="../screenshots/color-picker.png" alt="Colour picker with hue, strength and brightness sliders" width="300">

- **Exit in another country.** Import your own server file, as described above.
- **Appearance.** System, Light or Dark. **Pure black** makes dark mode use true black, which looks best on OLED screens. **Accent colour** follows Windows by default. Pick one of the eight ready-made colours, or the dropper to choose any colour with the sliders or a hex code.
- **Start with Windows.** SplitPass opens in the tray when you sign in, without an admin prompt. It does this with a Task Scheduler task named `SplitPass`, which runs with the highest rights you have. Turning the switch off deletes the task.
- **Connect when it opens.** Turns SplitPass on as soon as it starts, in the mode you used last. Together with Start with Windows, your apps are unblocked from sign-in on.
- **Keep running in the tray.** On by default. The close button hides the window and SplitPass stays connected in the tray. Turn it off to make the close button quit.
- **Light mode method.** If websites still don't load in light mode, try the next method: Standard (`-9`), then Alternative (`-7`), then Compatible (`-5`).
- **View logs.** What the engines printed. Use **Copy** to paste it into a bug report.
- **About** and **Licenses.** The version, and the licenses of SplitPass and everything it bundles.

Settings are saved in `%APPDATA%\SplitPass\settings.json`.

## The tray

The tray icon is blue while SplitPass is on and grey while it's off. Point at it to see the status. Click it to open the window, or right-click it for **Open SplitPass**, **Connect** or **Disconnect**, and **Quit SplitPass**. Quitting disconnects first.

Only one SplitPass runs at a time. Opening it again brings the running one to the front.

## When something fails

| Message | What to do |
| --- | --- |
| SplitPass needs to run as administrator | Close it and open it again. Approve the admin prompt. |
| Another VPN is on | Turn the other VPN off, then connect again. Light mode works alongside it. |
| The WinDivert driver is busy or blocked | Close other tools that use WinDivert, such as another GoodbyeDPI or zapret, or restart Windows. |
| Windows wouldn't create the tunnel adapter | Close other VPN apps and try again. If it keeps happening, restart Windows. |
| Another program is using a network port | Close other VPN or proxy apps and try again. |
| An engine is missing from the app folder, or has been changed or damaged | An antivirus may have removed or changed it. Run the setup file again, or unzip the portable version fresh. Add the folder to your antivirus exceptions if needed. |

If a game says you aren't allowed to join, or some games are missing, see [Exit in another country](#exit-in-another-country).

If a site still doesn't load:

1. Press **Check connection** and read the lines with a warning sign.
2. In light mode, change **Light mode method** in Settings and connect again.
3. Switch to full mode. It works in more places than light mode.
4. Still stuck? Open an issue and paste the output of **View logs**.

## Update

Run the new setup file and press **Update**. If SplitPass is on, it disconnects, closes and opens again in the tray. Your apps, settings and server file stay. The app never updates itself.

For the portable version, quit SplitPass from the tray and unzip the new version over the old folder. Your `data` folder isn't in the zip, so it stays.

## Uninstall

Open **Settings > Apps > Installed apps** in Windows, find SplitPass and choose **Uninstall**. It disconnects, takes away the start-up task and its firewall rules, and removes its files. Your settings, WARP identity and server file stay in `%APPDATA%\SplitPass`, unless you turn on **Also delete its settings and server file**.

For the portable version, open a terminal in its folder, run `.\splitpass.exe --uninstall`, then delete the folder.
