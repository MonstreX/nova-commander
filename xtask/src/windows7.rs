//! The Windows package runs on Windows 7 SP1 and Server 2008 R2 SP1 (ADR-0044): what it is built for, and
//! the check that its files import nothing those do not have (`windows7_exports.txt`, the functions of a
//! Windows 7 SP1 x64 with no updates). A function newer than them is looked up when the program runs.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

/// Rust's target whose standard library runs there. It has no built one: it is built with the program.
pub const TARGET: &str = "x86_64-win7-windows-msvc";

/// Windows 7's functions by their DLLs: `[name.dll]`, then a name (or `#ordinal`) a line.
const EXPORTS: &str = include_str!("windows7_exports.txt");

/// How the compiler builds and links for it. The C runtime inside: a bare Windows 7 has none. An error's
/// text without the interface that came with Windows 8 (`combase.dll`), which nothing here reads. The two
/// functions the crates take from that DLL found in `ole32.dll` first, which has them on every Windows.
const FLAGS: &str = "-Ctarget-feature=+crt-static --cfg=windows_slim_errors \
    -Zpre-link-arg=/INCLUDE:__imp_CoTaskMemAlloc -Zpre-link-arg=/INCLUDE:__imp_CoTaskMemFree \
    -Zpre-link-arg=ole32.lib";

/// The build of `command` (`cargo build ...`) made one for Windows 7.
pub fn build_for(command: &mut Command) {
    command
        .args(["--target", TARGET, "-Zbuild-std=std,panic_unwind"])
        // `-Z` on the stable compiler: the way the standard library itself is built.
        .env("RUSTC_BOOTSTRAP", "1")
        .env("RUSTFLAGS", FLAGS);
}

/// Whether the standard library's sources are there, and how to get them.
pub fn sources_are_there() -> Result<(), String> {
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let output = Command::new(rustc).args(["--print", "sysroot"]).output();
    let output = output.map_err(|error| format!("rustc: {error}"))?;
    let root = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let library = ["lib", "rustlib", "src", "rust", "library"];
    let library =
        (library.iter()).fold(Path::new(&root).to_path_buf(), |path, part| path.join(part));
    if library.is_dir() {
        Ok(())
    } else {
        Err(
            "the standard library's sources are not there: rustup component add rust-src"
                .to_string(),
        )
    }
}

/// Every exe and DLL among `files` imports only what Windows 7 has; else what is newer, by file.
pub fn check(files: &[std::path::PathBuf]) -> Result<(), String> {
    let known = exports(EXPORTS);
    let mut newer = Vec::new();
    for file in files {
        let extension = file.extension().and_then(|extension| extension.to_str());
        let is_program = extension.is_some_and(|extension| {
            ["exe", "dll"]
                .iter()
                .any(|known| extension.eq_ignore_ascii_case(known))
        });
        if !is_program {
            continue;
        }
        let bytes = std::fs::read(file).map_err(|error| format!("{}: {error}", file.display()))?;
        let imports = imports(&bytes)
            .ok_or_else(|| format!("{}: its imports cannot be read", file.display()))?;
        for name in missing(&imports, &known) {
            newer.push(format!("  {}: {name}", file.display()));
        }
    }
    if newer.is_empty() {
        return Ok(());
    }
    Err(format!(
        "Windows 7 has not (look it up when the program runs instead):\n{}",
        newer.join("\n")
    ))
}

/// A DLL's functions by its name in lower case.
type Functions = BTreeMap<String, BTreeSet<String>>;

fn exports(text: &str) -> Functions {
    let mut known = Functions::new();
    let mut dll = String::new();
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        match line
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
        {
            Some(name) => dll = name.to_ascii_lowercase(),
            None => {
                known
                    .entry(dll.clone())
                    .or_default()
                    .insert(line.to_string());
            }
        }
    }
    known
}

fn missing(imports: &Functions, known: &Functions) -> Vec<String> {
    let mut missing = Vec::new();
    for (dll, names) in imports {
        match known.get(dll) {
            None => missing.push(dll.clone()),
            Some(has) => {
                missing.extend(names.difference(has).map(|name| format!("{dll} {name}")));
            }
        }
    }
    missing
}

/// What a 64-bit PE file imports when it is loaded, and what it leaves until the first call; none when it
/// is not such a file.
fn imports(bytes: &[u8]) -> Option<Functions> {
    let image = Image::read(bytes)?;
    let mut found = Functions::new();
    // `IMAGE_IMPORT_DESCRIPTOR`, then `IMAGE_DELAYLOAD_DESCRIPTOR`: the size, where the DLL's name, the
    // functions' names and their addresses are.
    image.read_table(image.imports, (20, 12, 0, 16), &mut found)?;
    image.read_table(image.delayed, (32, 4, 16, 12), &mut found)?;
    Some(found)
}

/// A PE file's parts by their addresses once loaded.
struct Image<'a> {
    bytes: &'a [u8],
    /// Address, size in the file, place in the file.
    sections: Vec<(u32, u32, u32)>,
    imports: u32,
    delayed: u32,
}

impl<'a> Image<'a> {
    fn read(bytes: &'a [u8]) -> Option<Self> {
        let header = u32_at(bytes, 0x3C)? as usize;
        if bytes.get(header..header + 4)? != b"PE\0\0" {
            return None;
        }
        let optional = header + 24;
        // PE32+ only: the package is 64-bit.
        if u16_at(bytes, optional)? != 0x20B {
            return None;
        }
        // The data directories, 8 bytes each: the imports' is the second, the delayed ones' the 14th.
        let directory = |index: usize| u32_at(bytes, optional + 112 + index * 8);
        let (imports, delayed) = (directory(1)?, directory(13)?);
        let first = optional + usize::from(u16_at(bytes, header + 20)?);
        let sections = (0..usize::from(u16_at(bytes, header + 6)?))
            .map(|index| {
                let section = first + index * 40;
                Some((
                    u32_at(bytes, section + 12)?,
                    u32_at(bytes, section + 16)?,
                    u32_at(bytes, section + 20)?,
                ))
            })
            .collect::<Option<_>>()?;
        Some(Self {
            bytes,
            sections,
            imports,
            delayed,
        })
    }

    /// The DLLs of the table at `address` (0: there is none) and their functions put into `found`; the
    /// table's entry as [`imports`] says, a zero one after the last.
    fn read_table(
        &self,
        address: u32,
        (size, dll_at, names_at, addresses_at): (usize, usize, usize, usize),
        found: &mut Functions,
    ) -> Option<()> {
        if address == 0 {
            return Some(());
        }
        let mut entry = self.at(address)?;
        loop {
            let dll = u32_at(self.bytes, entry + dll_at)?;
            if dll == 0 {
                return Some(());
            }
            let names = u32_at(self.bytes, entry + names_at)?;
            let addresses = u32_at(self.bytes, entry + addresses_at)?;
            let functions = found
                .entry(self.text(dll)?.to_ascii_lowercase())
                .or_default();
            self.read_names(if names != 0 { names } else { addresses }, functions)?;
            entry += size;
        }
    }

    /// One DLL's functions: a name's address or an ordinal each, a zero after the last.
    fn read_names(&self, address: u32, functions: &mut BTreeSet<String>) -> Option<()> {
        let mut thunk = self.at(address)?;
        loop {
            let value = self.bytes.get(thunk..thunk + 8)?;
            let value = u64::from_le_bytes(value.try_into().ok()?);
            if value == 0 {
                return Some(());
            }
            functions.insert(if value >> 63 == 1 {
                format!("#{}", value & 0xFFFF)
            } else {
                // A hint of two bytes, then the name.
                self.text(u32::try_from(value).ok()? + 2)?
            });
            thunk += 8;
        }
    }

    /// Where in the file `address` is.
    fn at(&self, address: u32) -> Option<usize> {
        let (start, _, place) = (self.sections.iter())
            .find(|(start, size, _)| (*start..start.saturating_add(*size)).contains(&address))?;
        Some((address - start + place) as usize)
    }

    fn text(&self, address: u32) -> Option<String> {
        let rest = self.bytes.get(self.at(address)?..)?;
        let end = rest.iter().position(|byte| *byte == 0)?;
        String::from_utf8(rest[..end].to_vec()).ok()
    }
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Temp;

    #[test]
    fn a_function_or_a_dll_windows_7_has_not_is_named() {
        let known = exports("[KERNEL32.dll]\nSleep\n#5\n");
        let of = |text| exports(text);
        assert!(missing(&of("[kernel32.dll]\nSleep\n#5"), &known).is_empty());
        assert_eq!(
            missing(
                &of("[kernel32.dll]\nWaitOnAddress\n[combase.dll]\nRoInitialize"),
                &known
            ),
            ["combase.dll", "kernel32.dll WaitOnAddress"]
        );
    }

    #[test]
    fn the_list_has_windows_7s_functions_and_none_after() {
        let known = exports(EXPORTS);
        let kernel = &known["kernel32.dll"];
        assert!(kernel.contains("CreateFileW") && kernel.contains("GetTickCount64"));
        assert!(
            !kernel.contains("CreatePseudoConsole")
                && !kernel.contains("GetSystemTimePreciseAsFileTime")
        );
        assert!(!known["user32.dll"].contains("SetThreadDpiAwarenessContext"));
        assert!(!known.contains_key("combase.dll"));
    }

    #[test]
    fn what_is_no_program_is_refused() {
        assert!(imports(b"").is_none());
        assert!(imports(&[0; 512]).is_none());
        let temp = Temp::new();
        let file = temp.0.join("plugin.dll");
        std::fs::write(&file, "text").unwrap();
        assert!(check(&[file]).unwrap_err().contains("plugin.dll"));
        assert!(check(&[temp.0.join("readme.txt")]).is_ok(), "no program");
    }

    /// A program of one section, its one import left until the first call.
    #[test]
    fn an_import_left_until_its_first_call_is_read_too() {
        let mut file = vec![0u8; 0x400];
        let mut put = |at: usize, bytes: &[u8]| file[at..at + bytes.len()].copy_from_slice(bytes);
        put(0x3C, &0x40u32.to_le_bytes());
        put(0x40, b"PE\0\0");
        // One section after an optional header of 240 bytes; the 14th directory.
        put(0x46, &1u16.to_le_bytes());
        put(0x54, &240u16.to_le_bytes());
        put(0x58, &0x20Bu16.to_le_bytes());
        put(0x58 + 112 + 13 * 8, &0x1000u32.to_le_bytes());
        for (at, value) in [(12, 0x1000u32), (16, 0x200), (20, 0x200)] {
            put(0x58 + 240 + at, &value.to_le_bytes());
        }
        put(0x204, &0x1080u32.to_le_bytes());
        put(0x210, &0x1060u32.to_le_bytes());
        put(0x260, &0x10A0u64.to_le_bytes());
        put(0x280, b"New.DLL\0");
        put(0x2A2, b"NewCall\0");
        let found = imports(&file).unwrap();
        assert_eq!(found, exports("[new.dll]\nNewCall"));
    }

    /// This very program's: a 64-bit one of today's compiler.
    #[cfg(all(windows, target_arch = "x86_64"))]
    #[test]
    fn the_imports_of_a_program_are_read() {
        let bytes = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        let found = imports(&bytes).unwrap();
        assert!(
            found["kernel32.dll"].contains("GetProcAddress"),
            "{found:?}"
        );
    }
}
