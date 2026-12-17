//! A key's address as it is typed and shown: `reg:HKEY_CURRENT_USER\Software`, `reg32:` for the 32-bit
//! view, `reg64:` for the 64-bit one.

use nc_plugin_sdk::system::registry::View;

use crate::names::{self, Place};
use crate::store::Store;

/// The system's own view.
pub const NATIVE: Store = Store { view: View::Native };
/// What 32-bit programs see.
pub const BITS_32: Store = Store { view: View::Bits32 };

/// The command line's prefixes.
pub const PREFIXES: [&str; 3] = ["reg", "reg32", "reg64"];

/// The view a prefix names: the program is a 64-bit one, its own view the 64-bit registry.
pub fn store_of(prefix: &str) -> Store {
    match prefix.eq_ignore_ascii_case("reg32") {
        true => BITS_32,
        false => NATIVE,
    }
}

/// The other view.
pub fn other(store: Store) -> Store {
    if store == BITS_32 { NATIVE } else { BITS_32 }
}

pub fn view_name(store: Store) -> &'static str {
    if store == BITS_32 { "32-bit" } else { "64-bit" }
}

pub fn prefix(store: Store) -> &'static str {
    if store == BITS_32 { "reg32:" } else { "reg:" }
}

/// The key with its view, as [`Address::parse`] reads it.
pub fn address(store: Store, place: &Place) -> String {
    format!("{}{}", prefix(store), place.text())
}

/// The panel's title: the 32-bit view told at the end too, a narrow panel cuts a long key's start.
pub fn panel_title(store: Store, place: Option<&Place>) -> String {
    let address = place.map_or_else(|| prefix(store).to_string(), |place| address(store, place));
    match store == BITS_32 {
        true => format!("{address} ({})", view_name(store)),
        false => address,
    }
}

/// A key in its view; no key: the registry's top.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    pub store: Store,
    pub place: Option<Place>,
}

impl Address {
    /// The address typed, in the view `store` unless it names one; none when it names no key.
    pub fn parse(text: &str, store: Store) -> Option<Self> {
        let text = text.trim();
        let (store, text) = match text.split_once(':') {
            Some((prefix, rest))
                if PREFIXES
                    .iter()
                    .any(|known| known.eq_ignore_ascii_case(prefix)) =>
            {
                (store_of(prefix), rest)
            }
            _ => (store, text),
        };
        let place = match text.trim().trim_matches(['\\', '/']) {
            "" => None,
            _ => Some(names::typed(text)?),
        };
        Some(Self { store, place })
    }
}

#[cfg(test)]
mod tests {
    use nc_plugin_sdk::system::registry::Root;

    use super::*;

    #[test]
    fn an_address_is_read_as_it_is_shown() {
        let place = Place::new(Root::CurrentUser, r"Software\a:b");
        for store in [NATIVE, BITS_32] {
            let text = address(store, &place);
            let read = Address::parse(&text, other(store)).unwrap();
            assert_eq!((read.store, read.place.as_ref()), (store, Some(&place)));
            assert_eq!(other(other(store)), store);
        }
        assert_eq!(
            address(BITS_32, &place),
            r"reg32:HKEY_CURRENT_USER\Software\a:b"
        );
    }

    #[test]
    fn without_a_prefix_the_view_is_the_panels() {
        let read = Address::parse(r"HKCU\a:b", BITS_32).unwrap();
        assert_eq!(read.store, BITS_32);
        assert_eq!(read.place, Some(Place::new(Root::CurrentUser, "a:b")));
        let wide = Address::parse("REG64:HKCU", BITS_32).unwrap();
        assert_eq!(wide.store, NATIVE);
    }

    #[test]
    fn the_title_ends_with_the_32_bit_view() {
        let place = Place::new(Root::CurrentUser, "a");
        let title = |store| panel_title(store, Some(&place));
        assert_eq!(title(NATIVE), r"reg:HKEY_CURRENT_USER\a");
        assert_eq!(title(BITS_32), r"reg32:HKEY_CURRENT_USER\a (32-bit)");
        assert_eq!(panel_title(NATIVE, None), "reg:");
    }

    #[test]
    fn nothing_typed_is_the_top_and_nonsense_is_none() {
        for text in ["", "  ", r"\", "reg32:"] {
            assert_eq!(Address::parse(text, NATIVE).unwrap().place, None, "{text}");
        }
        assert_eq!(Address::parse("nothing", NATIVE), None);
    }

    #[test]
    fn views_by_their_prefixes_and_names() {
        assert_eq!(store_of("REG32"), BITS_32);
        assert_eq!((store_of("reg"), store_of("reg64")), (NATIVE, NATIVE));
        assert_eq!(
            (view_name(BITS_32), view_name(NATIVE)),
            ("32-bit", "64-bit")
        );
    }
}
