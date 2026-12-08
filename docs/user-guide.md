# User guide

SplitPass has three tabs: Home, Apps and Settings. The last part of this guide is for when something fails.

## First run

1. Unzip the release into a folder of its own and run `splitpass.exe`.
2. Approve the admin prompt. Both engines need admin rights: GoodbyeDPI loads the WinDivert driver, and full mode creates a network adapter.
3. Home says **Nothing picked yet**. Press **Open Apps** and turn something on.

The first time you connect in full mode, SplitPass registers a free WARP identity with Cloudflare. This takes a few seconds. If Cloudflare is blocked too, SplitPass runs GoodbyeDPI for a moment to get through, then stops it. The identity is saved in `%APPDATA%\SplitPass\warp.json`, encrypted with your Windows account (DPAPI), so it is only readable on this PC and under your user.

## Home

- **The button.** Press it to connect, and again to disconnect. While it connects it shows a spinner. Once it's on it turns your accent colour and shows **Connected**. If something goes wrong it shows **Try again**.
- **Mode line.** Under the button. It says which mode is on and has a link to switch to the other one. You can only switch while disconnected.
- **Route map.** Shows what goes where: your picked apps on the top lane, everything else on the bottom one.
- **Status card.** The mode, the WARP endpoint in use, and how long you've been connected.
- **Check connection.** Opens a sheet that tests each picked site (does its name resolve, does it answer) and, in full mode, whether traffic really goes through WARP and which country it exits in. Each line says **Passed**, **Note** or **Problem** with a short reason.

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

## Settings

- **Appearance.** System, Light or Dark. **Pure black** makes dark mode use true black, which looks best on OLED screens. **Accent colour** follows Windows by default. Pick one of the eight ready-made colours, or **Custom colour** to choose any colour with the sliders or a hex code.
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
| An engine is missing from the app folder, or has been changed or damaged | An antivirus may have removed or changed it. Download the release again, unzip it fresh, and add the folder to your antivirus exceptions if needed. |

If a site still doesn't load:

1. Press **Check connection** and read the line marked **Problem**.
2. In light mode, change **Light mode method** in Settings and connect again.
3. Switch to full mode. It works in more places than light mode.
4. Still stuck? Open an issue and paste the output of **View logs**.

## Uninstall

Turn off **Start with Windows**, quit SplitPass from the tray, and delete its folder. To remove your settings and WARP identity too, delete `%APPDATA%\SplitPass`.
