# SplitPass design

How the app looks and moves. The window is a fixed 420 × 640 desktop window in a Material 3 style, drawn with Direct2D. The pages are in `src/view.rs`, the controls in `src/ui.rs` and the colours in `src/theme.rs`.

## Idea

The screen shows the split, not just the switch. A VPN app usually puts a power button over a status card. SplitPass also draws the route each app takes, so "only these apps" is visible rather than claimed.

## Colour

- **Source.** The Windows accent colour, one of eight ready-made accents, or a custom colour. Every other colour is made from it: the same hue at a set lightness, with less strength for containers and barely any for backgrounds.
- **Committed accent.** The accent owns the Connect disc and the tunnel lane with its app chips. Backgrounds and cards use tinted neutrals.
- **Error.** The disc, the broken lane and the error card share one red.
- **Pure black.** An option for dark mode. The background becomes `#000000`, and cards and bars are a little of the accent over black.
- **Contrast.** A test checks every text and background pair at 4.5:1 or better, for each accent in light, dark and pure black.

## Type and space

- Segoe UI, as Windows provides it. There are no bundled fonts. Icons come from Segoe Fluent Icons.
- Page padding is 16. Cards have a radius of 16, chips and buttons are pills, fields have a radius of 8.

## Components

| Component | Notes |
|---|---|
| Title bar | 40 px, drag to move, minimize and close. The close button turns red on hover. |
| Connect disc | 168 px. Off: a calm accent. Connecting: a spinner ring. On: full accent with a halo. Error: red with "Try again". |
| Mode note | One line under the disc with a link to switch mode. Locked, with a tooltip, while connected or busy. |
| Route map | "This PC" splits into a tunnel lane (label above, up to 2 app chips, then "+N") and a normal lane ("Everything else"). |
| Status card | State dot, mode, where the picked apps come out, and a clock that ticks each second. |
| Problem card | Icon, title, the reason, then one next action. |
| Sheets | The connection check, logs, licenses and the colour picker slide over the page. Escape or a click outside closes them. |
| Own server | A section in Settings to import, replace, remove or switch off a WireGuard file. |
| Setup | A window of its own, 420 × 430, in the same style and in your colours if SplitPass was here before. It asks once, ticks off each step, then offers to open the app. |
| Tray | Grey icon while off, blue while on. The tooltip gives the status; the menu has Open, Connect or Disconnect, and Quit. |

## Motion

- Small changes take 70 to 200 ms.
- The lane does most of the moving. Connecting: it draws itself from the PC to the apps. On, in full mode: three dots flow along it. Error: it breaks with a gap.
- Endless movement runs at 30 frames a second and stops when the window isn't in front.
- With Windows "Show animations" off, the lane, spinner and sheets stay still.

## Words

- Plain words for players: "Connect", "Through WARP", "Everything else". Method names like `-9` appear only under Advanced.
- Errors say what happened, then what to try next.

## Accessibility

- Everything can be reached and used with the keyboard, with a visible focus ring.
- Colour is never the only signal. Each state also changes the disc's icon and label, and the lane's shape.
- Screen readers can't read the window yet.
