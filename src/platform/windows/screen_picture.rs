//! A picture over the whole monitor (U10d, ADR-0038 §11): the owner's friend's real full screen in
//! the pictures plugin. A top-level window of the program's own without frames over the monitor the
//! program is shown on, topmost while the program's window (the console's, or the terminal's that
//! holds it) is in front and hidden while another is. It is never activated, so the keys stay the
//! console's and reach the program as ever; its clicks and the wheel are put into the console's input
//! as the console's own mouse events, so the plugin hears them as before (the middle button back).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BLACK_BRUSH, BeginPaint, EndPaint, FillRect, GetMonitorInfoW, GetStockObject, HBRUSH, HDC,
    InvalidateRect, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow, PAINTSTRUCT,
};
use windows_sys::Win32::System::Console::{
    CONSOLE_SCREEN_BUFFER_INFO, COORD, FROM_LEFT_1ST_BUTTON_PRESSED, FROM_LEFT_2ND_BUTTON_PRESSED,
    GetConsoleScreenBufferInfo, GetConsoleWindow, GetStdHandle, INPUT_RECORD, LEFT_ALT_PRESSED,
    LEFT_CTRL_PRESSED, MOUSE_EVENT, MOUSE_WHEELED, RIGHTMOST_BUTTON_PRESSED, SHIFT_PRESSED,
    STD_OUTPUT_HANDLE, WriteConsoleInputW,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemServices::{
    MK_CONTROL, MK_LBUTTON, MK_MBUTTON, MK_RBUTTON, MK_SHIFT,
};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_MENU};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GA_ROOTOWNER, GetAncestor, GetClientRect,
    GetForegroundWindow, GetMessageW, HWND_TOPMOST, IDC_ARROW, IsWindowVisible, LoadCursorW,
    MA_NOACTIVATE, MSG, PostMessageW, RegisterClassExW, SW_HIDE, SWP_NOACTIVATE, SWP_SHOWWINDOW,
    SetTimer, SetWindowPos, ShowWindow, TranslateMessage, WM_APP, WM_ERASEBKGND, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEWHEEL, WM_PAINT,
    WM_PRINTCLIENT, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_TIMER, WNDCLASSEXW, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use super::picture_window::stretch;

/// The window's message: show what [`SHOWN`] holds, or hide.
const WM_UPDATE: u32 = WM_APP + 1;
/// How often the window looks whether the program is still in front, in milliseconds.
const FRONT_CHECK: u32 = 200;

/// The picture shown: its pixels' size and the pixels (blue, green, red and a byte left), the program's
/// window it stands over.
struct Shown {
    size: (u32, u32),
    bgra: Arc<Vec<u8>>,
    front: usize,
    /// Which picture this is: each one shown has the next number.
    generation: u64,
}

static SHOWN: Mutex<Option<Shown>> = Mutex::new(None);
/// The window, made at the first picture (0: it could not be made).
static WINDOW: OnceLock<usize> = OnceLock::new();

/// The program's window: the console's, or the terminal's that holds its pseudo console (Windows
/// Terminal owns it); null where the system tells neither (another terminal's hidden pseudo console:
/// review of U10 B2 - the window in front then may be any, so the plugin's own full screen is used).
fn front_window() -> HWND {
    // SAFETY: plain calls; a handle that is gone makes them fail.
    unsafe {
        let console = GetConsoleWindow();
        let root = if console.is_null() {
            console
        } else {
            GetAncestor(console, GA_ROOTOWNER)
        };
        if !root.is_null() && IsWindowVisible(root) != 0 {
            root
        } else {
            std::ptr::null_mut()
        }
    }
}

/// The monitor's rectangle in its own pixels: the one `window` is on (asked as a per-monitor aware
/// thread, so not scaled).
fn monitor_of(window: HWND) -> Option<RECT> {
    // SAFETY: plain calls and a plain structure the call fills; the thread's awareness put back.
    unsafe {
        let before = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = u32::try_from(std::mem::size_of::<MONITORINFO>()).unwrap_or(0);
        let read = !monitor.is_null() && GetMonitorInfoW(monitor, &raw mut info) != 0;
        if !before.is_null() {
            SetThreadDpiAwarenessContext(before);
        }
        read.then_some(info.rcMonitor)
    }
}

/// The pixels of the monitor the program is shown on; none when there is no window of it.
pub fn screen_pixels() -> Option<(u32, u32)> {
    let front = front_window();
    if front.is_null() {
        return None;
    }
    let rect = monitor_of(front)?;
    let size = (
        u32::try_from(rect.right - rect.left).ok()?,
        u32::try_from(rect.bottom - rect.top).ok()?,
    );
    (size.0 > 0 && size.1 > 0).then_some(size)
}

/// `bgra` of `size` shown over the whole monitor while the program is in front; the program's window
/// is the one found when the picture first came up.
pub fn show_screen_picture(size: (u32, u32), bgra: Vec<u8>) {
    static GENERATION: AtomicU64 = AtomicU64::new(0);
    if let Ok(mut shown) = SHOWN.lock() {
        let front = (shown.as_ref()).map_or_else(|| front_window() as usize, |shown| shown.front);
        *shown = Some(Shown {
            size,
            bgra: Arc::new(bgra),
            front,
            generation: GENERATION.fetch_add(1, Ordering::Relaxed) + 1,
        });
    }
    tell(window());
}

/// The picture over the monitor taken away.
pub fn hide_screen_picture() {
    if let Ok(mut shown) = SHOWN.lock() {
        *shown = None;
    }
    tell(WINDOW.get().copied().unwrap_or(0));
}

fn tell(window: usize) {
    if window != 0 {
        // SAFETY: the window made below; a message posted to one that is gone fails.
        unsafe { PostMessageW(window as HWND, WM_UPDATE, 0, 0) };
    }
}

/// The window, made on its thread the first time (waited for a second at most).
fn window() -> usize {
    *WINDOW.get_or_init(|| {
        let (reply, made) = channel();
        let started = std::thread::Builder::new()
            .name("screen-picture".to_string())
            .spawn(move || run(&reply));
        if started.is_err() {
            return 0;
        }
        made.recv_timeout(Duration::from_secs(1)).unwrap_or(0)
    })
}

/// The window's thread: the window made (per-monitor aware: its place in the monitor's own pixels)
/// and its messages handled until the program ends.
fn run(reply: &Sender<usize>) {
    let class: Vec<u16> = "NovaCommanderScreenPicture"
        .encode_utf16()
        .chain(Some(0))
        .collect();
    // SAFETY: none of the calls keeps a pointer past its return but the class's name, alive here
    // for the thread's life; the window procedure is a plain function.
    let window = unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(std::ptr::null());
        let mut info: WNDCLASSEXW = std::mem::zeroed();
        info.cbSize = u32::try_from(std::mem::size_of::<WNDCLASSEXW>()).unwrap_or(0);
        info.lpfnWndProc = Some(procedure);
        info.hInstance = instance;
        info.hCursor = LoadCursorW(std::ptr::null_mut(), IDC_ARROW);
        info.lpszClassName = class.as_ptr();
        RegisterClassExW(&raw const info);
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            class.as_ptr(),
            std::ptr::null(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        )
    };
    let _ = reply.send(window as usize);
    if window.is_null() {
        return;
    }
    // SAFETY: the window this thread made; a plain structure the calls fill; the loop ends when the
    // thread's queue is gone.
    unsafe {
        SetTimer(window, 1, FRONT_CHECK, None);
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&raw mut message, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&raw const message);
            DispatchMessageW(&raw const message);
        }
    }
}

/// The window's procedure: its place taken, its pixels painted, never activated, the mouse put into
/// the console's input.
unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_UPDATE | WM_TIMER => {
            place(window);
            0
        }
        WM_PAINT => {
            paint(window);
            0
        }
        WM_PRINTCLIENT => {
            draw(window, wparam as HDC);
            0
        }
        WM_ERASEBKGND => 1,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN | WM_RBUTTONUP | WM_MBUTTONDOWN
        | WM_MBUTTONUP | WM_MOUSEWHEEL => {
            pass_mouse(window, message, wparam, lparam);
            0
        }
        // SAFETY: the window's own message passed on.
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

/// The window over the monitor of the program's window while that is in front, hidden else or when
/// there is no picture.
fn place(window: HWND) {
    let front = SHOWN
        .lock()
        .ok()
        .and_then(|shown| shown.as_ref().map(|shown| shown.front));
    // SAFETY: plain calls on the window this thread made and the program's window.
    unsafe {
        let ahead = GetForegroundWindow();
        let shown =
            front.filter(|&front| front != 0 && (ahead as usize == front || ahead == window));
        match shown.and_then(|front| monitor_of(front as HWND)) {
            Some(rect) => {
                SetWindowPos(
                    window,
                    HWND_TOPMOST,
                    rect.left,
                    rect.top,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
                if changed_since_painted() {
                    InvalidateRect(window, std::ptr::null(), 0);
                }
            }
            None => {
                ShowWindow(window, SW_HIDE);
            }
        }
    }
}

/// Whether the picture changed since the window last painted it.
fn changed_since_painted() -> bool {
    static PAINTED: Mutex<u64> = Mutex::new(0);
    let now = (SHOWN.lock().ok()).and_then(|shown| shown.as_ref().map(|shown| shown.generation));
    let now = now.unwrap_or(0);
    let mut painted = PAINTED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let changed = *painted != now;
    *painted = now;
    changed
}

/// The picture fitted in the window, its proportions kept, black around it.
fn paint(window: HWND) {
    // SAFETY: the window this thread made; a plain structure the calls fill.
    unsafe {
        let mut paint: PAINTSTRUCT = std::mem::zeroed();
        let context = BeginPaint(window, &raw mut paint);
        draw(window, context);
        EndPaint(window, &raw const paint);
    }
}

/// The picture drawn into `context` (the window's paint, or a capture's `WM_PRINTCLIENT`).
fn draw(window: HWND, context: HDC) {
    // SAFETY: the window this thread made and a device context for it; the rectangle a plain one the
    // call fills; the pixels stay locked through the call that reads them.
    unsafe {
        let mut client: RECT = std::mem::zeroed();
        GetClientRect(window, &raw mut client);
        FillRect(
            context,
            &raw const client,
            GetStockObject(BLACK_BRUSH) as HBRUSH,
        );
        if let Ok(shown) = SHOWN.lock()
            && let Some(shown) = shown.as_ref()
        {
            let area = (client.right - client.left, client.bottom - client.top);
            stretch(context, fitted(shown.size, area), shown.size, &shown.bgra);
        }
    }
}

/// A picture of `size` fitted in `area`, centred, its proportions kept: left, top, width, height.
fn fitted(size: (u32, u32), area: (i32, i32)) -> (i32, i32, i32, i32) {
    let (width, height) = (f64::from(size.0.max(1)), f64::from(size.1.max(1)));
    let (wide, high) = (f64::from(area.0.max(0)), f64::from(area.1.max(0)));
    let scale = (wide / width).min(high / height);
    // Within the area by the scale chosen.
    let (shown_wide, shown_high) = (
        (width * scale).round() as i32,
        (height * scale).round() as i32,
    );
    (
        (area.0 - shown_wide) / 2,
        (area.1 - shown_high) / 2,
        shown_wide,
        shown_high,
    )
}

/// A click or the wheel over the window put into the console's input as the console's own mouse
/// event, at the cell under it (the window's pixels spread over the console's cells).
fn pass_mouse(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) {
    // SAFETY: a plain call.
    let alt = unsafe { GetKeyState(i32::from(VK_MENU)) } < 0;
    let (state, control, flags) = console_mouse(message, wparam, alt);
    // The client's point for a click; the wheel's comes in the screen's, the middle taken then.
    let point = if message == WM_MOUSEWHEEL {
        None
    } else {
        Some(((lparam & 0xFFFF) as i16, ((lparam >> 16) & 0xFFFF) as i16))
    };
    put_mouse(cell_under(window, point), (state, control, flags));
}

/// The console's button state, control keys and flags of a mouse message: the buttons and Shift and
/// Ctrl as the message's `wparam` holds them after it (review of U10 B3: a button let go over
/// another window left a remembered one held), Alt as told, the wheel's turn in the high word.
fn console_mouse(message: u32, wparam: WPARAM, alt: bool) -> (u32, u32, u32) {
    let keys = (wparam & 0xFFFF) as u32;
    let pairs = [
        (MK_LBUTTON, FROM_LEFT_1ST_BUTTON_PRESSED),
        (MK_RBUTTON, RIGHTMOST_BUTTON_PRESSED),
        (MK_MBUTTON, FROM_LEFT_2ND_BUTTON_PRESSED),
    ];
    let buttons = (pairs.iter())
        .filter(|(key, _)| keys & key != 0)
        .fold(0, |held, (_, button)| held | button);
    let control = [
        (keys & MK_SHIFT != 0, SHIFT_PRESSED),
        (keys & MK_CONTROL != 0, LEFT_CTRL_PRESSED),
        (alt, LEFT_ALT_PRESSED),
    ]
    .iter()
    .filter(|(held, _)| *held)
    .fold(0, |state, (_, flag)| state | flag);
    if message == WM_MOUSEWHEEL {
        (
            (wparam as u32) & 0xFFFF_0000 | buttons,
            control,
            MOUSE_WHEELED,
        )
    } else {
        (buttons, control, 0)
    }
}

/// The console's cell under `point` of the window (none: its middle).
fn cell_under(window: HWND, point: Option<(i16, i16)>) -> COORD {
    // SAFETY: plain structures the calls fill.
    unsafe {
        let mut client: RECT = std::mem::zeroed();
        GetClientRect(window, &raw mut client);
        let mut info: CONSOLE_SCREEN_BUFFER_INFO = std::mem::zeroed();
        GetConsoleScreenBufferInfo(GetStdHandle(STD_OUTPUT_HANDLE), &raw mut info);
        let view = info.srWindow;
        let cells = (
            i32::from(view.Right - view.Left + 1).max(1),
            i32::from(view.Bottom - view.Top + 1).max(1),
        );
        let size = (client.right.max(1), client.bottom.max(1));
        let (x, y) = point.map_or((size.0 / 2, size.1 / 2), |(x, y)| {
            (i32::from(x), i32::from(y))
        });
        let column = (x.clamp(0, size.0 - 1) * cells.0 / size.0).clamp(0, cells.0 - 1);
        let row = (y.clamp(0, size.1 - 1) * cells.1 / size.1).clamp(0, cells.1 - 1);
        // In the buffer's cells, as the console tells a click (the reader takes the view's place off).
        COORD {
            X: i16::try_from(column + i32::from(view.Left)).unwrap_or(0),
            Y: i16::try_from(row + i32::from(view.Top)).unwrap_or(0),
        }
    }
}

/// A mouse event (its buttons, control keys and flags) written into the console's input, `CONIN$`
/// as the reader's (review of U10: the standard input may be redirected).
fn put_mouse(at: COORD, (buttons, control, flags): (u32, u32, u32)) {
    let Ok(input) = super::console_input::input_handle() else {
        return;
    };
    // SAFETY: a plain record filled here; the console's input handle; the count's place.
    unsafe {
        let mut record: INPUT_RECORD = std::mem::zeroed();
        record.EventType = MOUSE_EVENT as u16;
        record.Event.MouseEvent.dwMousePosition = at;
        record.Event.MouseEvent.dwButtonState = buttons;
        record.Event.MouseEvent.dwControlKeyState = control;
        record.Event.MouseEvent.dwEventFlags = flags;
        let mut written = 0;
        WriteConsoleInputW(input, &raw const record, 1, &raw mut written);
    }
}

#[cfg(test)]
#[path = "screen_picture_tests.rs"]
mod tests;
