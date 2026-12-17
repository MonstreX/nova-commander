//! The panel's own keys (FAR's Registry Browser's where it has them): F3 on a key, F4, Shift+F4, Ctrl+A,
//! Shift+F3, Shift+F6, and F5 / F6 to the registry on the other panel.

use std::io::Write;

use nc_plugin_sdk::system::registry::View;
use nc_plugin_sdk::system::temp_file;
use nc_plugin_sdk::{Error, ErrorKind, KeyAnswer, KeyPress, PanelKey, Which, msg};

use crate::asking::Screen;
use crate::names::{self, Target};
use crate::opening::{self, Address};
use crate::store::Store;
use crate::work::{self, Work, told};
use crate::{Going, PLUGIN, Registry, Shown, data, key_at, no_key, placed};

/// The longest line F4 edits a value's bytes on.
const MOST_LINE: usize = 4096;

/// The keys with their labels (none: the program's stays) on a panel of `store`.
pub fn panel_keys(store: Store) -> Vec<PanelKey> {
    let other = match opening::other(store).view {
        View::Bits32 => msg!(KeyView32, "32-bit"),
        View::Native | View::Bits64 => msg!(KeyView64, "64-bit"),
    };
    [
        ("F3", ""),
        ("F4", ""),
        ("F5", ""),
        ("F6", ""),
        ("Shift+F3", other.text()),
        ("Shift+F4", msg!(KeyNew, "New").text()),
        ("Shift+F6", msg!(KeyRename, "Rename").text()),
        ("Ctrl+A", ""),
    ]
    .map(|(key, label)| PanelKey::new(key, label))
    .to_vec()
}

impl Registry {
    /// The other panel's key when it shows the registry too, with its view.
    fn other_key(&self, instance: &str) -> Option<(Store, String)> {
        let state = self.host.panel(Which::Passive)?;
        if state.plugin.as_deref() != Some(PLUGIN) || !state.visible {
            return None;
        }
        let at_folder = |(_, shown): &(&String, &Shown)| shown.folder == state.folder;
        let other = (self.panels.iter().filter(at_folder)).find(|(name, _)| *name != instance);
        let store = other.map_or_else(|| self.store(instance), |(_, shown)| shown.store);
        Some((store, state.folder))
    }

    /// The active panel read again with the cursor on `name`.
    fn go_onto(&mut self, path: &str, name: String) {
        self.going = Some(Going {
            from: path.to_string(),
            folder: path.to_string(),
            cursor: Some(name),
        });
        self.host.synchro().ask(0);
    }

    /// The panel's own keys.
    pub(crate) fn pressed(
        &mut self,
        instance: &str,
        path: &str,
        press: &KeyPress,
    ) -> Result<KeyAnswer, Error> {
        match press.key.as_str() {
            "F3" => self.view_key(instance, path, press),
            "F4" => self.edit(instance, path, press),
            "Shift+F4" => self.new_value(instance, path),
            "Shift+F3" => self.other_view(instance, path),
            "Shift+F6" => self.rename(instance, path, press),
            "Ctrl+A" => self.change_kind(instance, path, press),
            "F5" => self.copy_to_key(instance, path, press, false),
            "F6" => self.copy_to_key(instance, path, press, true),
            _ => Ok(KeyAnswer::pass()),
        }
    }

    /// F3 on a key (on "..": the key the panel is at) as a `.reg` file; a value is the program's work.
    fn view_key(&self, instance: &str, path: &str, press: &KeyPress) -> Result<KeyAnswer, Error> {
        let Some(place) = placed(path)? else {
            return Ok(KeyAnswer::pass());
        };
        let screen = Screen(self.host);
        let work = Work::new(self.store(instance), &screen);
        let (key, names) = match &press.current {
            None => (place.clone(), Vec::new()),
            Some(name) => match work.target(&place, name)? {
                Target::Value(_) => return Ok(KeyAnswer::pass()),
                Target::Key(real) => (place.join(&real), vec![name.clone()]),
            },
        };
        let data = work.reg_file(&place, &names)?;
        let failed = |error: std::io::Error| told(&error, ".reg");
        let (file, mut handle) = temp_file("nc-registry", ".reg").map_err(failed)?;
        let written = handle.write_all(&data);
        drop(handle);
        if written.is_err() || !self.host.view_titled(&file, &key.text(), true) {
            let _ = std::fs::remove_file(&file);
        }
        written.map_err(failed)?;
        Ok(KeyAnswer::default())
    }

    /// F4 on a value of one line: its dialog. Several lines are the editor's, a key nothing's.
    fn edit(&self, instance: &str, path: &str, press: &KeyPress) -> Result<KeyAnswer, Error> {
        let (Some(place), Some(name)) = (placed(path)?, &press.current) else {
            return Ok(KeyAnswer::pass());
        };
        let screen = Screen(self.host);
        let work = Work::new(self.store(instance), &screen);
        let Target::Value(real) = work.target(&place, name)? else {
            return Ok(KeyAnswer::pass());
        };
        let value = (work.store.value(&place, &real))
            .and_then(|value| value.ok_or_else(|| std::io::ErrorKind::NotFound.into()))
            .map_err(|error| told(&error, name))?;
        let Some(line) = data::to_line(value.kind, &value.data) else {
            return Ok(KeyAnswer::pass());
        };
        let shape = data::shape(value.kind, &value.data);
        if line.len() > MOST_LINE {
            if shape != data::Shape::Bytes {
                return Ok(KeyAnswer::pass());
            }
            let text = msg!(
                LongBytes,
                "Too many bytes to edit on a line: F5 writes them to a file, F5 from there brings it back"
            );
            return Err(Error::new(ErrorKind::Other, text));
        }
        let Some(content) = screen.edit_value(name, (value.kind, shape), &line) else {
            return Ok(KeyAnswer::default());
        };
        work.set(&place, &real, content)?;
        Ok(KeyAnswer::reread())
    }

    fn new_value(&mut self, instance: &str, path: &str) -> Result<KeyAnswer, Error> {
        let place = key_at(path)?;
        let screen = Screen(self.host);
        let work = Work::new(self.store(instance), &screen);
        let Some((name, content)) = screen.new_value() else {
            return Ok(KeyAnswer::default());
        };
        let there = (work.store.value(&place, &name)).map_err(|error| told(&error, &name))?;
        if there.is_some() {
            return Err(work::exists(&name));
        }
        work.set(&place, &name, content)?;
        let shown = self.store(instance).value_shown(&place, &name);
        self.go_onto(path, shown);
        Ok(KeyAnswer::default())
    }

    /// Shift+F3: the same key in the other view.
    fn other_view(&mut self, instance: &str, path: &str) -> Result<KeyAnswer, Error> {
        let store = opening::other(self.store(instance));
        if let Some(place) = placed(path)?
            && !store.has_key(&place)
        {
            let text = msg!(NotInView, "The key is not in the {0} view: {1}");
            let text = text.fill(&[&opening::view_name(store), &place.text()]);
            return Err(Error::new(ErrorKind::NotFound, text));
        }
        let shown = Shown {
            store,
            folder: path.to_string(),
        };
        self.panels.insert(instance.to_string(), shown);
        Ok(KeyAnswer::reread())
    }

    fn rename(&mut self, instance: &str, path: &str, press: &KeyPress) -> Result<KeyAnswer, Error> {
        let Some(name) = &press.current else {
            return Ok(KeyAnswer::default());
        };
        let place = key_at(path)?;
        let screen = Screen(self.host);
        let work = Work::new(self.store(instance), &screen);
        let target = work.target(&place, name)?;
        let (Target::Key(old) | Target::Value(old)) = &target;
        let prompt = msg!(RenameTo, "Rename to:").text();
        let typed = self
            .host
            .input(msg!(RenameTitle, "Rename").text(), prompt, old);
        let Some(new) = typed.filter(|new| new != old) else {
            return Ok(KeyAnswer::default());
        };
        work.rename(&place, name, &new)?;
        let shown = match target {
            Target::Key(_) => names::shown(&new),
            Target::Value(_) => self.store(instance).value_shown(&place, &new),
        };
        self.go_onto(path, shown);
        Ok(KeyAnswer::default())
    }

    fn change_kind(
        &self,
        instance: &str,
        path: &str,
        press: &KeyPress,
    ) -> Result<KeyAnswer, Error> {
        let Some(name) = &press.current else {
            return Ok(KeyAnswer::default());
        };
        let place = key_at(path)?;
        let screen = Screen(self.host);
        let work = Work::new(self.store(instance), &screen);
        let Target::Value(real) = work.target(&place, name)? else {
            return Ok(KeyAnswer::default());
        };
        let value = (work.store.value(&place, &real)).map_err(|error| told(&error, name))?;
        let Some(value) = value else {
            return Ok(KeyAnswer::reread());
        };
        let kind = screen.choose_kind(value.kind);
        let Some(kind) = kind.filter(|kind| *kind != value.kind) else {
            return Ok(KeyAnswer::default());
        };
        let data = data::converted(value.kind, &value.data, kind);
        work.set(&place, &real, (kind, data))?;
        Ok(KeyAnswer::reread())
    }

    /// F5 / F6 with the registry on the other panel too: from key to key. Else the program's way, which
    /// comes back as [`Plugin::get`].
    fn copy_to_key(
        &self,
        instance: &str,
        path: &str,
        press: &KeyPress,
        moving: bool,
    ) -> Result<KeyAnswer, Error> {
        let Some((there, folder)) = self.other_key(instance) else {
            return Ok(KeyAnswer::pass());
        };
        let names = press.targets();
        if names.is_empty() {
            return Ok(KeyAnswer::default());
        }
        let place = key_at(path)?;
        let beside = names::folder(&folder).ok().flatten();
        let offered = beside.as_ref();
        let offered = offered.map_or_else(String::new, |key| opening::address(there, key));
        let (title, prompt) = match moving {
            true => (msg!(MoveTitle, "Move"), msg!(MoveToKey, "Move to the key:")),
            false => (msg!(CopyTitle, "Copy"), msg!(CopyToKey, "Copy to the key:")),
        };
        let Some(typed) = self.host.input(title.text(), prompt.text(), &offered) else {
            return Ok(KeyAnswer::default());
        };
        // Left as offered it is that key to the letter, whatever blanks its names have.
        let to = match typed == offered {
            true => beside.map(|key| (there, key)),
            false => Address::parse(&typed, there)
                .and_then(|address| Some((address.store, address.place?))),
        };
        let (store, key) = to.ok_or_else(|| no_key(&typed))?;
        let screen = Screen(self.host);
        let work = Work::new(self.store(instance), &screen);
        work.copy(&place, &names, (store, &key), moving)?;
        Ok(KeyAnswer {
            reread_passive: true,
            ..KeyAnswer::reread()
        })
    }
}
