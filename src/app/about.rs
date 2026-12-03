//! The program's name, version and copyright, as FAR's `build::version_string()` and `copyright()`:
//! the user screen starts with them (FAR's `ShowVersion`, seen under Ctrl+O), in English as FAR's.

/// FAR's "Far Manager, version 3.0.6226.0 x64": the program's name, its version and the system's
/// architecture by FAR's names.
pub(crate) fn version_string() -> String {
    format!(
        "Nova Commander, version {} {}",
        env!("CARGO_PKG_VERSION"),
        architecture(std::env::consts::ARCH)
    )
}

/// The holder of the program's licence (`LICENSE`).
pub(crate) const COPYRIGHT: &str =
    "Copyright © 2026 Yuriy Ovdeyev and the Nova Commander contributors";

/// FAR's names of the architectures (`x64`, `x86`, `ARM64`); another one as Rust names it.
fn architecture(rust_name: &str) -> &str {
    match rust_name {
        "x86_64" => "x64",
        "aarch64" => "ARM64",
        other => other,
    }
}

/// What the user screen starts with: the version, the copyright and an empty line above the command
/// line (FAR's `ShowVersion` on a console with room for them).
pub(crate) fn banner() -> String {
    format!("{}\r\n{COPYRIGHT}\r\n\r\n", version_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_line_names_the_program_its_version_and_architecture_as_far() {
        let line = version_string();
        assert!(
            line.starts_with(&format!(
                "Nova Commander, version {} ",
                env!("CARGO_PKG_VERSION")
            )),
            "{line}"
        );
        assert_eq!(architecture("x86_64"), "x64");
        assert_eq!(architecture("x86"), "x86");
        assert_eq!(architecture("aarch64"), "ARM64");
        assert_eq!(architecture("riscv64"), "riscv64");
    }

    #[test]
    fn the_banner_is_the_version_the_copyright_and_an_empty_line() {
        assert_eq!(
            banner(),
            format!("{}\r\n{COPYRIGHT}\r\n\r\n", version_string())
        );
        assert!(COPYRIGHT.contains("Yuriy Ovdeyev"));
    }
}
