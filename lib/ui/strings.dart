/// Every piece of UI text, in one place so a translation can replace it.
abstract final class S {
  static const appName = 'SplitPass';

  // Title bar
  static const minimize = 'Minimize';
  static const close = 'Close';

  // Navigation
  static const home = 'Home';
  static const apps = 'Apps';
  static const settings = 'Settings';

  // Connect button
  static const connect = 'Connect';
  static const connecting = 'Connecting';
  static const connected = 'Connected';
  static const disconnecting = 'Stopping';
  static const disconnect = 'Disconnect';
  static const retry = 'Try again';
  static const connectHint = 'Turns on SplitPass for the apps you picked';
  static const disconnectHint = 'Turns SplitPass off';

  // Mode note
  static const fullNote = 'Full mode · games and voice';
  static const lightNote = 'Light mode · websites and sign-in only';
  static const useLight = 'Use light mode';
  static const useFull = 'Use full mode';
  static const modeLocked = 'Disconnect to change mode';

  // Route map
  static const thisPc = 'This PC';
  static const throughWarp = 'Through WARP';
  static const throughDpi = 'Unblocked in place';
  static const normal = 'Normal connection';
  static const everythingElse = 'Everything else';
  static const nothingPicked = 'Pick an app on the Apps tab';
  static const lightNoTunnel = 'Light mode tunnels nothing';
  static String moreApps(int n) => '+$n';
  static String routeSummary(bool light, List<String> names) => light
      ? 'Light mode helps ${names.join(', ')} past the block. Nothing is tunneled; everything else uses your normal connection.'
      : '${names.join(', ')} go through WARP. Everything else uses your normal connection.';

  // Status
  static const statusOff = 'Off';
  static const statusStarting = 'Starting up';
  static const statusOn = 'On';
  static const statusStopping = 'Stopping';
  static const statusFailed = "Couldn't connect";
  static const endpointAuto = 'Picked automatically';
  static const endpoint = 'Endpoint';
  static const uptime = 'Connected for';
  static const mode = 'Mode';
  static const full = 'Full';
  static const light = 'Light';
  static String appsCount(int n) => n == 1 ? '1 app' : '$n apps';

  // Error card
  static const whatToTry =
      'Try again, or switch to light mode if games still don\'t load.';
  static const openApps = 'Open Apps';
  static const noTargetsTitle = 'Nothing picked yet';
  static const noTargetsBody =
      'Turn on Roblox, Discord or your own app on the Apps tab, then come back and connect.';
  static const noWebsitesBody =
      'Light mode only helps websites. Add a website, or switch back to full mode.';

  // Apps tab
  static const presets = 'Ready-made';
  static const presetsHelp = 'Turn on the apps you want to unblock.';
  static const yourApps = 'Your apps and sites';
  static const yourAppsEmpty =
      'Add a game or app from your PC, or type a website that is blocked.';
  static const addApp = 'Add an app';
  static const addSite = 'Add website';
  static const siteLabel = 'Website';
  static const siteHint = 'example.com';
  static const siteInvalid =
      'That doesn\'t look like a website. Try something like example.com.';
  static const appInvalid = 'Pick a program that ends in .exe.';
  static const alreadyAdded = 'That one is already on the list.';
  static const pickAppTitle = 'Pick the game or app';
  static String remove(String name) => 'Remove $name';
  static String presetDetail(int apps, int sites) =>
      '${apps == 1 ? '1 program' : '$apps programs'}, ${sites == 1 ? '1 site' : '$sites sites'}';
  static const changeWhileOn = 'Changes apply the next time you connect.';

  // Check sheet
  static const check = 'Check connection';
  static const checkTitle = 'Connection check';
  static const checking = 'Checking your picked sites…';
  static const checkAgain = 'Check again';
  static const checkOk = 'Passed';
  static const checkWarn = 'Note';
  static const checkFail = 'Problem';

  // Settings tab
  static const appearance = 'Appearance';
  static const themeSystem = 'System';
  static const themeLight = 'Light';
  static const themeDark = 'Dark';
  static const pureBlack = 'Pure black';
  static const pureBlackHelp =
      'Dark mode uses true black. Looks best on OLED screens.';
  static const accent = 'Accent colour';
  static const accentWindows = 'Windows accent';
  static const accentCustom = 'Custom colour';
  static String accentNamed(String name) => '$name accent';
  static const customColor = 'Custom colour';
  static const hue = 'Hue';
  static const strength = 'Colour strength';
  static const brightness = 'Brightness';
  static const hexLabel = 'Hex code';
  static const hexInvalid = 'Use 6 hex digits, like #3F6CDB.';
  static const previewButton = 'Button';
  static const previewChip = 'Roblox';
  static String colorPreview(String hex) => 'Preview, $hex';
  static const cancel = 'Cancel';
  static const useColor = 'Use colour';
  static const startup = 'Startup';
  static const startWithWindows = 'Start with Windows';
  static const startWithWindowsHelp =
      'Opens in the tray when you sign in, without an admin prompt.';
  static const connectOnStart = 'Connect when it opens';
  static const connectOnStartHelp =
      'Turns SplitPass on as soon as it starts, with your last mode.';
  static const closeToTray = 'Keep running in the tray';
  static const closeToTrayHelp =
      'Closing the window leaves SplitPass in the tray. Quit from its menu.';

  // Tray
  static const trayOpen = 'Open SplitPass';
  static const trayQuit = 'Quit SplitPass';
  static String trayTooltip(String status) => 'SplitPass: $status';
  static const advanced = 'Advanced';
  static const strategy = 'Light mode method';
  static const strategyHelp =
      'If websites still don\'t load in light mode, try the next method.';
  static const strategy9 = 'Standard (-9)';
  static const strategy7 = 'Alternative (-7)';
  static const strategy5 = 'Compatible (-5)';
  static const viewLogs = 'View logs';
  static const viewLogsHelp = 'What the engine printed, for bug reports';
  static const logsTitle = 'Logs';
  static const logsEmpty =
      'Nothing logged yet. Connect once to see output here.';
  static const copyLogs = 'Copy';
  static const copied = 'Logs copied';
  static const about = 'About';
  static const licenses = 'Licenses';
  static const aboutLine =
      'Free and open source under the AGPL-3.0. Uses GoodbyeDPI, WinDivert and sing-box.';
}
