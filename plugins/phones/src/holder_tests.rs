use std::cell::RefCell;

use super::*;

const LISTED: &str = "Drive(0): KINGSTON
  Type: GProxyDrive (GProxyVolumeMonitorUDisks2)
Volume(0): Pixel 6
  Type: GProxyVolume (GProxyVolumeMonitorMTP)
  Mount(0): Pixel 6 -> mtp://Google_Pixel_6_18311FDF6007S7/
    Type: GProxyShadowMount (GProxyVolumeMonitorMTP)
Mount(1): mtp -> mtp://%5Busb%3A001,005%5D/
Mount(2): share -> smb://server/share/
";

#[test]
fn a_mount_is_found_by_the_serial_number_or_the_place() {
    let of = |serial: &str, device| mount_of(LISTED, serial, device);
    let pixel = "mtp://Google_Pixel_6_18311FDF6007S7/";
    assert_eq!(of("18311FDF6007S7", (3, 4)).as_deref(), Some(pixel));
    let place = "mtp://%5Busb%3A001,005%5D/";
    assert_eq!(of("R58M", (1, 5)).as_deref(), Some(place));
    // Two phones, neither known to be ours.
    assert_eq!(of("R58M", (1, 6)), None);
    let one = "Mount(0): x -> file:///media/a -> b\nMount(1): Galaxy -> mtp://SAMSUNG/\n";
    let only = mount_of(one, "R58M", (1, 6));
    assert_eq!(only.as_deref(), Some("mtp://SAMSUNG/"));
    assert_eq!(mount_of("", "R58M", (1, 6)), None);
}

#[test]
fn the_phones_usb_device_is_found_by_its_serial_number() {
    let sys = tempfile::tempdir().unwrap();
    let device = |folder: &str, files: &[(&str, &str)]| {
        let folder = sys.path().join(folder);
        std::fs::create_dir(&folder).unwrap();
        for (name, text) in files {
            std::fs::write(folder.join(name), text).unwrap();
        }
    };
    device("usb1", &[("busnum", "1\n"), ("devnum", "1\n")]);
    device(
        "1-2",
        &[("serial", "R58M\n"), ("busnum", "1\n"), ("devnum", "12\n")],
    );
    device("1-3", &[("serial", "half\n"), ("busnum", "1\n")]);
    assert_eq!(device_of(sys.path(), "R58M"), Some((1, 12)));
    assert_eq!(device_of(sys.path(), "half"), None);
    assert_eq!(device_of(sys.path(), "none"), None);
    assert_eq!(device_of(&sys.path().join("none"), "R58M"), None);
}

/// Our own open file of a test's is found under this process' number in a played `/proc`.
#[cfg(unix)]
#[test]
fn the_holder_is_who_has_the_devices_file_open() {
    let proc = tempfile::tempdir().unwrap();
    let process = |id: &str, name: &str, file: &str| {
        let files = proc.path().join(id).join("fd");
        std::fs::create_dir_all(&files).unwrap();
        std::fs::write(proc.path().join(id).join("comm"), format!("{name}\n")).unwrap();
        std::os::unix::fs::symlink("/dev/null", files.join("0")).unwrap();
        std::os::unix::fs::symlink(file, files.join("7")).unwrap();
    };
    let phone = "/dev/bus/usb/001/012";
    process("10", "adb", phone);
    process("11", "gvfsd-mtp", phone);
    process("12", "kiod6", "/dev/bus/usb/001/013");
    process("13", "digikam", "/dev/bus/usb/001/014");
    process(
        &std::process::id().to_string(),
        "ours",
        "/dev/bus/usb/001/015",
    );
    let of = |file: &str| holder_of(proc.path(), Path::new(file));
    assert_eq!(of(phone), Some(Holder::Mounted), "before the others");
    let service = Holder::Service("kiod6".to_string());
    assert_eq!(of("/dev/bus/usb/001/013"), Some(service));
    let program = Holder::Program("digikam".to_string());
    assert_eq!(of("/dev/bus/usb/001/014"), Some(program));
    assert_eq!(of("/dev/bus/usb/001/015"), None, "not ourselves");
}

#[test]
fn each_desktop_lets_a_phone_go_by_its_own_means() {
    let ran = RefCell::new(Vec::new());
    let run = |program: &str, arguments: &[&str]| {
        (ran.borrow_mut()).push(format!("{program} {}", arguments.join(" ")));
        Some(LISTED.to_string())
    };
    let free = |holder, serial: &str| let_go(&holder, serial, (1, 6), &run);
    assert!(free(Holder::Mounted, "18311FDF6007S7"));
    assert!(!free(Holder::Mounted, "another"));
    assert!(free(Holder::Service("kiod5".to_string()), "R58M"));
    assert!(!free(Holder::Program("adb".to_string()), "R58M"));
    let expected = [
        "gio mount -l",
        "gio mount -u mtp://Google_Pixel_6_18311FDF6007S7/",
        "gio mount -l",
        "kquitapp5 kiod5",
    ];
    assert_eq!(*ran.borrow(), expected);
    let none = |_: &str, _: &[&str]| None;
    assert!(!let_go(&Holder::Mounted, "R58M", (1, 6), &none));
}

#[test]
fn a_program_is_run_to_its_end_or_to_esc() {
    let (shell, flag) = match cfg!(windows) {
        true => ("cmd", "/c"),
        false => ("sh", "-c"),
    };
    let never = || false;
    let said = run(shell, &[flag, "echo phone"], &never).unwrap();
    assert_eq!(said.trim(), "phone");
    assert_eq!(run(shell, &[flag, "exit 3"], &never), None);
    assert_eq!(run("no-such-program-of-nc", &[], &never), None);
    let since = std::time::Instant::now();
    let long = match cfg!(windows) {
        true => "ping -n 20 127.0.0.1 > nul",
        false => "sleep 20",
    };
    assert_eq!(run(shell, &[flag, long], &|| true), None);
    assert!(since.elapsed() < Duration::from_secs(10));
}
