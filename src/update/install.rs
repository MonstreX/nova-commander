//! The unpacked package put in place of the program's files (ADR-0036 §4): each old file renamed
//! `<name>.nc-old` (a running executable or a loaded library may be renamed, not written), the new one
//! renamed into its place; a file the old package listed (`package-files.txt`) and the new one does
//! not is renamed the same way (a plugin dropped from the package goes). Any failure renames back all
//! done, the program as it was. Each old name is kept in `.nc-update/old.txt` before its file is
//! renamed; the next start removes them (one a program still runs from is left for a later start).

use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::lang::msg;
use crate::platform::program;

/// The updater's folder in the program's.
pub const FOLDER: &str = ".nc-update";
/// The package's list of its files (its folder's paths, `/` between names): what an update to a
/// package without them removes.
pub const MANIFEST: &str = "package-files.txt";
/// The old files' list in the updater's folder.
const OLD_LIST: &str = "old.txt";
/// The mark of an old file's name.
const OLD_MARK: &str = ".nc-old";
/// A work folder in it (`stage-…`) older than this is an update that never ended.
const STALE: Duration = Duration::from_secs(24 * 60 * 60);

/// One file's step: its old one's new name, whether the new one was put at `target`, the folders
/// made for it (outermost first).
struct Step {
    target: PathBuf,
    old: Option<PathBuf>,
    placed: bool,
    made: Vec<PathBuf>,
}

/// The files `files` (paths below `staged`) put in place below `program`; the old package's files the
/// new one has not renamed away too.
pub fn put_in_place(program: &Path, staged: &Path, files: &[PathBuf]) -> io::Result<()> {
    let own = program::own_exe().and_then(fs::canonicalize).ok();
    let dropped = dropped(program, files);
    let mut list = open_list(program)?;
    let mut done: Vec<Step> = Vec::new();
    let mut own_moved = None;
    let work =
        (files.iter().map(|inner| (inner, true))).chain(dropped.iter().map(|inner| (inner, false)));
    for (inner, new) in work {
        let target = program.join(inner);
        let is_own = own.is_some() && fs::canonicalize(&target).ok() == own;
        match put_one(program, staged, inner, new, &mut list) {
            Ok(step) => {
                if is_own {
                    own_moved.clone_from(&step.old);
                }
                done.push(step);
            }
            Err(error) => return Err(failed(&target, &error, &undo(&done))),
        }
    }
    // Every name is in the list already: its last bytes on the disk are not worth an error.
    let _ = list.sync_all();
    if let Some(old) = own_moved {
        program::set_own_exe(old);
    }
    Ok(())
}

/// The old package's files (its list's) the new `files` do not have: plain paths below the program's
/// folder, files there now, never the updater's folder.
fn dropped(program: &Path, files: &[PathBuf]) -> Vec<PathBuf> {
    let Ok(text) = fs::read_to_string(program.join(MANIFEST)) else {
        return Vec::new();
    };
    (text.lines())
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.contains(['\\', ':']))
        .map(|line| line.split('/').collect::<PathBuf>())
        .filter(|inner| {
            inner
                .components()
                .all(|part| matches!(part, Component::Normal(_)))
                && !inner.starts_with(FOLDER)
                && !files.contains(inner)
                && fs::symlink_metadata(program.join(inner)).is_ok_and(|meta| meta.is_file())
        })
        .collect()
}

/// The list of old names, opened to add to.
fn open_list(program: &Path) -> io::Result<fs::File> {
    let folder = program.join(FOLDER);
    fs::create_dir_all(&folder)?;
    fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(folder.join(OLD_LIST))
}

/// One file's step (`new`: the staged one put in its place, else the old one only renamed away); a
/// failure undoes what it did.
fn put_one(
    program: &Path,
    staged: &Path,
    inner: &Path,
    new: bool,
    list: &mut fs::File,
) -> io::Result<Step> {
    let mut step = Step {
        target: program.join(inner),
        old: None,
        placed: false,
        made: Vec::new(),
    };
    match move_into(&mut step, program, &staged.join(inner), new, list) {
        Ok(()) => Ok(step),
        Err(error) => {
            undo_step(&step);
            Err(error)
        }
    }
}

fn move_into(
    step: &mut Step,
    program: &Path,
    source: &Path,
    new: bool,
    list: &mut fs::File,
) -> io::Result<()> {
    if new {
        make_parents(step, program)?;
    }
    match fs::symlink_metadata(&step.target) {
        Ok(_) => {
            let old = free_old_name(&step.target)?;
            remember(list, program, &old)?;
            fs::rename(&step.target, &old)?;
            step.old = Some(old);
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    if new {
        fs::rename(source, &step.target)?;
        step.placed = true;
    }
    Ok(())
}

/// The folders up to the target's made, each one noted as it is.
fn make_parents(step: &mut Step, program: &Path) -> io::Result<()> {
    let Some(parent) = step.target.parent() else {
        return Ok(());
    };
    let missing: Vec<&Path> = (parent.ancestors())
        .take_while(|dir| *dir != program && fs::symlink_metadata(dir).is_err())
        .collect();
    for dir in missing.into_iter().rev() {
        fs::create_dir(dir)?;
        step.made.push(dir.to_path_buf());
    }
    Ok(())
}

/// `old`'s name added to the list the next start reads, before its file is renamed.
fn remember(list: &mut fs::File, program: &Path, old: &Path) -> io::Result<()> {
    match old.strip_prefix(program) {
        Ok(inner) => writeln!(list, "{}", inner.to_string_lossy()),
        Err(_) => Ok(()),
    }
}

/// `<name>.nc-old`, or with a number when that one is still there (held by a program still running).
fn free_old_name(target: &Path) -> io::Result<PathBuf> {
    let name = target.file_name().unwrap_or_default().to_string_lossy();
    for number in 0..100 {
        let mark = match number {
            0 => OLD_MARK.to_string(),
            number => format!("{OLD_MARK}{number}"),
        };
        let old = target.with_file_name(format!("{name}{mark}"));
        match fs::symlink_metadata(&old) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(old),
            _ if !program::runs_a_process(&old) && fs::remove_file(&old).is_ok() => return Ok(old),
            _ => {}
        }
    }
    Err(io::Error::other(format!(
        "{}: no free name",
        target.display()
    )))
}

/// One step undone: the new file removed, the old one back, the folders made removed; the file not
/// put back as it was, if any.
fn undo_step(step: &Step) -> Option<PathBuf> {
    if step.placed {
        let _ = fs::remove_file(&step.target);
    }
    let back = match &step.old {
        Some(old) => fs::rename(old, &step.target).is_ok(),
        None => !step.placed || fs::symlink_metadata(&step.target).is_err(),
    };
    for dir in step.made.iter().rev() {
        let _ = fs::remove_dir(dir);
    }
    (!back).then(|| step.target.clone())
}

/// The steps done undone, the last first: the files not put back as they were.
fn undo(done: &[Step]) -> Vec<PathBuf> {
    done.iter().rev().filter_map(undo_step).collect()
}

/// The failure at `target`, with the files the undoing could not put back named.
fn failed(target: &Path, error: &io::Error, left: &[PathBuf]) -> io::Error {
    let mut text = format!("{}: {error}", target.display());
    if !left.is_empty() {
        let names: Vec<String> = left.iter().map(|path| path.display().to_string()).collect();
        let not_back = msg!(UpdNotPutBack, "Not put back as they were: {0}.");
        text = format!("{text} {}", not_back.fill(&[&names.join(", ")]));
    }
    io::Error::new(error.kind(), text)
}

/// What an update left behind removed (at the start): the old files listed, then the list; work
/// folders of updates that never ended. One that cannot be removed yet stays listed.
pub fn clear_leftovers(program: &Path) {
    clear(program, STALE);
}

/// [`clear_leftovers`] with work folders `stale` past their last change.
fn clear(program: &Path, stale: Duration) {
    let folder = program.join(FOLDER);
    let list = folder.join(OLD_LIST);
    if let Ok(text) = fs::read_to_string(&list) {
        let kept: Vec<&str> = (text.lines())
            .filter(|line| !line.is_empty())
            .filter(|line| !removed(program, line))
            .collect();
        let _ = match kept.is_empty() {
            true => fs::remove_file(&list),
            false => fs::write(&list, kept.join("\n") + "\n"),
        };
    }
    if let Ok(entries) = fs::read_dir(&folder) {
        for entry in entries.flatten() {
            let old = (entry.metadata().and_then(|meta| meta.modified()).ok())
                .and_then(|time| SystemTime::now().duration_since(time).ok())
                .is_some_and(|age| age >= stale);
            if old && entry.file_name().to_string_lossy().starts_with("stage-") {
                let _ = fs::remove_dir_all(entry.path());
            }
        }
    }
    let _ = fs::remove_dir(&folder);
}

/// Whether the listed old file `line` is gone (removed now, or already): only an old file's name
/// below the program's folder is ever removed, never one a program runs from; the folders it leaves
/// empty go with it (a dropped plugin's).
fn removed(program: &Path, line: &str) -> bool {
    let inner = Path::new(line);
    let plain = inner
        .components()
        .all(|part| matches!(part, Component::Normal(_)));
    let marked = (inner.file_name()).is_some_and(|name| name.to_string_lossy().contains(OLD_MARK));
    if !plain || !marked {
        return true;
    }
    let path = program.join(inner);
    if program::runs_a_process(&path) {
        return false;
    }
    let gone = match fs::remove_file(&path) {
        Ok(()) => true,
        Err(error) => error.kind() == io::ErrorKind::NotFound,
    };
    if gone {
        let parents = path.ancestors().skip(1).take_while(|dir| *dir != program);
        for dir in parents {
            if fs::remove_dir(dir).is_err() {
                break;
            }
        }
    }
    gone
}

#[cfg(test)]
#[path = "install_tests.rs"]
mod tests;
