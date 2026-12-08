//! The quick view's call (API 17, API 20) on a table without a library: the pixels' place handed over
//! only with a cell to draw in, the plugin's codes read, its picture taken when it is sound.

use std::cell::{Cell as Shared, RefCell};
use std::mem::ManuallyDrop;

use nc_plugin_api::{
    GRAPHICS_KITTY, NcCell, NcViewPixels, VIEW_DRAWN, VIEW_DRAWN_MORE, VIEW_NOT_READY, VIEW_PASS,
};

use super::*;
use crate::plugin_host::QuickViewed;
use crate::plugin_host::plugin_window::{Graphics, Picture, Pixels};

thread_local! {
    /// The code the stub answers.
    static CODE: Shared<i32> = const { Shared::new(VIEW_DRAWN) };
    /// What the stub was handed on this thread, one line a call.
    static SEEN: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// The stub's pixels: 2 x 3 RGBA, a cell's.
static PIXELS: [u8; 24] = [7; 24];

fn seen() -> Vec<String> {
    SEEN.with(|seen| seen.borrow_mut().drain(..).collect())
}

/// Writes `v` in its first cell and, where pixels are given, a picture over that cell.
unsafe extern "C" fn viewing(
    _state: *mut c_void,
    _path: NcStr,
    width: u32,
    height: u32,
    cells: *mut NcCell,
    pixels: *mut NcViewPixels,
) -> i32 {
    // SAFETY: the host's cells, `width * height` of them, live through the call.
    unsafe { (*cells).ch = u32::from('v') };
    // SAFETY: the host's pixels' place, valid through the call when not null.
    let line = match unsafe { pixels.as_mut() } {
        None => format!("{width}x{height} no pixels"),
        Some(given) => {
            // SAFETY: the host's picture lives through the call.
            let picture = unsafe { &mut *given.picture };
            picture.x = 0;
            picture.y = 0;
            picture.cols = 1;
            picture.rows = 1;
            picture.width = given.cell_width;
            picture.height = given.cell_height;
            picture.pixels = PIXELS.as_ptr();
            picture.len = PIXELS.len();
            picture.key = 11;
            let (cell, found) = ((given.cell_width, given.cell_height), given.graphics);
            format!("{width}x{height} cell {cell:?} found {found}")
        }
    };
    SEEN.with(|seen| seen.borrow_mut().push(line));
    CODE.with(Shared::get)
}

/// The stub plugin "started" without a library of its own (kernel32's stands in), answering `code`.
/// Never dropped: its `release` is not to be called. Its context is a real one (the call is quiet).
fn loaded(code: i32) -> ManuallyDrop<Loaded> {
    CODE.with(|answer| answer.set(code));
    seen();
    let mut plugin = table(API_VERSION, size_of::<NcPlugin>());
    plugin.view = viewing;
    let plugin: &'static NcPlugin = Box::leak(Box::new(plugin));
    let (context, _events) = context(true);
    let system = crate::platform::process::system_folder();
    let library = Library::open(&system.join("System32").join("kernel32.dll")).unwrap();
    ManuallyDrop::new(Loaded {
        table: plugin,
        host: std::ptr::null_mut(),
        context: Box::into_raw(Box::new(context)),
        _library: library,
    })
}

const KITTY: Graphics = Graphics {
    cell: (2, 3),
    found: GRAPHICS_KITTY,
};

fn view(plugin: &Loaded, size: (u16, u16), graphics: Graphics) -> QuickViewed {
    plugin.quick_view(Path::new(r"C:\files\a.png"), size, graphics)
}

#[test]
fn a_view_in_pixels_hands_the_cell_and_takes_the_picture() {
    let plugin = loaded(VIEW_DRAWN);
    let QuickViewed::Drawn {
        frame,
        picture,
        more,
    } = view(&plugin, (2, 1), KITTY)
    else {
        panic!("not drawn");
    };
    assert_eq!(seen(), ["2x1 cell (2, 3) found 2"]);
    assert_eq!((frame.width, frame.height), (2, 1));
    assert_eq!(frame.cells[0].ch, 'v');
    assert!(!more);
    assert_eq!(
        picture,
        Some(Picture {
            at: (0, 0),
            cells: (1, 1),
            size: (2, 3),
            pixels: Pixels(PIXELS.as_slice().into()),
            key: 11,
            protocol: 0,
        })
    );

    let plugin = loaded(VIEW_DRAWN_MORE);
    let QuickViewed::Drawn { more, .. } = view(&plugin, (2, 1), KITTY) else {
        panic!("not drawn");
    };
    assert!(more, "asked again");
}

#[test]
fn without_a_whole_cell_no_pixels_are_handed() {
    for cell in [(0, 0), (2, 0), (0, 3)] {
        let plugin = loaded(VIEW_DRAWN);
        let graphics = Graphics {
            cell,
            found: GRAPHICS_KITTY,
        };
        let QuickViewed::Drawn { picture, .. } = view(&plugin, (2, 1), graphics) else {
            panic!("not drawn");
        };
        assert_eq!(seen(), ["2x1 no pixels"], "{cell:?}");
        assert_eq!(picture, None, "{cell:?}");
    }
}

#[test]
fn the_plugins_codes_are_read_and_an_empty_area_is_never_asked() {
    assert_eq!(
        view(&loaded(VIEW_NOT_READY), (2, 1), KITTY),
        QuickViewed::NotReady
    );
    assert_eq!(view(&loaded(VIEW_PASS), (2, 1), KITTY), QuickViewed::Pass);
    assert_eq!(
        view(&loaded(-1), (2, 1), KITTY),
        QuickViewed::Pass,
        "failed"
    );
    assert_eq!(
        view(&loaded(7), (2, 1), KITTY),
        QuickViewed::Pass,
        "unknown"
    );
    seen();
    for size in [(0, 1), (2, 0)] {
        assert_eq!(view(&loaded(VIEW_DRAWN), size, KITTY), QuickViewed::Pass);
        assert!(seen().is_empty(), "{size:?}: not asked");
    }
}

#[test]
fn a_picture_that_does_not_cover_its_cells_is_not_taken() {
    // A cell of 2 x 4 pixels told, the stub's picture 2 x 4 but its pixels 2 x 3's: not sound.
    let plugin = loaded(VIEW_DRAWN);
    let graphics = Graphics {
        cell: (2, 4),
        found: GRAPHICS_KITTY,
    };
    let QuickViewed::Drawn { frame, picture, .. } = view(&plugin, (2, 1), graphics) else {
        panic!("not drawn");
    };
    assert_eq!(picture, None, "its length is no 2 x 4's");
    assert_eq!(frame.cells[0].ch, 'v', "its cells still");
}
