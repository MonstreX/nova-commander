//! A plugin's entry named with a `/` (FAR's and far2l's TmpPanel name an entry by its whole path:
//! `/tmp/a.txt` on Linux) in a panel whose paths `/` separates (ADR-0016 §13, `vfs`): the name is kept
//! with the look-alike [`STAND_IN`] in the program, and goes back to the plugin with its `/`s, in the
//! names and the paths the program hands it (owner, S7.5e1). So no name of a plugin leads into another
//! folder of its panel, and the user sees what far2l shows. A name's own U+2215 (an SFTP file `a∕b`) is
//! kept apart from a stand-in (review of the Linux implementation A4: F8 on `a∕b` deleted `a/b`): it
//! goes after [`MARK`], as a `MARK` of the name's own goes doubled, so the way back is exact.

use std::borrow::Cow;

/// U+2215 DIVISION SLASH: drawn as `/`, one column wide, never a separator.
pub const STAND_IN: char = crate::vfs::SLASH_STAND_IN;

/// What goes before a name's own [`STAND_IN`] or `MARK` (far2l's escaping character, U+E5CA, in the
/// private use area).
const MARK: char = '\u{E5CA}';

/// A name from the plugin as the program keeps it: each `/` its stand-in, a stand-in or a mark of its
/// own after a mark.
pub fn shown(name: String) -> String {
    if !name.contains(['/', STAND_IN, MARK]) {
        return name;
    }
    let mut kept = String::with_capacity(name.len() + 8);
    for ch in name.chars() {
        match ch {
            '/' => kept.push(STAND_IN),
            STAND_IN | MARK => {
                kept.push(MARK);
                kept.push(ch);
            }
            other => kept.push(other),
        }
    }
    kept
}

/// A name or a path of the program's as the plugin knows it: each stand-in its `/` again, what follows
/// a mark as it is.
pub fn plain(text: &str) -> Cow<'_, str> {
    if !text.contains([STAND_IN, MARK]) {
        return Cow::Borrowed(text);
    }
    let mut plain = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        match ch {
            STAND_IN => plain.push('/'),
            MARK => match chars.clone().next() {
                Some(own @ (STAND_IN | MARK)) => {
                    plain.push(own);
                    chars.next();
                }
                _ => plain.push(MARK),
            },
            other => plain.push(other),
        }
    }
    Cow::Owned(plain)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_whole_path_as_a_name_goes_both_ways() {
        let name = shown("/tmp/a.txt".to_string());
        assert_eq!(name, "\u{2215}tmp\u{2215}a.txt");
        assert!(!name.contains('/'), "no separator of the panel's");
        assert_eq!(plain(&name), "/tmp/a.txt");
        assert_eq!(
            plain(&format!("/{name}")),
            "//tmp/a.txt",
            "the panel's path: its root, then the name"
        );
    }

    /// Review of the Linux implementation A4: a name's own U+2215 goes back as itself, never as a `/`;
    /// so does a mark of its own, alone or before anything.
    #[test]
    fn a_name_s_own_division_slash_goes_back_as_itself() {
        for name in [
            "a\u{2215}b",
            "/tmp/a\u{2215}b",
            "x\u{E5CA}",
            "x\u{E5CA}\u{2215}/",
            "\u{E5CA}\u{E5CA}",
        ] {
            let kept = shown(name.to_string());
            assert!(!kept.contains('/'), "{kept}");
            assert_eq!(plain(&kept), name);
        }
        let kept = shown("a\u{2215}b".to_string());
        assert_eq!(
            plain(&format!("/dir/{kept}")),
            "/dir/a\u{2215}b",
            "in a path"
        );
    }

    #[test]
    fn a_name_without_a_slash_is_kept_as_it_is() {
        assert_eq!(shown(r"C:\dir\a.txt".to_string()), r"C:\dir\a.txt");
        assert!(matches!(plain("/dir/a.txt"), Cow::Borrowed("/dir/a.txt")));
    }
}
