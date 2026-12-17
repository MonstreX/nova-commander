//! Entries copied or moved to another key, a key renamed where the registry does not do it itself. A move
//! is a copy and a deletion, so the deletion waits until nothing can be lost by it: the copy is there
//! whole, the two are not one key under two names, and the source is still what was copied.

use std::collections::{HashMap, HashSet};
use std::io;

use nc_plugin_sdk::system::registry::{View, same_name};
use nc_plugin_sdk::{Error, ErrorKind, msg};

use crate::names::{self, Place, Target};
use crate::regfile::Section;
use crate::store::Store;
use crate::work::{Still, Work, bad_key_name, deletion, exists, told};

impl Work<'_> {
    /// The key with all under it as sections at `goal`.
    pub(crate) fn key_sections(self, key: &Place, goal: &Place) -> Result<Vec<Section>, Error> {
        (self.store.sections(key, goal, &mut self.stop()))
            .map_err(|error| told(&error, &key.text()))
    }

    /// The entries as sections in `to`: the values in their key, then the keys with all under them.
    pub(crate) fn read(
        self,
        place: &Place,
        targets: &[Target],
        to: &Place,
    ) -> Result<Vec<Section>, Error> {
        let mut values = Section::key(to.clone());
        let mut keys = Vec::new();
        for target in targets {
            match target {
                Target::Key(name) => {
                    keys.extend(self.key_sections(&place.join(name), &to.join(name))?);
                }
                Target::Value(name) => {
                    let value = (self.store.value(place, name))
                        .and_then(|value| value.ok_or_else(|| io::ErrorKind::NotFound.into()))
                        .map_err(|error| told(&error, name))?;
                    values = values.value(name, Some((value.kind, value.data)));
                }
            }
        }
        let mut sections = Vec::new();
        if !values.values.is_empty() {
            sections.push(values);
        }
        sections.extend(keys);
        Ok(sections)
    }

    /// Whether nothing of the entries is now otherwise than `copied` has them in `to`. Less than that is
    /// well: a deletion half done is gone on with.
    pub(crate) fn unchanged(
        self,
        place: &Place,
        targets: &[Target],
        to: &Place,
        copied: &[Section],
    ) -> Result<(), Error> {
        for target in targets {
            let there = match target {
                Target::Key(name) => self.store.has_key(&place.join(name)),
                Target::Value(name) => (self.store.value(place, name))
                    .map_err(|error| told(&error, name))?
                    .is_some(),
            };
            if there {
                let now = self.read(place, std::slice::from_ref(target), to)?;
                covered(&now, copied)?;
            }
        }
        Ok(())
    }

    /// What may not be moved: a symbolic link, or a key that holds one.
    pub(crate) fn refuse_moving(self, place: &Place, targets: &[Target]) -> Result<(), Error> {
        for target in targets {
            if let Target::Key(name) = target {
                self.refuse_links(&place.join(name))?;
            }
        }
        Ok(())
    }

    /// Refused when the two are one key (by their real places: two names may be one key's), a key is to
    /// go under itself, or (`moving`) over the one it is in.
    fn refuse_itself(
        self,
        place: &Place,
        target: &Target,
        (there, to): (Store, &Place),
        moving: bool,
    ) -> Result<(), Error> {
        let (name, from, goal) = match target {
            Target::Key(name) => (name, place.join(name), to.join(name)),
            Target::Value(name) => (name, place.clone(), to.clone()),
        };
        let real = |store: Store, place: &Place| {
            (store.real(place)).map_err(|error| told(&error, &place.text()))
        };
        let (from, goal) = (real(self.store, &from)?, real(there, &goal)?);
        let itself = match target {
            Target::Key(_) => from.holds(&goal) || (moving && goal.holds(&from)),
            Target::Value(_) => from.holds(&goal) && goal.holds(&from),
        };
        match itself {
            true => {
                let text = msg!(IntoItself, "It cannot be copied into itself: {0}");
                Err(Error::new(ErrorKind::Other, text.fill(&[name])))
            }
            false => Ok(()),
        }
    }

    /// The entries copied (`moving`: moved) into the key `to` of the registry `there`.
    pub fn copy(
        self,
        place: &Place,
        names: &[String],
        (there, to): (Store, &Place),
        moving: bool,
    ) -> Result<(), Error> {
        let targets = self.targets(place, names)?;
        let apart = || {
            let check = |target| self.refuse_itself(place, target, (there, to), moving);
            targets.iter().try_for_each(check)
        };
        apart()?;
        if moving {
            self.refuse_moving(place, &targets)?;
        }
        let is_there = |target: &Target| match target {
            Target::Key(name) => there.has_key(&to.join(name)),
            Target::Value(name) => there.value(to, name).is_ok_and(|value| value.is_some()),
        };
        let taken = names.iter().zip(&targets);
        let taken: Vec<String> = (taken.filter(|(_, target)| is_there(target)))
            .map(|(name, _)| name.clone())
            .collect();
        self.ask_replace(&taken)?;
        // Read once the question is answered: it may stand long.
        let sections = self.read(place, &targets, to)?;
        let goal = Work::new(there, self.user);
        goal.change(&sections)?;
        if !moving {
            return Ok(());
        }
        let still = || {
            apart()?;
            self.unchanged(place, &targets, to, &sections)
        };
        goal.delete_copied(&sections, self, &deletion(place, &targets), false, &still)
    }

    /// What was copied deleted where it was (`from`), once the copy is there whole and `still` agrees.
    pub(crate) fn delete_copied(
        self,
        copied: &[Section],
        from: Self,
        deleted: &[Section],
        admin: bool,
        still: Still,
    ) -> Result<(), Error> {
        let whole = || match self.store.holds(copied) {
            true => still(),
            false => {
                let text = msg!(
                    NotWhole,
                    "The copy is not whole: what it was made from is left as it was"
                );
                Err(Error::new(ErrorKind::Other, text))
            }
        };
        whole()?;
        match admin {
            true => from.change_as_admin(deleted),
            false => from.change_if(deleted, &whole),
        }
    }

    pub(crate) fn rename_key(self, key: &Place, new: &str) -> Result<(), Error> {
        if !names::is_key_name(new) {
            return Err(bad_key_name(new));
        }
        let Some((parent, old)) = key.parent() else {
            return Err(told(&io::ErrorKind::PermissionDenied.into(), key.name()));
        };
        let (target, text) = (parent.join(new), key.text());
        let same = same_name(old, new);
        if !same && self.store.has_key(&target) {
            return Err(exists(new));
        }
        // Where the registry does not do it: a copy, then the deletion.
        let admin = match self.store.rename_key(key, new) {
            Ok(()) => return Ok(()),
            Err(error) => match error.kind() {
                io::ErrorKind::PermissionDenied => true,
                io::ErrorKind::Unsupported if self.store.view != View::Native => false,
                _ => return Err(told(&error, &text)),
            },
        };
        // Copied over itself and then deleted it would be gone.
        if same {
            let text = msg!(
                CaseOnly,
                "The case of this key's name cannot be changed here: {0}"
            );
            return Err(Error::new(ErrorKind::Unsupported, text.fill(&[&old])));
        }
        if admin {
            self.ask_admin(&text)?;
        }
        self.refuse_links(key)?;
        let copied = self.key_sections(key, &target)?;
        match admin {
            true => self.change_as_admin(&copied)?,
            false => self.change(&copied)?,
        }
        let still = || match self.store.has_key(key) {
            true => covered(&self.key_sections(key, &target)?, &copied),
            false => Ok(()),
        };
        let deleted = [Section::deleted(key.clone())];
        self.delete_copied(&copied, self, &deleted, admin, &still)
    }
}

/// Refused when `now` has a key or a value `copied` has not, or has otherwise.
fn covered(now: &[Section], copied: &[Section]) -> Result<(), Error> {
    let copies = copied.iter().map(|section| (&section.place, section));
    let copies: HashMap<&Place, &Section> = copies.collect();
    for section in now {
        let copy = copies.get(&section.place);
        let values = copy.map(|copy| copy.values.iter().collect::<HashSet<_>>());
        let is_copied = |value| values.as_ref().is_some_and(|values| values.contains(value));
        if copy.is_none() || !section.values.iter().all(is_copied) {
            let text = msg!(
                ChangedMeanwhile,
                "It has changed since it was copied, so it is left where it was: {0}"
            );
            let name = section.place.text();
            return Err(Error::new(ErrorKind::Other, text.fill(&[&name])));
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "moving_tests.rs"]
mod tests;
