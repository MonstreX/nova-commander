//! A picture in real pixels over the classic console (U7c, ADR-0038 §8): a child window of the
//! console's own, as FAR's PictureView draws (`PictureView_Display.cpp`: a `WS_CHILDWINDOW` of FAR's
//! console window). Ours is layered and transparent to the mouse (a click goes on to the console, which
//! tells the program as before), never activated, and lives on a thread of its own with its message
//! loop; the console's text drawn under it never covers it. Its place is the picture's cells by the
//! console's font cell.

use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use windows_sys::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, DIB_RGB_COLORS, EndPaint, HALFTONE, HDC,
    InvalidateRect, PAINTSTRUCT, SRCCOPY, SetStretchBltMode, StretchDIBits,
};
use windows_sys::Win32::System::Console::{
    CONSOLE_FONT_INFOEX, GetConsoleWindow, GetCurrentConsoleFontEx, GetStdHandle, STD_OUTPUT_HANDLE,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClientRect, GetMessageW, HWND_TOP,
    IsWindowVisible, LWA_ALPHA, MSG, PostMessageW, RegisterClassExW, SW_HIDE, SWP_NOACTIVATE,
    SWP_SHOWWINDOW, SetLayeredWindowAttributes, SetWindowPos, ShowWindow, TranslateMessage, WM_APP,
    WM_ERASEBKGND, WM_PAINT, WNDCLASSEXW, WS_CHILD, WS_CLIPSIBLINGS, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TRANSPARENT,
};

/// The window's message: show what [`SHOWN`] holds, or hide.
const WM_UPDATE: u32 = WM_APP + 1;

/// A picture to show: its first cell and its cells on the console's screen, its pixels' size and the
/// pixels, blue, green, red and a byte left, top row first.
struct Shown {
    at: (u16, u16),
    cells: (u16, u16),
    size: (u32, u32),
    bgra: Arc<Vec<u8>>,
}

static SHOWN: Mutex<Option<Shown>> = Mutex::new(None);
/// The window, made at the first picture (0: it could not be made).
static WINDOW: OnceLock<usize> = OnceLock::new();

/// A cell's pixels in the classic console this program shows in (its font's cell), none in another
/// terminal (Windows Terminal draws sixel; a pseudo console's window is hidden).
pub fn console_picture_cell() -> Option<(u16, u16)> {
    // SAFETY: GetConsoleWindow takes no arguments.
    let console = unsafe { GetConsoleWindow() };
    // SAFETY: a window handle the system gave; the call fails on one that is gone.
    if console.is_null() || unsafe { IsWindowVisible(console) } == 0 {
        return None;
    }
    if super::console::shown_by_windows_terminal() == Some(true) {
        return None;
    }
    font_cell()
}

/// `bgra` of `size` shown over the console's cells `cells` from `at`.
pub fn show_console_picture(at: (u16, u16), cells: (u16, u16), size: (u32, u32), bgra: Vec<u8>) {
    if let Ok(mut shown) = SHOWN.lock() {
        *shown = Some(Shown {
            at,
            cells,
            size,
            bgra: Arc::new(bgra),
        });
    }
    tell(window());
}

/// The picture over the console taken away.
pub fn hide_console_picture() {
    if let Ok(mut shown) = SHOWN.lock() {
        *shown = None;
    }
    tell(WINDOW.get().copied().unwrap_or(0));
}

/// The window asked to show what [`SHOWN`] holds now.
fn tell(window: usize) {
    if window != 0 {
        // SAFETY: the window made below; a message posted to one that is gone fails.
        unsafe { PostMessageW(window as HWND, WM_UPDATE, 0, 0) };
    }
}

/// The console's font cell in pixels.
fn font_cell() -> Option<(u16, u16)> {
    // SAFETY: a plain structure the call fills.
    let mut font: CONSOLE_FONT_INFOEX = unsafe { std::mem::zeroed() };
    font.cbSize = u32::try_from(std::mem::size_of::<CONSOLE_FONT_INFOEX>()).unwrap_or(0);
    // SAFETY: the standard output's handle and room for the answer.
    let read =
        unsafe { GetCurrentConsoleFontEx(GetStdHandle(STD_OUTPUT_HANDLE), 0, &raw mut font) };
    let size = font.dwFontSize;
    let cell = (u16::try_from(size.X).ok()?, u16::try_from(size.Y).ok()?);
    (read != 0 && cell.0 > 0 && cell.1 > 0).then_some(cell)
}

/// The window, made on its thread the first time (waited for a second at most).
fn window() -> usize {
    *WINDOW.get_or_init(|| {
        let (reply, made) = channel();
        let started = std::thread::Builder::new()
            .name("console-picture".to_string())
            .spawn(move || run(&reply));
        if started.is_err() {
            return 0;
        }
        made.recv_timeout(Duration::from_secs(1)).unwrap_or(0)
    })
}

/// `text` as a C wide string.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

/// The window's thread: the window made over the console's and its messages handled until the program
/// ends.
fn run(reply: &Sender<usize>) {
    let class = wide("NovaCommanderPicture");
    // SAFETY: none of the calls keeps a pointer past its return but the class's name, alive here
    // for the thread's life; the window procedure is a plain function.
    let window = unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let mut info: WNDCLASSEXW = std::mem::zeroed();
        info.cbSize = u32::try_from(std::mem::size_of::<WNDCLASSEXW>()).unwrap_or(0);
        info.lpfnWndProc = Some(procedure);
        info.hInstance = instance;
        info.lpszClassName = class.as_ptr();
        RegisterClassExW(&raw const info);
        // The window's pixels the screen's, as the console's font cell is (its own awareness); where
        // the system refuses a child of another awareness than its parent's, the thread's own.
        let before = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let mut window = make(&class, instance);
        if window.is_null() && !before.is_null() {
            SetThreadDpiAwarenessContext(before);
            window = make(&class, instance);
        }
        if !window.is_null() {
            SetLayeredWindowAttributes(window, 0, 255, LWA_ALPHA);
        }
        window
    };
    let _ = reply.send(window as usize);
    if window.is_null() {
        return;
    }
    // SAFETY: a plain structure the calls fill; the loop ends when the thread's queue is gone.
    unsafe {
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&raw mut message, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&raw const message);
            DispatchMessageW(&raw const message);
        }
    }
}

/// The window of `class` made over the console's: a child of it, layered, transparent to the mouse,
/// never activated, hidden until a picture is shown.
fn make(class: &[u16], instance: HINSTANCE) -> HWND {
    // SAFETY: the class's name alive through the call; the console's window the system's.
    unsafe {
        CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT,
            class.as_ptr(),
            std::ptr::null(),
            WS_CHILD | WS_CLIPSIBLINGS,
            0,
            0,
            1,
            1,
            GetConsoleWindow(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        )
    }
}

/// The window's procedure: its place taken, its pixels painted, no background erased.
unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_UPDATE => {
            place(window);
            0
        }
        WM_PAINT => {
            paint(window);
            0
        }
        WM_ERASEBKGND => 1,
        // SAFETY: the window's own message passed on.
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

/// The window put over the picture's cells and painted anew, or hidden.
fn place(window: HWND) {
    let wanted = SHOWN
        .lock()
        .ok()
        .and_then(|shown| shown.as_ref().map(|shown| (shown.at, shown.cells)));
    let rect = wanted.zip(font_cell()).map(|((at, cells), cell)| {
        let pixels = |cells: u16, cell: u16| i32::from(cells) * i32::from(cell);
        (
            pixels(at.0, cell.0),
            pixels(at.1, cell.1),
            pixels(cells.0, cell.0),
            pixels(cells.1, cell.1),
        )
    });
    // SAFETY: the window this thread made.
    unsafe {
        match rect {
            Some((x, y, width, height)) => {
                SetWindowPos(
                    window,
                    HWND_TOP,
                    x,
                    y,
                    width,
                    height,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
                InvalidateRect(window, std::ptr::null(), 0);
            }
            None => {
                ShowWindow(window, SW_HIDE);
            }
        }
    }
}

/// The picture's pixels stretched over the window's client area.
fn paint(window: HWND) {
    // SAFETY: the window this thread made; the paint structure and the rectangle are plain ones the
    // calls fill; the pixels stay locked through the call that reads them.
    unsafe {
        let mut paint: PAINTSTRUCT = std::mem::zeroed();
        let context = BeginPaint(window, &raw mut paint);
        let mut client: RECT = std::mem::zeroed();
        GetClientRect(window, &raw mut client);
        if let Ok(shown) = SHOWN.lock()
            && let Some(shown) = shown.as_ref()
        {
            let place = (0, 0, client.right - client.left, client.bottom - client.top);
            stretch(context, place, shown.size, &shown.bgra);
        }
        EndPaint(window, &raw const paint);
    }
}

/// `bgra` of `size` (blue, green, red and a byte left, top row first) stretched over `place` (left,
/// top, width, height) of the device context `context`; nothing when the pixels are not the size's.
pub(super) fn stretch(context: HDC, place: (i32, i32, i32, i32), size: (u32, u32), bgra: &[u8]) {
    let (Ok(width), Ok(height)) = (i32::try_from(size.0), i32::try_from(size.1)) else {
        return;
    };
    if (bgra.len() as u64) < u64::from(size.0) * u64::from(size.1) * 4 {
        return;
    }
    // SAFETY: a plain structure filled here; the pixels hold the size's rows through the call.
    unsafe {
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: u32::try_from(std::mem::size_of::<BITMAPINFOHEADER>()).unwrap_or(0),
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..std::mem::zeroed()
        };
        SetStretchBltMode(context, HALFTONE);
        StretchDIBits(
            context,
            place.0,
            place.1,
            place.2,
            place.3,
            0,
            0,
            width,
            height,
            bgra.as_ptr().cast(),
            &raw const info,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
    }
}
