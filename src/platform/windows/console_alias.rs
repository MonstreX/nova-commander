//! The console's aliases (`doskey name=text`), which FAR puts in its command line itself (`ExpandOSAliases`)
//! and takes along to a new console (`GetAllAliases`, `SetAllAliases`).

use std::path::Path;

use windows_sys::Win32::System::Console::{
    AddConsoleAliasW, GetConsoleAliasExesLengthW, GetConsoleAliasExesW, GetConsoleAliasW,
    GetConsoleAliasesLengthW, GetConsoleAliasesW,
};

use super::interpreter::part_line;
use super::wide;

/// What `line` is once its first word, an alias of the program's or of the interpreter's, is replaced:
/// `$*` stands for the parameters, which follow the text without it. None: the word is no alias.
pub fn expand_alias(line: &str) -> Option<String> {
    let (word, parameters) = part_line(line)?;
    if word.is_empty() {
        return None;
    }
    let own = crate::platform::program::own_exe().ok();
    let interpreter = std::env::var_os("COMSPEC");
    let programs = [own.as_deref(), interpreter.as_deref().map(Path::new)];
    let text = (programs.into_iter().flatten())
        .filter_map(Path::file_name)
        .find_map(|program| alias_of(&word, &program.to_string_lossy()))?;
    Some(with_parameters(&text, &parameters))
}

fn with_parameters(text: &str, parameters: &str) -> String {
    if text.contains("$*") {
        text.replace("$*", parameters)
    } else if parameters.is_empty() {
        text.to_string()
    } else {
        format!("{text} {parameters}")
    }
}

fn alias_of(word: &str, program: &str) -> Option<String> {
    let (word, program) = (wide(word), wide(program));
    // The console keeps a line of at most so many characters.
    let mut text = [0u16; 8192];
    // SAFETY: both names are NUL-terminated, `text` holds the bytes told; the call only reads the names.
    let bytes = unsafe {
        GetConsoleAliasW(
            word.as_ptr(),
            text.as_mut_ptr(),
            u32::try_from(size_of_val(&text)).unwrap_or(0),
            program.as_ptr(),
        )
    };
    let units = usize::try_from(bytes).unwrap_or(0) / size_of::<u16>();
    let text = &text[..units.min(text.len())];
    let end = text
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(text.len());
    (end > 0).then(|| String::from_utf16_lossy(&text[..end]))
}

/// Every alias of a console: the program it is for, its name and its text.
pub(super) struct Aliases(Vec<(Vec<u16>, Vec<u16>, Vec<u16>)>);

/// The aliases of the console the program is in.
pub(super) fn all_aliases() -> Aliases {
    // SAFETY: no arguments.
    let length = unsafe { GetConsoleAliasExesLengthW() };
    let programs = filled(length, |buffer, bytes| {
        // SAFETY: `buffer` holds `bytes` bytes.
        unsafe { GetConsoleAliasExesW(buffer, bytes) }
    });
    let mut found = Vec::new();
    for program in strings(&programs) {
        let program = terminated(program);
        // SAFETY: the name is NUL-terminated and only read.
        let length = unsafe { GetConsoleAliasesLengthW(program.as_ptr()) };
        let lines = filled(length, |buffer, bytes| {
            // SAFETY: as above; `buffer` holds `bytes` bytes.
            unsafe { GetConsoleAliasesW(buffer, bytes, program.as_ptr()) }
        });
        for line in strings(&lines) {
            if let Some(at) = line.iter().position(|&unit| unit == u16::from(b'=')) {
                let (name, text) = (terminated(&line[..at]), terminated(&line[at + 1..]));
                found.push((program.clone(), name, text));
            }
        }
    }
    Aliases(found)
}

/// `aliases` given to the console the program is in now.
pub(super) fn set_aliases(aliases: &Aliases) {
    for (program, name, text) in &aliases.0 {
        // SAFETY: NUL-terminated and only read. An alias the console refuses is only not there.
        unsafe { AddConsoleAliasW(name.as_ptr(), text.as_ptr(), program.as_ptr()) };
    }
}

/// `bytes` bytes of characters as `call` writes them; nothing when it fails.
fn filled(bytes: u32, call: impl Fn(*mut u16, u32) -> u32) -> Vec<u16> {
    let units = usize::try_from(bytes).unwrap_or(0) / size_of::<u16>();
    let mut buffer = vec![0u16; units + 1];
    if bytes == 0 || call(buffer.as_mut_ptr(), bytes) == 0 {
        return Vec::new();
    }
    buffer
}

/// The strings of a buffer, a NUL after each.
fn strings(buffer: &[u16]) -> impl Iterator<Item = &[u16]> {
    buffer
        .split(|&unit| unit == 0)
        .filter(|text| !text.is_empty())
}

fn terminated(text: &[u16]) -> Vec<u16> {
    text.iter().copied().chain([0]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_parameters_stand_where_the_alias_says_or_after_it() {
        assert_eq!(with_parameters("dir $* /b", "x y"), "dir x y /b");
        assert_eq!(with_parameters("dir /b", "x"), "dir /b x");
        assert_eq!(with_parameters("dir /b", ""), "dir /b");
        assert_eq!(with_parameters("dir $*", ""), "dir ");
    }

    #[test]
    fn a_buffer_of_strings_is_taken_apart() {
        let buffer: Vec<u16> = "a=1\0bc=2\0\0".encode_utf16().collect();
        let found: Vec<String> = strings(&buffer).map(String::from_utf16_lossy).collect();
        assert_eq!(found, ["a=1", "bc=2"]);
    }
}
