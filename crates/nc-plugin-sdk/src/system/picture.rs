//! A picture decoded by Windows' own codecs (WIC, the Windows Imaging Component), as PictureView's WIC
//! module decodes what its own decoders do not read (U10c): a camera's RAW where Microsoft's "Raw Image
//! Extension" or a camera maker's codec is installed. The first frame as 8-bit RGBA; the interfaces by
//! hand, as the shell's (windows-sys has no COM interfaces).

use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{S_FALSE, S_OK};
use windows_sys::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows_sys::core::{GUID, HRESULT};

use super::shell::com::{Com, Raw, check};

const CLSID_IMAGING_FACTORY: GUID = GUID::from_u128(0xcacaf262_9370_4615_a13b_9f5539da4c0a);
const IID_IMAGING_FACTORY: GUID = GUID::from_u128(0xec5ec8a9_c395_4314_9c77_54d7a935ff70);
const PIXEL_FORMAT_RGBA: GUID = GUID::from_u128(0xf5c7ad2d_6a8d_43dd_a7a8_a29935261ae9);
const GENERIC_READ: u32 = 0x8000_0000;
/// `WICDecodeMetadataCacheOnDemand`, `WICBitmapDitherTypeNone`, `WICBitmapPaletteTypeCustom`.
const CACHE_ON_DEMAND: i32 = 0;
const DITHER_NONE: i32 = 0;
const PALETTE_CUSTOM: i32 = 0;

/// The most pixels decoded (the plugin's own limit is lower).
const MOST_PIXELS: u64 = 1 << 28;

/// The picture at `path` decoded by the system's codecs: its width, height and RGBA (four bytes a
/// pixel, rows top down); an error when no codec reads it. Any thread: COM is entered for the call.
pub fn system_picture(path: &Path) -> io::Result<(u32, u32, Vec<u8>)> {
    let _apartment = Apartment::enter();
    let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let factory = created(&CLSID_IMAGING_FACTORY, &IID_IMAGING_FACTORY)?;
    // SAFETY: each table is its object's interface's; the name and the answers' places live through
    // the calls; every object handed out is owned by a `Com` and released once.
    unsafe {
        let making = factory.table::<FactoryTable>();
        let mut out: Raw = null_mut();
        let read = (making.create_decoder_from_filename)(
            factory.raw(),
            name.as_ptr(),
            null(),
            GENERIC_READ,
            CACHE_ON_DEMAND,
            &raw mut out,
        );
        let decoder = taken(read, out)?;
        let got = (decoder.table::<DecoderTable>().get_frame)(decoder.raw(), 0, &raw mut out);
        let frame = taken(got, out)?;
        let made = (making.create_format_converter)(factory.raw(), &raw mut out);
        let converter = taken(made, out)?;
        let source = converter.table::<ConverterTable>();
        check((source.initialize)(
            converter.raw(),
            frame.raw(),
            &PIXEL_FORMAT_RGBA,
            DITHER_NONE,
            null_mut(),
            0.0,
            PALETTE_CUSTOM,
        ))?;
        let (mut width, mut height) = (0, 0);
        check((source.get_size)(
            converter.raw(),
            &raw mut width,
            &raw mut height,
        ))?;
        let bytes = rgba_size(width, height)?;
        let mut rgba = vec![0_u8; bytes];
        check((source.copy_pixels)(
            converter.raw(),
            null(),
            width * 4,
            u32::try_from(bytes).map_err(|_| too_large())?,
            rgba.as_mut_ptr(),
        ))?;
        Ok((width, height, rgba))
    }
}

/// The bytes of a picture `width` x `height` in RGBA; an error for none or one past the most.
fn rgba_size(width: u32, height: u32) -> io::Result<usize> {
    let pixels = u64::from(width) * u64::from(height);
    if pixels == 0 || pixels > MOST_PIXELS {
        return Err(too_large());
    }
    usize::try_from(pixels * 4).map_err(|_| too_large())
}

fn too_large() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "no picture or too large a one")
}

/// An object of `class` by its `interface`.
fn created(class: &GUID, interface: &GUID) -> io::Result<Com> {
    let mut out: Raw = null_mut();
    // SAFETY: the GUIDs and the answer's place live through the call.
    let result = unsafe {
        CoCreateInstance(
            class,
            null_mut(),
            CLSCTX_INPROC_SERVER,
            interface,
            &raw mut out,
        )
    };
    taken(result, out)
}

/// The object a call handed out, when it succeeded.
fn taken(result: HRESULT, out: Raw) -> io::Result<Com> {
    check(result)?;
    Com::take(out).ok_or_else(|| io::Error::other("no object"))
}

/// COM for this thread while the guard lives (a thread already in another mode keeps it).
struct Apartment(bool);

impl Apartment {
    fn enter() -> Self {
        // SAFETY: plain call; balanced by `CoUninitialize` in `drop` only when it succeeded.
        let result = unsafe { CoInitializeEx(null(), COINIT_MULTITHREADED as u32) };
        Self(result == S_OK || result == S_FALSE)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: balances the successful `CoInitializeEx` of `enter` on this same thread.
            unsafe { CoUninitialize() };
        }
    }
}

/// `IWICImagingFactory`'s table: IUnknown, CreateDecoderFromFilename (3), CreateDecoderFromStream,
/// CreateDecoderFromFileHandle, CreateComponentInfo, CreateDecoder, CreateEncoder, CreatePalette,
/// CreateFormatConverter (10); the rest not called.
#[repr(C)]
struct FactoryTable {
    unknown: [usize; 3],
    create_decoder_from_filename:
        unsafe extern "system" fn(Raw, *const u16, *const GUID, u32, i32, *mut Raw) -> HRESULT,
    stream_to_palette: [usize; 6],
    create_format_converter: unsafe extern "system" fn(Raw, *mut Raw) -> HRESULT,
}

/// `IWICBitmapDecoder`'s table: IUnknown, QueryCapability ... GetFrameCount (3 to 12), GetFrame (13).
#[repr(C)]
struct DecoderTable {
    unknown: [usize; 3],
    capability_to_frame_count: [usize; 10],
    get_frame: unsafe extern "system" fn(Raw, u32, *mut Raw) -> HRESULT,
}

/// `IWICFormatConverter`'s table: IUnknown, `IWICBitmapSource`'s GetSize (3), GetPixelFormat,
/// GetResolution, CopyPalette, CopyPixels (7), then Initialize (8).
#[repr(C)]
struct ConverterTable {
    unknown: [usize; 3],
    get_size: unsafe extern "system" fn(Raw, *mut u32, *mut u32) -> HRESULT,
    format_to_palette: [usize; 3],
    copy_pixels:
        unsafe extern "system" fn(Raw, *const std::ffi::c_void, u32, u32, *mut u8) -> HRESULT,
    initialize: unsafe extern "system" fn(Raw, Raw, *const GUID, i32, Raw, f64, i32) -> HRESULT,
}

#[cfg(test)]
#[path = "picture_tests.rs"]
mod tests;
