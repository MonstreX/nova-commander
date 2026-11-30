//! 7-Zip's interfaces as its library lays them out (`IArchive.h`, `IStream.h`, `IPassword.h`,
//! `IProgress.h`, `IDecl.h`; arclite's `7z\h`): the ids, the tables of the functions called, an owned
//! interface pointer, and `PROPVARIANT` as 7-Zip fills it (`VT_BSTR` from its `BSTR`, binary data in a
//! `BSTR` by its byte length). The one place where the systems' libraries differ (ADR-0022 addendum
//! S7.5e): `IUnknown` with a virtual destructor (p7zip and 7-Zip before 23 on Unix: two more slots in
//! every table, [`VIRTUAL_DESTRUCTOR`]), `PROPVARIANT`'s size, `wchar_t` and `BSTR` ([`super::wide`]).

use std::ffi::c_void;
use std::io;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};

use super::Prop;
pub(super) use super::wide::{Bstr, Wide, bstr_text, new_bstr, take_bstr};

/// A COM object's pointer.
pub(super) type Raw = *mut c_void;

/// A COM result: negative is a failure.
pub(super) type HResult = i32;

/// A COM interface's id, laid out as Windows' `GUID`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Guid {
    pub data1: u32,
    pub data2: u16,
    pub data3: u16,
    pub data4: [u8; 8],
}

impl Guid {
    /// The id as it is written (`{data1-data2-data3-data4}`) as one number.
    pub const fn from_u128(value: u128) -> Self {
        Self {
            data1: (value >> 96) as u32,
            data2: (value >> 80) as u16,
            data3: (value >> 64) as u16,
            data4: (value as u64).to_be_bytes(),
        }
    }
}

pub(super) const S_OK: HResult = 0;
pub(super) const S_FALSE: HResult = 1;
/// `E_ABORT`.
pub(super) const E_ABORT: HResult = 0x8000_4004_u32.cast_signed();
/// `E_NOINTERFACE`.
pub(super) const E_NOINTERFACE: HResult = 0x8000_4002_u32.cast_signed();
/// `E_FAIL`.
pub(super) const E_FAIL: HResult = 0x8000_4005_u32.cast_signed();
/// `HRESULT_FROM_WIN32(ERROR_INVALID_DATA)`: arclite reads it from `Open` as "not this format".
pub(super) const INVALID_DATA: HResult = 0x8007_000D_u32.cast_signed();

/// 7-Zip's interface `group`, `sub`: `{23170F69-40C1-278A-0000-00gg00ss0000}`.
const fn seven(group: u8, sub: u8) -> Guid {
    Guid {
        data1: 0x2317_0F69,
        data2: 0x40C1,
        data3: 0x278A,
        data4: [0, 0, 0, group, 0, sub, 0, 0],
    }
}

pub(super) const IID_UNKNOWN: Guid = Guid::from_u128(0x0000_0000_0000_0000_c000_0000_0000_0046);
pub(super) const IID_PROGRESS: Guid = seven(0, 0x05);
pub(super) const IID_SEQUENTIAL_IN_STREAM: Guid = seven(3, 0x01);
pub(super) const IID_SEQUENTIAL_OUT_STREAM: Guid = seven(3, 0x02);
pub(super) const IID_IN_STREAM: Guid = seven(3, 0x03);
pub(super) const IID_CRYPTO_GET_TEXT_PASSWORD: Guid = seven(5, 0x10);
pub(super) const IID_ALLOW_TAIL: Guid = seven(6, 0x05);
pub(super) const IID_OPEN_CALLBACK: Guid = seven(6, 0x10);
pub(super) const IID_EXTRACT_CALLBACK: Guid = seven(6, 0x20);
pub(super) const IID_OPEN_VOLUME_CALLBACK: Guid = seven(6, 0x30);
pub(super) const IID_GET_STREAM: Guid = seven(6, 0x40);
pub(super) const IID_IN_ARCHIVE: Guid = seven(6, 0x60);
pub(super) const IID_OUT_STREAM: Guid = seven(3, 0x04);
pub(super) const IID_CRYPTO_GET_TEXT_PASSWORD2: Guid = seven(5, 0x11);
pub(super) const IID_SET_PROPERTIES: Guid = seven(6, 0x03);
pub(super) const IID_UPDATE_CALLBACK: Guid = seven(6, 0x80);
pub(super) const IID_OUT_ARCHIVE: Guid = seven(6, 0xA0);

/// An id as one number, its parts in the order it is written.
pub(super) fn id_number(id: &Guid) -> u128 {
    (u128::from(id.data1) << 96)
        | (u128::from(id.data2) << 80)
        | (u128::from(id.data3) << 64)
        | u128::from(u64::from_be_bytes(id.data4))
}

/// Whether two ids are one.
pub(super) fn same(one: &Guid, other: &Guid) -> bool {
    id_number(one) == id_number(other)
}

/// Whether the libraries' `IUnknown` has a virtual destructor (far2l's `bUseVirtualDestructor`): set by
/// the first library loaded (its `GetModuleProp(kInterfaceType)`, none: p7zip's, with it); never on
/// Windows.
pub(super) static VIRTUAL_DESTRUCTOR: AtomicBool = AtomicBool::new(false);

/// The slots between `IUnknown`'s three and an interface's own: the destructor's two (the Itanium ABI's
/// complete and deleting destructors) when the libraries have it.
fn destructor_slots() -> usize {
    if VIRTUAL_DESTRUCTOR.load(Ordering::Relaxed) {
        2
    } else {
        0
    }
}

/// `IUnknown`'s functions, first in every interface's table.
#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct Unknown {
    pub query: unsafe extern "system" fn(Raw, *const Guid, *mut Raw) -> HResult,
    pub add_ref: unsafe extern "system" fn(Raw) -> u32,
    pub release: unsafe extern "system" fn(Raw) -> u32,
}

/// A virtual destructor's slot of an object of the program's: never called (the library ends an object
/// by `Release`, which is the program's).
unsafe extern "C" fn no_destructor(_this: Raw) {}

/// A table of the program's without the destructor's slots.
#[repr(C)]
struct Plain<M> {
    unknown: Unknown,
    methods: M,
}

/// A table of the program's with them.
#[repr(C)]
struct WithDestructor<M> {
    unknown: Unknown,
    destructor: [unsafe extern "C" fn(Raw); 2],
    methods: M,
}

/// Both layouts of one of the program's interface tables; an object takes the libraries' ([`Self::pick`]).
pub(super) struct Tables<M: 'static> {
    plain: Plain<M>,
    with_destructor: WithDestructor<M>,
}

impl<M: Copy> Tables<M> {
    pub const fn new(unknown: Unknown, methods: M) -> Self {
        Self {
            plain: Plain { unknown, methods },
            with_destructor: WithDestructor {
                unknown,
                destructor: [no_destructor, no_destructor],
                methods,
            },
        }
    }
}

impl<M> Tables<M> {
    /// The table an object of the program's starts with, as the libraries lay theirs out.
    pub fn pick(&'static self) -> *const c_void {
        if destructor_slots() == 0 {
            (&raw const self.plain).cast()
        } else {
            (&raw const self.with_destructor).cast()
        }
    }
}

/// `ISequentialInStream` and `IInStream`'s functions (`IInStream` adds `Seek`).
#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct InStreamTable {
    pub read: unsafe extern "system" fn(Raw, *mut c_void, u32, *mut u32) -> HResult,
    pub seek: unsafe extern "system" fn(Raw, i64, u32, *mut u64) -> HResult,
}

/// `IInArchive`'s functions.
#[repr(C)]
pub(super) struct InArchiveTable {
    pub open: unsafe extern "system" fn(Raw, Raw, *const u64, Raw) -> HResult,
    pub close: unsafe extern "system" fn(Raw) -> HResult,
    pub number_of_items: unsafe extern "system" fn(Raw, *mut u32) -> HResult,
    pub property: unsafe extern "system" fn(Raw, u32, u32, *mut PropVariant) -> HResult,
    pub extract: unsafe extern "system" fn(Raw, *const u32, u32, i32, Raw) -> HResult,
    pub archive_property: unsafe extern "system" fn(Raw, u32, *mut PropVariant) -> HResult,
    pub number_of_properties: unsafe extern "system" fn(Raw, *mut u32) -> HResult,
    pub property_info:
        unsafe extern "system" fn(Raw, u32, *mut Bstr, *mut u32, *mut u16) -> HResult,
    pub number_of_archive_properties: unsafe extern "system" fn(Raw, *mut u32) -> HResult,
    pub archive_property_info:
        unsafe extern "system" fn(Raw, u32, *mut Bstr, *mut u32, *mut u16) -> HResult,
}

/// `IInArchiveGetStream`'s functions.
#[repr(C)]
pub(super) struct GetStreamTable {
    pub stream: unsafe extern "system" fn(Raw, u32, *mut Raw) -> HResult,
}

/// `IArchiveAllowTail`'s functions.
#[repr(C)]
pub(super) struct AllowTailTable {
    pub allow_tail: unsafe extern "system" fn(Raw, i32) -> HResult,
}

/// A failed `HRESULT` as an error.
pub(super) fn check(result: HResult) -> io::Result<()> {
    if result < 0 {
        Err(io::Error::from_raw_os_error(result))
    } else {
        Ok(())
    }
}

/// The functions of the interface `raw` points at as `T`: after `IUnknown`'s, and the destructor's when
/// the libraries have it.
///
/// # Safety
/// `raw` must be a live COM object; `T` the functions of its interface (or of one it derives from).
pub(super) unsafe fn table_of<'a, T>(raw: Raw) -> &'a T {
    // SAFETY: the caller's: a COM object starts with its table's pointer; the table holds `IUnknown`'s
    // three slots, the destructor's as the libraries lay them out, then the interface's own.
    unsafe {
        let slots = (*raw.cast::<*const *const c_void>()).add(3 + destructor_slots());
        &*slots.cast::<T>()
    }
}

/// An interface pointer owned: released once when dropped.
#[derive(Debug)]
pub(super) struct Com(pub(super) Raw);

impl Com {
    /// `raw` taken over (one reference of its own); none for null (made only then: a null one would be
    /// released when dropped).
    pub fn take(raw: Raw) -> Option<Self> {
        (!raw.is_null()).then(|| Self(raw))
    }

    pub fn raw(&self) -> Raw {
        self.0
    }

    /// The pointer with its reference handed over (to the library, which releases it).
    pub fn into_raw(self) -> Raw {
        let raw = self.0;
        std::mem::forget(self);
        raw
    }

    /// The interface's own functions as `T`: after `IUnknown`'s, and the destructor's when the libraries
    /// have it.
    ///
    /// # Safety
    /// `T` must be the functions of the interface the pointer is of (or of one it derives from).
    pub unsafe fn table<T>(&self) -> &T {
        // SAFETY: the caller's.
        unsafe { table_of(self.0) }
    }

    /// `IUnknown`'s functions, at the table's start.
    fn unknown(&self) -> &Unknown {
        // SAFETY: every interface's table starts with them.
        unsafe { &**self.0.cast::<*const Unknown>() }
    }

    /// The object's interface `iid`; none when it has not.
    pub fn query(&self, iid: &Guid) -> Option<Self> {
        let mut out: Raw = null_mut();
        // SAFETY: `IUnknown`'s `QueryInterface`; the answer's place lives through it.
        let result = unsafe { (self.unknown().query)(self.0, iid, &raw mut out) };
        if result < 0 { None } else { Self::take(out) }
    }
}

impl Clone for Com {
    fn clone(&self) -> Self {
        // SAFETY: `IUnknown`'s `AddRef` on a live object; the copy releases it.
        unsafe { (self.unknown().add_ref)(self.0) };
        Self(self.0)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: the one reference this owns, released once.
        unsafe { (self.unknown().release)(self.0) };
    }
}

const VT_EMPTY: u16 = 0;
const VT_I2: u16 = 2;
const VT_I4: u16 = 3;
const VT_BSTR: u16 = 8;
const VT_BOOL: u16 = 11;
const VT_I1: u16 = 16;
const VT_UI1: u16 = 17;
const VT_UI2: u16 = 18;
const VT_UI4: u16 = 19;
const VT_I8: u16 = 20;
const VT_UI8: u16 = 21;
const VT_INT: u16 = 22;
const VT_UINT: u16 = 23;
const VT_FILETIME: u16 = 64;

/// The words of a `PROPVARIANT`'s value: 16 bytes on Windows (the system's 24-byte `PROPVARIANT` on 64
/// bits, so an array of them - `SetProperties`' values - has its stride), 8 in 7-Zip's own for Unix
/// (`MyWindows.h`: no member past 8 bytes, 16 in all).
#[cfg(windows)]
const VALUE_WORDS: usize = 2;
#[cfg(not(windows))]
const VALUE_WORDS: usize = 1;

/// `PROPVARIANT`: its type, three reserved words, its value. The program is built for 64 bits only.
#[repr(C)]
#[derive(Debug)]
pub(super) struct PropVariant {
    vt: u16,
    reserved: [u16; 3],
    value: [u64; VALUE_WORDS],
}

#[cfg(all(windows, target_pointer_width = "64"))]
const _: () = assert!(std::mem::size_of::<PropVariant>() == 24);
#[cfg(not(windows))]
const _: () = assert!(std::mem::size_of::<PropVariant>() == 16);

impl PropVariant {
    /// `VT_EMPTY`, as 7-Zip's callers set it before a call fills it.
    pub fn empty() -> Self {
        Self {
            vt: VT_EMPTY,
            reserved: [0; 3],
            value: [0; VALUE_WORDS],
        }
    }

    /// `prop` as a value of the program's own (a text's `BSTR` freed with it when dropped).
    pub fn of(prop: &Prop) -> Self {
        let mut value = Self::empty();
        // SAFETY: a `PROPVARIANT` of the caller's, `VT_EMPTY`, written whole.
        unsafe { Self::write(&raw mut value, prop) };
        value
    }

    /// The value read out (the `BSTR` freed with it when dropped).
    pub fn read(&self, binary: bool) -> Prop {
        let low = self.value[0];
        match self.vt {
            VT_BOOL => Prop::Bool(low as u16 != 0),
            VT_UI1 => Prop::U32(u32::from(low as u8)),
            VT_UI2 => Prop::U32(u32::from(low as u16)),
            VT_UI4 | VT_UINT => Prop::U32(low as u32),
            VT_UI8 => Prop::U64(low),
            VT_I1 => Prop::I64(i64::from(low as u8 as i8)),
            VT_I2 => Prop::I64(i64::from(low as u16 as i16)),
            VT_I4 | VT_INT => Prop::I64(i64::from(low as u32 as i32)),
            VT_I8 => Prop::I64(low.cast_signed()),
            VT_FILETIME => Prop::Time(low),
            VT_BSTR if binary => Prop::Bytes(super::wide::bstr_bytes(low as usize as Bstr)),
            VT_BSTR => Prop::Text(bstr_text(low as usize as Bstr)),
            VT_EMPTY => Prop::Empty,
            other => Prop::Other(other),
        }
    }

    /// `prop` written into `out`, a `PROPVARIANT` the library gave (`VT_EMPTY`); a text as a new `BSTR`
    /// the library frees.
    ///
    /// # Safety
    /// `out` must be null or point to a `PROPVARIANT` that may be written.
    pub unsafe fn write(out: *mut Self, prop: &Prop) {
        if out.is_null() {
            return;
        }
        let (vt, value) = match prop {
            Prop::Bool(on) => (VT_BOOL, if *on { 0xFFFF } else { 0 }),
            Prop::U32(value) => (VT_UI4, u64::from(*value)),
            Prop::U64(value) => (VT_UI8, *value),
            Prop::I64(value) => (VT_I8, value.cast_unsigned()),
            Prop::Time(value) => (VT_FILETIME, *value),
            Prop::Text(text) => (VT_BSTR, new_bstr(text) as usize as u64),
            Prop::Empty | Prop::Bytes(_) | Prop::Other(_) => (VT_EMPTY, 0),
        };
        let mut words = [0; VALUE_WORDS];
        words[0] = value;
        // SAFETY: the caller's `PROPVARIANT`, written whole (its type and its value's first word).
        unsafe {
            (*out).vt = vt;
            (*out).value = words;
        }
    }
}

impl Drop for PropVariant {
    fn drop(&mut self) {
        if self.vt == VT_BSTR {
            // SAFETY: the library's `BSTR` (or one of `new_bstr`), freed once (null does nothing).
            unsafe { super::wide::free(self.value[0] as usize as Bstr) };
        }
    }
}

#[cfg(test)]
#[path = "sevenzip_com_tests.rs"]
mod tests;
