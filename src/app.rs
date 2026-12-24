//! The one window, its tray icon, and everything Windows tells us.
use crate::{
    autostart, check,
    config::data_dir,
    engine::{State, World},
    gfx::Surface,
    model::Model,
    sys,
    theme::Theme,
    ui::Input,
    view::{self, Next, View},
};
use std::{
    cell::RefCell,
    collections::VecDeque,
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicIsize, Ordering::Relaxed},
    },
};
use windows::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::*, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};
use windows::core::*;

pub enum Ev {
    /// The engine's status changed.
    Engine,
    Home(String),
    Checked(Vec<check::Line>),
    App(PathBuf),
    File(PathBuf),
    Server(std::result::Result<String, String>),
    Task(bool, std::result::Result<(), String>),
    Minimize,
    Close,
}

static MAIN: AtomicIsize = AtomicIsize::new(0);
static QUEUE: Mutex<VecDeque<Ev>> = Mutex::new(VecDeque::new());

/// Hand something to the window from any thread. Handled after the current message.
pub fn post(e: Ev) {
    QUEUE.lock().unwrap().push_back(e);
    let h = MAIN.load(Relaxed);
    if h != 0 {
        unsafe {
            let _ = PostMessageW(Some(HWND(h as _)), WM_EVENT, WPARAM(0), LPARAM(0));
        }
    }
}

const WM_EVENT: u32 = WM_APP + 1;
const WM_TRAY: u32 = WM_APP + 2;
/// Sent by a second copy: come to the front.
const WM_SHOW: u32 = WM_APP + 3;
/// Sent by the setup: disconnect and quit.
const WM_QUIT_APP: u32 = WM_APP + 4;
const CLASS: PCWSTR = w!("SplitPassWindow");
/// Held while the app runs. The name is the one the first version used, so an old copy counts.
pub const LOCK: PCWSTR = w!("Local\\SplitPass.SingleInstance");
const T_FRAME: usize = 1;
const T_TRIM: usize = 2;

struct App {
    model: Model,
    view: View,
    surface: Option<Surface>,
    /// What the tray icon shows now, so it is only touched when that changes.
    tray: Option<(bool, String)>,
    icons: [HICON; 2],
    /// The theme the window's frame was made for.
    frame: Option<Theme>,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static TASKBAR: u32 = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
}
/// Does nothing when the app is in the middle of something else.
fn with<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

/// Brings the window of the copy that is already running to the front.
pub fn wake_other() -> bool {
    unsafe {
        let Ok(h) = FindWindowW(CLASS, PCWSTR::null()) else {
            return false;
        };
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let _ = AllowSetForegroundWindow(pid);
        let _ = PostMessageW(Some(h), WM_SHOW, WPARAM(0), LPARAM(0));
        true
    }
}

/// Asks the copy that is already running to quit. False when it has no window yet.
pub fn quit_other() -> bool {
    unsafe {
        FindWindowW(CLASS, PCWSTR::null())
            .and_then(|h| PostMessageW(Some(h), WM_QUIT_APP, WPARAM(0), LPARAM(0)))
            .is_ok()
    }
}

pub fn run(hidden: bool) -> Result<()> {
    unsafe {
        let me: HINSTANCE = GetModuleHandleW(None)?.into();
        let c = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: me,
            lpszClassName: CLASS,
            hIcon: LoadIconW(Some(me), PCWSTR(1 as _)).unwrap_or_default(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            style: CS_DBLCLKS,
            ..Default::default()
        };
        RegisterClassW(&c);
        let style = WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX;
        let ex = WS_EX_NOREDIRECTIONBITMAP | WS_EX_APPWINDOW;
        let h = CreateWindowExW(
            ex,
            CLASS,
            w!("SplitPass"),
            style,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(me),
            None,
        )?;
        place(h, view::SIZE);
        let icon = |n: usize| {
            let size = GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem());
            LoadImageW(
                Some(me),
                PCWSTR(n as _),
                IMAGE_ICON,
                size,
                size,
                LR_DEFAULTCOLOR,
            )
            .map(|i| HICON(i.0))
            .unwrap_or_default()
        };
        let mut model = Model::new(data_dir().join("settings.json"), World::real());
        model.learn_home();
        if model.settings.autostart {
            // The folder may have moved since the task was made.
            model.set_autostart(true);
        }
        if model.settings.connect_on_start {
            model.toggle();
        }
        APP.set(Some(App {
            model,
            view: View::new(),
            surface: None,
            tray: None,
            icons: [icon(2), icon(3)],
            frame: None,
        }));
        MAIN.store(h.0 as isize, Relaxed);
        // Anything that came in while there was no window yet.
        let _ = PostMessageW(Some(h), WM_EVENT, WPARAM(0), LPARAM(0));
        with(|a| {
            a.dress(h);
            a.sync_tray(h);
        });
        if hidden {
            SetTimer(Some(h), T_TRIM, 3000, None);
        } else {
            show(h);
        }
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        Ok(())
    }
}

pub fn dpi(h: HWND) -> f32 {
    unsafe { GetDpiForWindow(h) }.max(96) as f32 / 96.0
}
/// In the middle of the screen the mouse is on.
pub fn place(h: HWND, size: (f32, f32)) {
    unsafe {
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let mut i = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let _ = GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTOPRIMARY), &mut i);
        let w = i.rcWork;
        // First onto that screen, so the window takes on its scale.
        let _ = SetWindowPos(
            h,
            None,
            w.left,
            w.top,
            10,
            10,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
        let k = dpi(h);
        let (cx, cy) = ((size.0 * k) as i32, (size.1 * k) as i32);
        let (x, y) = ((w.left + w.right - cx) / 2, (w.top + w.bottom - cy) / 2);
        let _ = SetWindowPos(
            h,
            None,
            x,
            y.max(w.top),
            cx,
            cy,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}
fn show(h: HWND) {
    unsafe {
        let _ = ShowWindow(
            h,
            if IsIconic(h).as_bool() {
                SW_RESTORE
            } else {
                SW_SHOW
            },
        );
        let _ = SetForegroundWindow(h);
    }
    redraw(h);
}
pub fn redraw(h: HWND) {
    unsafe {
        let _ = InvalidateRect(Some(h), None, false);
    }
}
fn hide(h: HWND) {
    unsafe {
        let _ = ShowWindow(h, SW_HIDE);
        let _ = KillTimer(Some(h), T_FRAME);
        SetTimer(Some(h), T_TRIM, 3000, None);
    }
    // Drawing takes most of the memory, and nobody is looking.
    with(|a| a.surface = None);
}
/// Off first, then gone.
fn quit(h: HWND) {
    hide(h);
    with(|a| {
        a.remove_tray(h);
        a.model.engine.quit();
    });
    unsafe {
        let _ = DestroyWindow(h);
    }
}

impl App {
    fn draw(&mut self, h: HWND) {
        self.dress(h);
        let k = dpi(h);
        let (w, t) = ((view::SIZE.0 * k) as u32, (view::SIZE.1 * k) as u32);
        if self.surface.is_none() {
            self.surface = Surface::new(h, w, t, k).ok();
        }
        let next = self
            .surface
            .as_mut()
            .ok_or(Error::from(E_FAIL))
            .and_then(|s| {
                s.resize(w, t, k)?;
                self.view.still = !animations();
                s.begin();
                let next = self.view.draw(h, s, &mut self.model);
                s.end().map(|_| next)
            });
        unsafe {
            match next {
                Ok(Next::Idle) => {
                    let _ = KillTimer(Some(h), T_FRAME);
                }
                Ok(Next::Now) => redraw(h),
                Ok(Next::After(ms)) => {
                    SetTimer(Some(h), T_FRAME, ms, None);
                }
                Err(_) => {
                    // The graphics device went away; make a new one in a moment.
                    self.surface = None;
                    SetTimer(Some(h), T_FRAME, 500, None);
                }
            }
        }
    }
    fn handle(&mut self, e: Ev, h: HWND) {
        let m = &mut self.model;
        match e {
            Ev::Engine => m.refresh(),
            // An answer that comes after connecting is about the tunnel.
            Ev::Home(c) if m.status.state == State::Off => m.home = Some(c),
            Ev::Home(_) => {}
            Ev::Checked(l) => m.checked = Some(l),
            Ev::App(p) => m.add_app(&p),
            Ev::File(p) => m.import(p),
            Ev::Server(r) => m.imported(r),
            Ev::Task(on, r) => m.autostart_done(on, r),
            Ev::Minimize => unsafe {
                let _ = PostMessageW(
                    Some(h),
                    WM_SYSCOMMAND,
                    WPARAM(SC_MINIMIZE as usize),
                    LPARAM(0),
                );
            },
            Ev::Close => unsafe {
                let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
            },
        }
    }
    fn dress(&mut self, h: HWND) {
        let t = Theme::of(&self.model.settings);
        if self.frame.replace(t) != Some(t) {
            dress(h, &t);
        }
    }

    // ---- tray ----

    fn icon(&self, h: HWND) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: h,
            uID: 1,
            ..Default::default()
        }
    }
    fn sync_tray(&mut self, h: HWND) {
        let mode = if self.model.light() { "Light" } else { "Full" };
        let state = match self.model.status.state {
            State::Off => "Off".to_string(),
            State::Starting => "Starting up".into(),
            State::On => format!("On ({mode})"),
            State::Stopping => "Stopping".into(),
            State::Failed => "Couldn't connect".into(),
        };
        let want = (
            self.model.status.state == State::On,
            format!("SplitPass: {state}"),
        );
        if self.tray.as_ref() == Some(&want) {
            return;
        }
        let mut d = self.icon(h);
        d.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE | NIF_SHOWTIP;
        d.uCallbackMessage = WM_TRAY;
        d.hIcon = self.icons[want.0 as usize];
        for (to, c) in d.szTip.iter_mut().take(127).zip(want.1.encode_utf16()) {
            *to = c;
        }
        unsafe {
            let done = if self.tray.is_some() {
                Shell_NotifyIconW(NIM_MODIFY, &d).as_bool()
            } else {
                let ok = Shell_NotifyIconW(NIM_ADD, &d).as_bool();
                d.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                let _ = Shell_NotifyIconW(NIM_SETVERSION, &d);
                ok
            };
            self.tray = done.then_some(want);
        }
    }
    fn remove_tray(&mut self, h: HWND) {
        if self.tray.take().is_some() {
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &self.icon(h));
            }
        }
    }
}

/// Windows runs this menu itself, so the app must not be borrowed meanwhile.
fn tray_menu(h: HWND) {
    let Some((state, can)) = with(|a| (a.model.status.state, a.model.blocked().is_none())) else {
        return;
    };
    let on = matches!(state, State::On | State::Starting);
    let ready = state != State::Stopping && (on || can);
    unsafe {
        let Ok(m) = CreatePopupMenu() else { return };
        let _ = AppendMenuW(m, MF_STRING, 1, w!("Open SplitPass"));
        let _ = AppendMenuW(
            m,
            MF_STRING | if ready { MF_ENABLED } else { MF_GRAYED },
            2,
            if on { w!("Disconnect") } else { w!("Connect") },
        );
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(m, MF_STRING, 3, w!("Quit SplitPass"));
        let _ = SetMenuDefaultItem(m, 1, 0);
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        // Otherwise the menu stays open when you click elsewhere.
        let _ = SetForegroundWindow(h);
        let pick = TrackPopupMenu(
            m,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
            p.x,
            p.y,
            None,
            h,
            None,
        );
        let _ = DestroyMenu(m);
        match pick.0 {
            1 => show(h),
            2 => {
                with(|a| {
                    a.model.toggle();
                    a.sync_tray(h);
                });
                redraw(h);
            }
            3 => quit(h),
            _ => {}
        }
    }
}

pub fn animations() -> bool {
    let mut on = BOOL(1);
    unsafe {
        let f = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0);
        let _ = SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut on as *mut _ as _),
            f,
        );
    }
    on.as_bool()
}

/// Round corners, a shadow and a frame that fits the theme.
pub fn dress(h: HWND, t: &Theme) {
    let edge = t.bg.mix(t.text, 0.16).to_hex();
    let edge = ((edge & 0xFF) << 16) | (edge & 0xFF00) | (edge >> 16);
    fn set<T>(h: HWND, a: DWMWINDOWATTRIBUTE, v: T) {
        unsafe {
            let _ = DwmSetWindowAttribute(h, a, &v as *const T as _, size_of::<T>() as u32);
        }
    }
    set(h, DWMWA_USE_IMMERSIVE_DARK_MODE, BOOL::from(t.dark));
    set(h, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND);
    set(h, DWMWA_BORDER_COLOR, edge);
    let one = MARGINS {
        cxLeftWidth: 1,
        cxRightWidth: 1,
        cyTopHeight: 1,
        cyBottomHeight: 1,
    };
    unsafe {
        let _ = DwmExtendFrameIntoClientArea(h, &one);
    }
}
/// The title bar drags the window, except where its buttons are.
pub fn drag_area(h: HWND, l: LPARAM) -> LRESULT {
    let mut p = POINT {
        x: (l.0 as i16) as i32,
        y: ((l.0 >> 16) as i16) as i32,
    };
    let _ = unsafe { ScreenToClient(h, &mut p) };
    let k = dpi(h);
    let drag = (p.y as f32) < view::BAR * k && (p.x as f32) < view::DRAG * k;
    LRESULT(if drag { HTCAPTION } else { HTCLIENT } as isize)
}
/// Keeps `size` when the window moves to a screen with another scale.
pub fn rescale(h: HWND, w: WPARAM, l: LPARAM, size: (f32, f32)) {
    let k = (w.0 & 0xFFFF) as f32 / 96.0;
    let (cx, cy) = ((size.0 * k) as i32, (size.1 * k) as i32);
    unsafe {
        let to = &*(l.0 as *const RECT);
        let keep = SWP_NOZORDER | SWP_NOACTIVATE;
        let _ = SetWindowPos(h, None, to.left, to.top, cx, cy, keep);
    }
    redraw(h);
}
/// Takes in what the mouse and keyboard did. False for any other message.
pub fn feed(h: HWND, m: u32, w: WPARAM, l: LPARAM, i: &mut Input) -> bool {
    let at = || {
        let k = dpi(h);
        ((l.0 as i16) as f32 / k, ((l.0 >> 16) as i16) as f32 / k)
    };
    unsafe {
        match m {
            WM_MOUSEMOVE => {
                (i.x, i.y) = at();
                if !std::mem::replace(&mut i.inside, true) {
                    let mut t = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: h,
                        dwHoverTime: 0,
                    };
                    let _ = TrackMouseEvent(&mut t);
                }
            }
            WM_MOUSELEAVE => i.inside = false,
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_LBUTTONUP => {
                (i.x, i.y) = at();
                i.inside = true;
                if m == WM_LBUTTONUP {
                    let _ = ReleaseCapture();
                    i.released = true;
                } else {
                    SetCapture(h);
                    i.pressed = true;
                }
            }
            WM_MOUSEWHEEL => i.wheel += ((w.0 >> 16) as i16) as f32 / 120.0,
            WM_KEYDOWN => {
                let held = |k: VIRTUAL_KEY| GetKeyState(k.0 as i32) < 0;
                i.keys.push((w.0 as u16, held(VK_CONTROL), held(VK_SHIFT)));
            }
            _ => return false,
        }
    }
    true
}

extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let rest = || unsafe { DefWindowProcW(h, m, w, l) };
    let input = |f: &dyn Fn(&mut App)| {
        with(f);
        redraw(h);
        LRESULT(0)
    };
    unsafe {
        match m {
            WM_PAINT => {
                let _ = ValidateRect(Some(h), None);
                if IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() {
                    with(|a| a.draw(h));
                }
                LRESULT(0)
            }
            WM_EVENT => {
                loop {
                    // Not in the `while let`: the lock would be held while handling it.
                    let next = QUEUE.lock().unwrap().pop_front();
                    let Some(e) = next else { break };
                    with(|a| {
                        a.handle(e, h);
                        a.sync_tray(h);
                    });
                }
                redraw(h);
                LRESULT(0)
            }
            WM_TIMER => {
                let _ = KillTimer(Some(h), w.0);
                if w.0 == T_FRAME {
                    redraw(h);
                } else if !IsWindowVisible(h).as_bool() {
                    sys::trim_memory();
                }
                LRESULT(0)
            }
            WM_ERASEBKGND => LRESULT(1),
            WM_NCHITTEST => drag_area(h, l),
            WM_ACTIVATE => {
                let on = w.0 & 0xFFFF != 0;
                with(|a| a.view.front = on);
                redraw(h);
                rest()
            }
            WM_MOUSEMOVE | WM_MOUSELEAVE | WM_MOUSEWHEEL => input(&|a| {
                feed(h, m, w, l, &mut a.view.input);
            }),
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_LBUTTONUP => {
                with(|a| {
                    feed(h, m, w, l, &mut a.view.input);
                    // Draw right away so a fast click is never lost between two frames.
                    a.draw(h);
                });
                LRESULT(0)
            }
            WM_KEYDOWN => {
                with(|a| {
                    if w.0 as u16 == VK_ESCAPE.0 && !a.view.mem.wants_escape() {
                        a.view.escape();
                    } else {
                        feed(h, m, w, l, &mut a.view.input);
                    }
                    a.draw(h);
                });
                LRESULT(0)
            }
            WM_CHAR => input(&|a| {
                let (i, v) = (&mut a.view.input, w.0 as u32);
                let full = if (0xDC00..0xE000).contains(&v) {
                    0x10000 + ((i.half & 0x3FF) << 10) + (v & 0x3FF)
                } else {
                    v
                };
                i.half = v;
                i.chars.extend(char::from_u32(full));
            }),
            WM_DPICHANGED => {
                rescale(h, w, l, view::SIZE);
                LRESULT(0)
            }
            WM_SIZE | WM_SETTINGCHANGE | WM_THEMECHANGED | WM_DWMCOLORIZATIONCOLORCHANGED => {
                redraw(h);
                LRESULT(0)
            }
            WM_TRAY => {
                match l.0 as u32 & 0xFFFF {
                    WM_CONTEXTMENU => tray_menu(h),
                    // Mouse and keyboard.
                    x if x == NIN_SELECT || x == NIN_SELECT + 1 => show(h),
                    _ => {}
                }
                LRESULT(0)
            }
            WM_SHOW => {
                show(h);
                LRESULT(0)
            }
            WM_QUIT_APP => {
                quit(h);
                LRESULT(0)
            }
            WM_CLOSE => {
                if with(|a| a.model.settings.close_to_tray).unwrap_or(false) {
                    hide(h)
                } else {
                    quit(h)
                }
                LRESULT(0)
            }
            WM_ENDSESSION if w.0 != 0 => {
                with(|a| a.model.engine.quit());
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ if m == TASKBAR.with(|t| *t) => {
                // Explorer restarted and forgot our icon.
                with(|a| {
                    a.tray = None;
                    a.sync_tray(h);
                });
                LRESULT(0)
            }
            _ => rest(),
        }
    }
}

/// The argument of the start-up task.
pub fn starts_hidden(args: &[String]) -> bool {
    args.iter().any(|a| a == autostart::TRAY)
}
