//! A phone the desktop took first (ADR-0043 §7, Linux): GNOME's gvfs mounts a phone plugged in, KDE's kiod
//! opens it, and its USB connection has room for one program. Who has the device's file open is seen in
//! `/proc`; the user is asked, then the desktop lets the phone go by its own means. Elsewhere nobody holds
//! a phone, and nothing here finds anybody.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use nc_plugin_sdk::{Host, Message, msg};

use crate::phone::Fault;
use crate::phones::Found;

/// How often the one who waits for a program looks at Esc.
const LOOK: Duration = Duration::from_millis(50);

#[derive(Debug, Clone, PartialEq, Eq)]
enum Holder {
    /// GNOME's gvfs: the phone is mounted.
    Mounted,
    /// KDE's service of this name; it starts again when it is wanted.
    Service(String),
    Program(String),
}

impl Holder {
    fn of_program(name: String) -> Self {
        match name.as_str() {
            "gvfsd-mtp" | "gvfsd-gphoto2" => Self::Mounted,
            "kiod5" | "kiod6" => Self::Service(name),
            _ => Self::Program(name),
        }
    }
}

/// What a file of the system's says, with no line's end.
fn said(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    Some(text.trim().to_string()).filter(|text| !text.is_empty())
}

/// The USB device of the phone `serial`: its numbers of the bus and on it.
fn device_of(sys: &Path, serial: &str) -> Option<(u32, u32)> {
    let devices = std::fs::read_dir(sys).ok()?.flatten();
    let ours = |folder: &PathBuf| said(&folder.join("serial")).is_some_and(|found| found == serial);
    let folder = devices.map(|device| device.path()).find(ours)?;
    let number = |name: &str| said(&folder.join(name))?.parse().ok();
    Some((number("busnum")?, number("devnum")?))
}

/// Who has the file `device` open: the desktop's own programs before the others. Another user's are not
/// seen.
fn holder_of(proc: &Path, device: &Path) -> Option<Holder> {
    let holds = |process: &PathBuf| {
        let files = std::fs::read_dir(process.join("fd")).into_iter().flatten();
        (files.flatten())
            .any(|file| std::fs::read_link(file.path()).is_ok_and(|target| target == device))
    };
    let ours = std::process::id().to_string();
    let processes = std::fs::read_dir(proc).ok()?.flatten();
    let holders = processes
        .filter(|process| process.file_name() != ours.as_str())
        .map(|process| process.path())
        .filter(holds)
        .filter_map(|process| said(&process.join("comm")))
        // It has the phone's debugging, a connection beside this one: closed, it would free nothing.
        .filter(|name| name != "adb")
        .map(Holder::of_program);
    holders.min_by_key(|holder| matches!(holder, Holder::Program(_)))
}

/// The address of the phone's mount in what `gio mount -l` lists: the one with the phone's serial number
/// or its USB place, or the only phone's there is.
fn mount_of(listed: &str, serial: &str, (bus, device): (u32, u32)) -> Option<String> {
    let addresses = || {
        (listed.lines())
            .filter_map(|line| line.rsplit_once(" -> "))
            .map(|(_, address)| address.trim())
            .filter(|address| address.starts_with("mtp://") || address.starts_with("gphoto2://"))
    };
    let place = format!("usb:{bus:03},{device:03}");
    let ours = addresses().find(|address| {
        let plain = address.replace("%3A", ":").replace("%2C", ",");
        address.contains(serial) || plain.contains(&place)
    });
    let only = || addresses().next().filter(|_| addresses().count() == 1);
    ours.or_else(only).map(str::to_string)
}

/// What the program writes, once it has ended well; `stopped` ends it.
fn run(program: &str, arguments: &[&str], stopped: &dyn Fn() -> bool) -> Option<String> {
    let mut child = Command::new(program)
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(None) if !stopped() => std::thread::sleep(LOOK),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let output = child.wait_with_output().ok()?;
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The desktop's holder made to let the phone go.
fn let_go(
    holder: &Holder,
    serial: &str,
    device: (u32, u32),
    run: &dyn Fn(&str, &[&str]) -> Option<String>,
) -> bool {
    match holder {
        Holder::Mounted => run("gio", &["mount", "-l"])
            .and_then(|listed| mount_of(&listed, serial, device))
            .is_some_and(|address| run("gio", &["mount", "-u", &address]).is_some()),
        Holder::Service(name) => {
            let quit = format!("kquitapp{}", &name[name.len() - 1..]);
            run(&quit, &[name]).is_some()
        }
        Holder::Program(_) => false,
    }
}

/// The phone `found` is held: the user is asked whether the desktop is to let it go. `Held` when it is
/// told of as any fault is.
pub fn free(host: Host, found: &Found, stopped: &dyn Fn() -> bool) -> Result<(), Fault> {
    if !cfg!(target_os = "linux") || found.serial.is_empty() {
        return Err(Fault::Held);
    }
    let device = device_of(Path::new("/sys/bus/usb/devices"), &found.serial);
    let device = device.ok_or(Fault::Held)?;
    let file = format!("/dev/bus/usb/{:03}/{:03}", device.0, device.1);
    let holder = holder_of(Path::new("/proc"), Path::new(&file)).ok_or(Fault::Held)?;
    if let Holder::Program(name) = holder {
        return Err(Fault::HeldBy(name));
    }
    let lines = [
        msg!(
            OnDesktop,
            "The desktop has opened this phone: {0}. Only one program at a time can use it."
        )
        .fill(&[&found.name]),
        msg!(TakeIt, "Close it there and open it here?").to_string(),
    ];
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let message = Message::new(crate::title(), &lines).buttons(&[
        msg!(OpenHere, "&Open here").text(),
        msg!(Cancel, "&Cancel").text(),
    ]);
    if host.show(&message) != Some(0) {
        return Err(Fault::Cancelled);
    }
    let runs = |program: &str, arguments: &[&str]| run(program, arguments, stopped);
    match let_go(&holder, &found.serial, device, &runs) {
        true => Ok(()),
        false => Err(Fault::Held),
    }
}

#[cfg(test)]
#[path = "holder_tests.rs"]
mod tests;
