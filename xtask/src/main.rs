//! Development tasks (ADR-0016). `cargo run -p xtask -- package <folder> [--release] [--test-plugins]
//! [--archive]` builds the workspace and lays out the portable folder the program is installed as (with
//! `--archive` also `<folder>.tar.gz` of what was laid out, the Linux package: S7.5+), the program, and
//! `plugins\<name>\` with each plugin's `plugin.json` and library. Plugins marked `"test": true` in their
//! manifest (the probe) come only with `--test-plugins`; those naming `"systems"` (`["windows"]`: the
//! network's, the process list's) only on those systems. The build's own folder may be the folder
//! (`package target\debug`): the program stays, the plugins are laid out beside it for the debug runs.
//! Colorer's syntax schemes go to `hrc\` (ADR-0024); the language files beside the program, the
//! English one made from the code's `msg!` (ADR-0033, `lng`); the help files beside them, their
//! index filled (ADR-0034, `hlf`). On Windows `--release` builds for Windows 7 and checks what the
//! package's files import (ADR-0044, `windows7`).

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("xtask: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[String]) -> Result<(), String> {
    let [task, folder, flags @ ..] = args else {
        return Err("usage: package <folder> [--release] [--test-plugins] [--archive]".to_string());
    };
    if task != "package" {
        return Err(format!("unknown task {task:?}"));
    }
    let release = flags.iter().any(|flag| flag == "--release");
    let plugins = if !PLUGINS_LOAD {
        Plugins::None
    } else if flags.iter().any(|flag| flag == "--test-plugins") {
        Plugins::WithTests
    } else {
        Plugins::Real
    };
    let root = workspace_root()?;
    let for_windows7 = release && cfg!(all(windows, target_arch = "x86_64"));
    build(&root, release, for_windows7)?;
    let mut built = target_dir(&root);
    if for_windows7 {
        built.push(windows7::TARGET);
    }
    built.push(if release { "release" } else { "debug" });
    let laid_out = package(&root, &built, Path::new(folder), plugins)?;
    if for_windows7 {
        windows7::check(&laid_files(Path::new(folder))?)?;
    }
    if flags.iter().any(|flag| flag == "--archive") {
        archive(Path::new(folder), &laid_out)?;
    }
    Ok(())
}

/// What the package lays out in its folder, the parts an archive takes (the user's settings and logs
/// there stay out, and the plugins are the ones this run laid out).
const LAID_OUT: [&str; 11] = [
    // The package's list of its files (the updater's, ADR-0036).
    MANIFEST,
    "LICENSE",
    "THIRD-PARTY-NOTICES.md",
    "hrc",
    "NovaEng.lng",
    "NovaRus.lng",
    "NovaEng.hlf",
    "NovaRus.hlf",
    "nova-commander",
    // Linux's only (`desktop_entry`).
    "install-desktop-entry.sh",
    "nova-commander.png",
];

/// The archive's entries under the folder's own name: the program with the system's suffix, the rest
/// that is there, and the plugins `plugins` names (review of the Linux implementation E16: other ones
/// left in the folder were packed too).
fn archive_entries(
    folder: &Path,
    plugins: &[String],
) -> Result<(PathBuf, String, Vec<String>), String> {
    let name = folder
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| format!("{}: no plain folder name to archive", folder.display()))?
        .to_string();
    let parent = folder
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .to_path_buf();
    let entries = LAID_OUT
        .iter()
        .map(|part| match *part {
            "nova-commander" => format!("nova-commander{}", std::env::consts::EXE_SUFFIX),
            other => other.to_string(),
        })
        .chain(plugins.iter().map(|plugin| format!("plugins/{plugin}")))
        .filter(|part| folder.join(part).exists())
        .map(|part| format!("{name}/{part}"))
        .collect();
    Ok((parent, name, entries))
}

/// `<folder>.tar.gz` beside the folder, by the system's `tar` (GNU's on Linux, bsdtar on Windows); on
/// Unix its entries are root's (review E16: the builder's uid and name went into it) and nobody else's
/// to write.
fn archive(folder: &Path, plugins: &[String]) -> Result<(), String> {
    let (parent, name, entries) = archive_entries(folder, plugins)?;
    let file = format!("{name}.tar.gz");
    let owner: &[&str] = if cfg!(windows) {
        &[]
    } else {
        // Writable by the owner alone: built from a Windows drive (WSL's /mnt), every file is 777.
        &["--owner=0", "--group=0", "--numeric-owner", "--mode=go-w"]
    };
    let status = Command::new("tar")
        .current_dir(&parent)
        .args(["-czf", &file])
        .args(owner)
        .args(&entries)
        .status()
        .map_err(|error| format!("tar: {error}"))?;
    if !status.success() {
        return Err(format!("tar failed: {status}"));
    }
    println!("archived into {}", parent.join(file).display());
    Ok(())
}

/// Which of the repository's plugins go into the folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Plugins {
    /// None: the program loads none where it is built.
    None,
    /// Those not marked `"test": true`.
    Real,
    /// All, the probe too.
    WithTests,
}

fn workspace_root() -> Result<PathBuf, String> {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| "no workspace above xtask".to_string())
}

fn target_dir(root: &Path) -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), PathBuf::from)
}

fn build(root: &Path, release: bool, for_windows7: bool) -> Result<(), String> {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut command = Command::new(cargo);
    // Not itself: its own program is running.
    command
        .current_dir(root)
        .args(["build", "--workspace", "--exclude", "xtask"]);
    if release {
        command.arg("--release");
    }
    if for_windows7 {
        windows7::sources_are_there()?;
        windows7::build_for(&mut command);
    }
    let status = command.status().map_err(|error| error.to_string())?;
    status
        .success()
        .then_some(())
        .ok_or_else(|| format!("cargo build failed: {status}"))
}

/// Whether the program loads plugins where it is built: Windows and Linux (`dlopen` since S7.5e1);
/// elsewhere the package leaves them out (and takes away those of an earlier packaging), so the program
/// does not greet the user with an error for each.
const PLUGINS_LOAD: bool = cfg!(any(windows, target_os = "linux"));

/// Whether a plugin's manifest lets it go to this system: no `"systems"`, or this one among them.
fn for_this_system(manifest: &serde_json::Value) -> bool {
    manifest["systems"].as_array().is_none_or(|systems| {
        systems
            .iter()
            .any(|system| system.as_str() == Some(std::env::consts::OS))
    })
}

/// The program and its plugins in `folder`.
/// Lays the program out in `folder`; the plugins laid out, by their folders' names.
fn package(
    root: &Path,
    built: &Path,
    folder: &Path,
    plugins: Plugins,
) -> Result<Vec<String>, String> {
    let exe = format!("nova-commander{}", std::env::consts::EXE_SUFFIX);
    LAID.with(|laid| laid.borrow_mut().clear());
    std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    copy(&built.join(&exe), &folder.join(&exe))?;
    // The licence and Far Manager's notice go with the program, as both licences ask.
    for notice in ["LICENSE", "THIRD-PARTY-NOTICES.md"] {
        copy(&root.join(notice), &folder.join(notice))?;
    }
    if cfg!(target_os = "linux") {
        desktop_entry(root, folder)?;
    }
    // Colorer's syntax schemes as data beside the program (ADR-0024 §2): the repository's files
    // written over, the user's own ones there kept.
    copy_tree(
        &root.join("assets").join("colorer").join("hrc"),
        &folder.join("hrc"),
    )?;
    let version = program_version(root)?;
    languages(root, folder, &version)?;
    let entries = std::fs::read_dir(root.join("plugins")).map_err(|error| error.to_string())?;
    let mut laid_out = Vec::new();
    for entry in entries.flatten() {
        let manifest_path = entry.path().join("plugin.json");
        let Ok(text) = std::fs::read_to_string(&manifest_path) else {
            continue;
        };
        let manifest: serde_json::Value =
            serde_json::from_str(&text).map_err(|error| format!("{manifest_path:?}: {error}"))?;
        // This repository's plugins are laid out anew (a test plugin of an earlier packaging goes); other
        // plugins in the folder, and their files, stay.
        let place = folder.join("plugins").join(entry.file_name());
        if place.exists() {
            std::fs::remove_dir_all(&place).map_err(|error| error.to_string())?;
        }
        let test = manifest["test"].as_bool() == Some(true);
        match plugins {
            Plugins::None => continue,
            Plugins::Real if test => continue,
            Plugins::Real | Plugins::WithTests if !for_this_system(&manifest) => continue,
            Plugins::Real | Plugins::WithTests => {}
        }
        // As the host takes it: letters, digits, `-` and `_`.
        let library = manifest["library"]
            .as_str()
            .filter(|name| {
                !name.is_empty()
                    && name
                        .chars()
                        .all(|ch| ch.is_alphanumeric() || ch == '-' || ch == '_')
            })
            .ok_or_else(|| format!("{manifest_path:?}: no library named plainly"))?;
        let file = format!(
            "{}{library}{}",
            std::env::consts::DLL_PREFIX,
            std::env::consts::DLL_SUFFIX
        );
        std::fs::create_dir_all(&place).map_err(|error| error.to_string())?;
        copy(&manifest_path, &place.join("plugin.json"))?;
        copy(&built.join(&file), &place.join(&file))?;
        plugin_languages(&entry.path(), &place, &version)?;
        laid_out.push(entry.file_name().to_string_lossy().into_owned());
    }
    write_manifest(folder)?;
    println!("packaged into {}", folder.display());
    laid_out.sort();
    Ok(laid_out)
}

/// The program's version as its help shows it (FAR's `FULLVERSION`, "3.0.6226.0 x64"): the root
/// `Cargo.toml`'s `[package]` version, then the architecture by FAR's names, as the program's own
/// `app::about` names it.
fn program_version(root: &Path) -> Result<String, String> {
    let path = root.join("Cargo.toml");
    let text =
        std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    let version = text
        .lines()
        .skip_while(|line| line.trim() != "[package]")
        .take_while(|line| !line.starts_with('[') || line.trim() == "[package]")
        .find_map(|line| line.strip_prefix("version = \"")?.strip_suffix('"'))
        .ok_or_else(|| format!("{}: no [package] version", path.display()))?;
    let architecture = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "ARM64",
        other => other,
    };
    Ok(format!("{version} {architecture}"))
}

/// The language files beside the program (ADR-0033, FAR's place): the English one made from the code,
/// the others the repository's.
fn languages(root: &Path, folder: &Path, version: &str) -> Result<(), String> {
    let english = lng::english_file(&lng::code_texts(&root.join("src"))?, lng::ENGLISH_FILE);
    let path = folder.join(lng::ENGLISH_FILE);
    std::fs::write(&path, english).map_err(|error| format!("{}: {error}", path.display()))?;
    laid(&path);
    let dir = (lng::LANGUAGES_DIR.iter()).fold(root.to_path_buf(), |path, part| path.join(part));
    let files = std::fs::read_dir(&dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    for file in files.flatten() {
        if file.path().extension().is_some_and(|ext| ext == "lng") {
            copy(&file.path(), &folder.join(file.file_name()))?;
        }
    }
    // The help files beside them (ADR-0034, FAR's place), their index filled.
    let help = (hlf::HELP_DIR.iter()).fold(root.to_path_buf(), |path, part| path.join(part));
    hlf::lay_out(&help, folder, version)
}

/// A plugin's language files beside its library (ADR-0033, L3; FAR's `AlignEng.lng`): its English one
/// made from its code's `msg!` (none when it has no texts or no code), the others its `lang` folder's.
fn plugin_languages(source: &Path, place: &Path, version: &str) -> Result<(), String> {
    let name = source
        .file_name()
        .map(|name| name.to_string_lossy().into_owned());
    let name = name.unwrap_or_default();
    let code = source.join("src");
    let texts = if code.is_dir() {
        lng::code_texts(&code)?
    } else {
        Default::default()
    };
    if !texts.is_empty() {
        let file = lng::plugin_file(&name, "Eng");
        let path = place.join(&file);
        std::fs::write(&path, lng::english_file(&texts, &file))
            .map_err(|error| format!("{}: {error}", path.display()))?;
        laid(&path);
    }
    if let Ok(files) = std::fs::read_dir(source.join(lng::PLUGIN_LANGUAGES_DIR)) {
        for file in files.flatten() {
            if file.path().extension().is_some_and(|ext| ext == "lng") {
                copy(&file.path(), &place.join(file.file_name()))?;
            }
        }
    }
    // Its help files beside them (ADR-0034, FAR's place).
    hlf::lay_out(&source.join(hlf::PLUGIN_HELP_DIR), place, version)
}

/// Linux's way into the desktop's application menu: the script that adds the program's desktop entry
/// (run in a terminal, as far2l's `far2l-tty.desktop`), runnable, and the icon it names.
fn desktop_entry(root: &Path, folder: &Path) -> Result<(), String> {
    let script = "install-desktop-entry.sh";
    copy(
        &root.join("assets").join("linux").join(script),
        &folder.join(script),
    )?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let path = folder.join(script);
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
            .map_err(|error| format!("{}: {error}", path.display()))?;
    }
    let icon = "nova-commander.png";
    copy(
        &root.join("assets").join("icon").join(icon),
        &folder.join(icon),
    )
}

/// A folder's files copied into another, its subfolders too.
fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|error| format!("{}: {error}", to.display()))?;
    let entries =
        std::fs::read_dir(from).map_err(|error| format!("{}: {error}", from.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| error.to_string())?;
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            copy(&entry.path(), &target)?;
        }
    }
    Ok(())
}

/// The package's list of its files, beside the program (its `update::install::MANIFEST`, ADR-0036): an
/// update removes the files the old list has and the new one has not, never another file there.
const MANIFEST: &str = "package-files.txt";

thread_local! {
    /// The files this packaging has written.
    static LAID: std::cell::RefCell<Vec<std::path::PathBuf>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// `path` written by the packaging: in the package's list.
fn laid(path: &Path) {
    LAID.with(|laid| laid.borrow_mut().push(path.to_path_buf()));
}

/// The package's list written in `folder`: its files' paths below it, `/` between names, sorted.
fn write_manifest(folder: &Path) -> Result<(), String> {
    let written = LAID.with(|laid| laid.take());
    let mut names: Vec<String> = (written.iter())
        .filter_map(|path| path.strip_prefix(folder).ok())
        .map(|inner| {
            let parts: Vec<String> = (inner.components())
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect();
            parts.join("/")
        })
        .collect();
    names.push(MANIFEST.to_string());
    names.sort();
    names.dedup();
    let path = folder.join(MANIFEST);
    std::fs::write(&path, names.join("\n") + "\n")
        .map_err(|error| format!("{}: {error}", path.display()))
}

/// The files the package's list in `folder` names.
fn laid_files(folder: &Path) -> Result<Vec<PathBuf>, String> {
    let path = folder.join(MANIFEST);
    let names =
        std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(names.lines().map(|name| folder.join(name)).collect())
}

/// `from` copied to `to`; nothing when they are one file (the build's own folder packaged in place, as
/// `package target\debug` lays the plugins out for the debug program).
fn copy(from: &Path, to: &Path) -> Result<(), String> {
    laid(to);
    if let (Ok(source), Ok(target)) = (from.canonicalize(), to.canonicalize())
        && source == target
    {
        return Ok(());
    }
    std::fs::copy(from, to)
        .map(|_| ())
        .map_err(|error| format!("{} -> {}: {error}", from.display(), to.display()))
}

mod hlf;
mod lng;
mod windows7;

#[cfg(test)]
mod tests;
