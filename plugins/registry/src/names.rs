//! The registry's names as the panel's: a key is a folder, its path's parts parted by `/`; a `/` inside a
//! name (`HKEY_CLASSES_ROOT\MIME\...\text/html`) is shown as the division slash `∕`, the key's default
//! value as `(Default)`, a value named as a subkey beside it (or really `(Default)`) with ` (value)`. A name
//! that would be shown as another entry's gets a mark: what the panel shows means one entry.

use std::collections::HashSet;

use nc_plugin_sdk::system::registry::{Root, SubKey, Value, same_name};

/// What a `/` inside a name is shown as (U+2215).
const SLASH: char = '\u{2215}';
/// What a NUL in a name (no text of the registry's, [`SubKey`]) is shown as.
const NUL: char = '\u{2400}';
/// The key's default value, which has no name.
pub const DEFAULT: &str = "(Default)";
/// What a value's name gets when it would be read as another entry's.
const MARK: &str = " (value)";
/// What a key's name gets then.
const KEY_MARK: &str = " (key)";

/// A key: its root and its path under it (`\`-separated, empty: the root itself).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Place {
    pub root: Root,
    pub key: String,
}

impl Place {
    pub fn new(root: Root, key: &str) -> Self {
        Self {
            root,
            key: key.to_string(),
        }
    }

    /// The key `name` (its real name, or a path of them) under this one.
    pub fn join(&self, name: &str) -> Self {
        let key = match self.key.as_str() {
            "" => name.to_string(),
            key => format!(r"{key}\{name}"),
        };
        Self {
            root: self.root,
            key,
        }
    }

    /// The key it is in and its name there; none for a root.
    pub fn parent(&self) -> Option<(Self, &str)> {
        let (parent, name) = match self.key.rsplit_once('\\') {
            Some(parts) => parts,
            None if self.key.is_empty() => return None,
            None => ("", self.key.as_str()),
        };
        Some((Self::new(self.root, parent), name))
    }

    /// The key and those it is in, up to its root.
    pub fn up(&self) -> impl Iterator<Item = Self> + use<> {
        let parent = |place: &Self| place.parent().map(|(parent, _)| parent);
        std::iter::successors(Some(self.clone()), parent)
    }

    /// Whether `other` is this key or one under it (names in any case, as the registry's are).
    pub fn holds(&self, other: &Self) -> bool {
        let mut others = other.key.split('\\');
        let mut own = self.key.split('\\').filter(|name| !name.is_empty());
        self.root == other.root
            && own.all(|name| others.next().is_some_and(|other| same_name(name, other)))
    }

    /// Its path as the registry writes it: `HKEY_CURRENT_USER\Software`.
    pub fn text(&self) -> String {
        match self.key.as_str() {
            "" => self.root.name().to_string(),
            key => format!(r"{}\{key}", self.root.name()),
        }
    }

    /// Its name: its last part, the root's own for a root.
    pub fn name(&self) -> &str {
        self.parent()
            .map_or_else(|| self.root.name(), |(_, name)| name)
    }

    /// Its folder on the panel: `/HKEY_CURRENT_USER/Software`.
    pub fn folder(&self) -> String {
        let mut path = format!("/{}", self.root.name());
        for part in self.key.split('\\').filter(|part| !part.is_empty()) {
            path.push('/');
            path.push_str(&shown(part));
        }
        path
    }
}

/// A name as the panel shows it.
pub fn shown(name: &str) -> String {
    let shown = |ch| match ch {
        '/' => SLASH,
        '\0' => NUL,
        ch => ch,
    };
    name.chars().map(shown).collect()
}

/// The name the panel shows as `name`.
pub fn real(name: &str) -> String {
    name.replace(SLASH, "/")
}

/// A path's first part is no root's name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoRoot;

/// The panel's folder `path`: none for the top, which lists the roots.
pub fn folder(path: &str) -> Result<Option<Place>, NoRoot> {
    let mut parts = path.split('/').filter(|part| !part.is_empty());
    let Some(root) = parts.next() else {
        return Ok(None);
    };
    let root = Root::parse(root).ok_or(NoRoot)?;
    let key: Vec<String> = parts.map(real).collect();
    Ok(Some(Place {
        root,
        key: key.join(r"\"),
    }))
}

/// An entry's path as its folder and its name there.
pub fn entry(path: &str) -> (&str, &str) {
    path.trim_end_matches('/')
        .rsplit_once('/')
        .unwrap_or(("", path))
}

/// A key as it is typed or pasted: `HKCU\Software`, with the program of the system's "Computer\" or
/// brackets around it as a `.reg` file writes it; none when no root is named. A name in it stays as it is:
/// one ending with a blank, which the registry has, is told by quotes around the whole.
pub fn typed(text: &str) -> Option<Place> {
    let text = text.trim();
    let within = |open: char, close: char| text.strip_prefix(open)?.strip_suffix(close);
    let text = within('"', '"')
        .or_else(|| within('[', ']'))
        .unwrap_or(text);
    let mut parts = text.split('\\').filter(|part| !part.is_empty());
    let first = parts.next()?;
    let root = match Root::parse(first) {
        Some(root) => root,
        // The registry editor's address: "Computer\HKEY_...", its first word in the system's language.
        None => Root::parse(parts.next()?)?,
    };
    let key: Vec<&str> = parts.collect();
    Some(Place {
        root,
        key: key.join(r"\"),
    })
}

/// Whether `name` is a name a key can have (no `\`, the system's 255 characters).
pub fn is_key_name(name: &str) -> bool {
    !name.is_empty() && !name.contains(['\\', '\0']) && name.encode_utf16().count() <= 255
}

/// What an entry of a key's panel is, by its real name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Key(String),
    Value(String),
}

/// The names of a listing as they are given out: each once, in any case.
#[derive(Default)]
struct Given(HashSet<String>);

impl Given {
    /// `text` when nothing is shown so yet.
    fn plain(&mut self, text: String) -> Option<String> {
        self.0.insert(text.to_lowercase()).then_some(text)
    }

    /// `text` with `mark`, as often as it takes.
    fn marked(&mut self, text: &str, mark: &str) -> String {
        let mut text = format!("{text}{mark}");
        while !self.0.insert(text.to_lowercase()) {
            text.push_str(mark);
        }
        text
    }
}

/// The names the panel shows the keys and the values of one key by, in their order.
pub fn shown_names(keys: &[SubKey], values: &[Value]) -> (Vec<String>, Vec<String>) {
    // Read back, such a name would be another one's.
    let odd = |name: &str| name.contains([SLASH, NUL, '\0']);
    let value_text = |name: &str| match name {
        "" => DEFAULT.to_string(),
        name => shown(name),
    };
    let mut given = Given::default();
    let plain_keys: Vec<Option<String>> = (keys.iter())
        .map(|key| match odd(&key.name) {
            true => None,
            false => given.plain(shown(&key.name)),
        })
        .collect();
    let plain_values: Vec<Option<String>> = (values.iter())
        .map(|value| match odd(&value.name) || value.name == DEFAULT {
            true => None,
            false => given.plain(value_text(&value.name)),
        })
        .collect();
    let shown_keys = (keys.iter().zip(plain_keys))
        .map(|(key, plain)| plain.unwrap_or_else(|| given.marked(&shown(&key.name), KEY_MARK)))
        .collect();
    let shown_values = (values.iter().zip(plain_values))
        .map(|(value, plain)| plain.unwrap_or_else(|| given.marked(&value_text(&value.name), MARK)))
        .collect();
    (shown_keys, shown_values)
}

/// The entry the panel shows as `name` among `keys` and `values`, names in any case.
pub fn find(name: &str, keys: &[SubKey], values: &[Value]) -> Option<Target> {
    let (shown_keys, shown_values) = shown_names(keys, values);
    let wanted = name.to_lowercase();
    let at = |names: &[String]| {
        let exact = names.iter().position(|shown| shown == name);
        exact.or_else(|| {
            names
                .iter()
                .position(|shown| shown.to_lowercase() == wanted)
        })
    };
    if let Some(index) = at(&shown_keys) {
        return Some(Target::Key(keys[index].name.clone()));
    }
    Some(Target::Value(values[at(&shown_values)?].name.clone()))
}

/// Whether the entry shown as `name` is told only by its key's whole listing: its name may stand for
/// another, or (a value's with `\` in it) be read as a path of keys.
pub fn needs_listing(name: &str) -> bool {
    name.contains([SLASH, NUL, '\\'])
        || name.ends_with(MARK)
        || name.ends_with(KEY_MARK)
        || name.eq_ignore_ascii_case(DEFAULT)
}

/// `name` as a file's name on a disk: the characters no disk takes as `_`.
pub fn file_name(name: &str) -> String {
    let name: String = (name.chars())
        .map(|ch| match ch {
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            ch if ch.is_control() => '_',
            ch => ch,
        })
        .collect();
    match name.trim_end_matches([' ', '.']).trim_start() {
        "" => "_".to_string(),
        name => name.to_string(),
    }
}

#[cfg(test)]
#[path = "names_tests.rs"]
mod tests;
