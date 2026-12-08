# SplitPass design

How the app looks and moves. The window is a fixed 420 × 640 Material 3 desktop window. Everything here is in `lib/ui/`.

## Idea

The screen shows the split, not just the switch. A VPN app usually puts a power button over a status card. SplitPass also draws the route each app takes, so "only these apps" is visible rather than claimed.

## Colour

- **Source.** The Windows accent colour via `dynamic_color`, harmonised. Without it, the seed is `#3F6CDB`. Settings can override it with one of eight ready-made accents or a custom colour; a picked accent is used as the seed as is, not harmonised. All of it lives in `ui/theme.dart`.
- **Committed accent.** The accent owns two things only: the Connect disc when it's on, and the tunnel lane with its app chips. Everything else uses the scheme's tinted neutrals (`surfaceContainer*`, `onSurfaceVariant`), never a flat grey.
- **Error.** `error` and `errorContainer` only. The disc, the broken lane and the error card share them, so a failure reads as one thing.
- **Light and dark.** The theme follows Windows by default, with a System, Light or Dark choice in Settings. Both themes come from the same seed.
- **Pure black.** An option for dark mode. `surface`, `surfaceDim` and `surfaceContainerLowest` become `#000000`; the higher container layers are the accent at 5 to 18% over black, so cards, the title bar and the navigation bar still step up from the background without turning grey. Light mode ignores it.

## Type

- The platform default: Segoe UI on Windows. There are no bundled fonts.
- Use Material's type scale as-is:
  - `titleSmall` w600 for card titles
  - `bodyMedium` and `bodySmall` for text
  - `labelLarge` w600 for chips
  - `labelSmall` for route labels
- Text never relies on a fixed width. Rows that hold text either wrap or ellipsize.

## Space and shape

- **Rhythm:** 4, 8, 12, 16, 24. Page padding is 16.
- **Radii:**
  - cards: 16
  - chips: 16 (pill)
  - Connect disc: circle
  - inputs: Material's outline default
- **Touch targets:** 48 px minimum. The website field and its button are both 48 tall.

## Components

| Component | File | Notes |
|---|---|---|
| Title bar | `shell.dart` | 40 px, drag to move, minimize and close. The close button turns `error` on hover. |
| Connect disc | `home/connect_button.dart` | 168 px. Off: neutral; disabled when nothing is picked. Connecting: a spinner ring. On: accent fill with a halo ring. Error: `errorContainer` with "Try again". Soft shadow tinted with its own fill. |
| Mode note | `home/home_page.dart` | One line under the disc with a text link to switch mode. It wraps when it's long. The link is locked (with a tooltip) while connected or busy. |
| Route map | `home/route_map.dart` | 132 px. A "This PC" node splits into a tunnel lane (label above, up to 2 app chips, then "+N") and a normal lane ("Everything else" with its label beside it). |
| Status card | `home/status_card.dart` | State dot, mode, endpoint, uptime that ticks each second. |
| Check sheet | `home/check_sheet.dart` | Opened from "Check connection" under the card. One line per check with an icon and a word (Passed, Note, Problem), then Check again. |
| Problem card | `home/home_page.dart` | Icon, title, one-sentence reason, then one next action. Used for errors and for "nothing picked yet". |
| Apps list | `apps/apps_page.dart` | Preset switches with a monogram, "Add an app" (exe picker), a website field with inline validation, and an animated list of your own apps and sites. |
| Settings | `settings/settings_page.dart` | Theme, pure black, accent colour, Start with Windows, Connect when it opens, Keep running in the tray, light mode method, a logs sheet you can select and copy from, About, and licenses. |
| Accent swatches | `settings/settings_page.dart` | 40 px circles in 48 px hit areas: Windows (shows the live accent), the presets, and Custom (a rainbow until a custom colour is picked). The chosen one gets a 3 px `onSurface` ring and a check, so the choice never depends on the swatch colour. |
| Tray | `tray.dart` | Grey icon while off, blue while on, both the app glyph on a rounded square so they read on light and dark taskbars. Tooltip gives the status; the menu has Open, Connect or Disconnect, and Quit. |
| Colour picker | `settings/color_picker.dart` | A dialog with a preview and two sample chips drawn from the resulting scheme, hue, strength and brightness sliders on gradient tracks (the thumb shows the current colour in a white ring), and a hex field that disables "Use colour" while it's invalid. |

## Motion

Defined in `motion.dart`:
- **State changes** (disc, lane): 450 ms. **Small swaps** (labels, icons, chips): 300 ms.
- **Easing:** Material emphasized (`easeInOutCubicEmphasized`), decelerate in, accelerate out.
- **Pages:** a horizontal shared-axis transition between tabs.
- **The lane is the signature:**
  - Connecting: it draws itself from the PC to the apps.
  - On (full mode): three dots flow along it.
  - Error: it breaks with a gap.
- **Animations off:** when Windows "Show animations" is off, every duration is zero, the lane is still, and the dots sit evenly spaced.

## Words

- Every string lives in `strings.dart`. English only for v1.
- Plain words for players: "Connect", "Through WARP", "Everything else". Strategy names like `-9` appear only under Advanced.
- Errors say what happened, then what to try next.

## Accessibility

- The disc, the route map and the status card have semantic labels that describe the state and which apps are routed.
- The route map's label states the split in words, so screen readers get the same "only these apps" message.
- Colour is never the only signal. Each state also changes the disc's icon and label, and the lane's shape (dashed, drawing, solid, broken).
