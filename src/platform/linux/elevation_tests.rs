use std::io::{Read, Write};

use super::*;

const WAIT: Duration = Duration::from_secs(30);

#[test]
fn paths_go_as_their_bytes_and_a_nul_is_refused() {
    let path = Path::new("/tmp/мой файл\u{1}");
    assert_eq!(decode_path(&encode_path(path)).as_deref(), Some(path));
    assert_eq!(decode_path(b"/a\0b"), None);
}

#[test]
fn what_root_cures_is_told() {
    assert!(needs_rights(&io::Error::from_raw_os_error(libc::EACCES)));
    assert!(needs_rights(&io::Error::from_raw_os_error(libc::EPERM)));
    assert!(!needs_rights(&io::Error::from_raw_os_error(libc::ENOENT)));
    assert!(!can_elevate(), "never in a test");
}

#[test]
fn a_pipe_name_is_a_full_path_without_spaces_and_each_is_new() {
    let (one, two) = (new_pipe_name(), new_pipe_name());
    assert_ne!(one, two);
    assert!(Path::new(&one).is_absolute(), "{one}");
    assert!(!one.contains(' '));
}

#[test]
fn a_process_descends_from_its_parents_only() {
    let own = std::process::id();
    let parent = parent_of(own).unwrap();
    assert!(descends_from(own, own));
    assert!(descends_from(own, parent));
    assert!(!descends_from(parent, own));
    let mut child = std::process::Command::new("sleep")
        .arg("30")
        .spawn()
        .unwrap();
    assert!(descends_from(child.id(), own));
    child.kill().unwrap();
    child.wait().unwrap();
}

/// Both ends over a real socket in a folder of its own, the user's only; the folder goes with the
/// listener.
#[test]
fn the_two_ends_talk_and_the_folder_is_the_users_only() {
    use std::os::unix::fs::PermissionsExt;
    let pid = std::process::id();
    let name = format!("nc-elevation-test-{pid}-{}", new_pipe_name().len());
    let listener = PipeListener::create(&name, PipeAccess::CurrentUser).unwrap();
    let folder = folder_of(&name);
    let mode = std::fs::metadata(&folder).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
    assert!(
        PipeListener::create(&name, PipeAccess::CurrentUser).is_err(),
        "taken"
    );
    let helper = std::thread::spawn(move || {
        let mut stream = connect_pipe(&name, pid).unwrap();
        stream.write_all(b"ping").unwrap();
        let mut answer = [0u8; 4];
        stream.read_exact(&mut answer).unwrap();
        answer
    });
    let mut stream = listener.accept_while(pid, WAIT, &|| true).unwrap();
    let mut asked = [0u8; 4];
    stream.read_exact(&mut asked).unwrap();
    assert_eq!(&asked, b"ping");
    stream.write_all(b"pong").unwrap();
    assert_eq!(&helper.join().unwrap(), b"pong");
    assert!(!folder.exists(), "gone with the listener");
}

/// The real helper's socket takes only a root process; a client gone gives up the wait at once.
#[test]
fn the_helper_s_socket_wants_root_and_stops_waiting_for_a_gone_client() {
    let pid = std::process::id();
    let name = new_pipe_name();
    let listener = PipeListener::create(&name, PipeAccess::Administrators).unwrap();
    let client = std::thread::spawn(move || connect_pipe(&name, pid).map(|_| ()));
    // A wrong client is let go and the wait goes on: refused once its time is up.
    let refused = (listener.accept_while(pid, Duration::from_secs(1), &|| true)).unwrap_err();
    assert_eq!(refused.kind(), io::ErrorKind::PermissionDenied);
    let _ = client.join();
    let listener = PipeListener::create(&new_pipe_name(), PipeAccess::Administrators).unwrap();
    let started = Instant::now();
    let gone = listener.accept_while(pid, WAIT, &|| false).unwrap_err();
    assert_eq!(gone.kind(), io::ErrorKind::BrokenPipe);
    assert!(started.elapsed() < Duration::from_secs(5));
}

/// The askpass hands the prompt to the program's dialog and gets the password back; a cancel or a
/// password with a line break is no password.
#[test]
fn the_askpass_asks_the_program() {
    let asker: Arc<PasswordAsker> = Arc::new(|prompt: &str| match prompt {
        "[sudo] password for me: " => Some("secret word".to_string()),
        "broken" => Some("two\nlines".to_string()),
        _ => None,
    });
    let askpass = Askpass::start(asker).unwrap();
    // The test is its own askpass: it "descends" from itself.
    askpass.serve_for(std::process::id());
    let socket = askpass.place.socket();
    assert_eq!(
        ask_program(socket.as_os_str(), "[sudo] password for me: ").as_deref(),
        Some("secret word")
    );
    assert_eq!(ask_program(socket.as_os_str(), "other"), None);
    assert_eq!(ask_program(socket.as_os_str(), "broken"), None);
    let folder = askpass.place.folder.clone();
    drop(askpass);
    assert!(
        !folder.exists(),
        "the askpass's folder goes with it at once"
    );
    assert_eq!(run_askpass(socket.as_os_str(), "late"), 1);
}

/// While a password is being typed the wait for the helper does not run out.
#[test]
fn the_wait_for_the_helper_waits_while_the_password_is_typed() {
    let pid = std::process::id();
    let name = new_pipe_name();
    let listener = PipeListener::create(&name, PipeAccess::CurrentUser).unwrap();
    let typing = std::thread::spawn({
        let name = name.clone();
        move || {
            let open = Asking::open();
            std::thread::sleep(Duration::from_millis(1500));
            drop(open);
            connect_pipe(&name, pid).map(|_| ())
        }
    });
    // Half a second's wait, the connection after one and a half: the typing kept it waiting.
    let started = Instant::now();
    let taken = listener.accept_while(pid, Duration::from_millis(500), &|| true);
    assert!(taken.is_ok(), "{taken:?}");
    assert!(started.elapsed() >= Duration::from_millis(1400));
    typing.join().unwrap().unwrap();
}

/// Review of the Linux implementation B9: a `sudo` that does not end is not waited on for ever: its
/// drop returns after the bounded wait and a reaper takes it (a plain `sleep` stands for it here); one
/// that ended is simply waited for.
#[test]
fn a_sudo_that_does_not_end_is_left_to_a_reaper() {
    let stuck = Command::new("sleep").arg("30").spawn().unwrap();
    let pid = stuck.id();
    let process = HelperProcess {
        child: Mutex::new(Some(stuck)),
        askpass: None,
    };
    assert!(process.is_running());
    let started = Instant::now();
    drop(process);
    let waited = started.elapsed();
    assert!(waited >= SUDO_END_WAIT && waited < SUDO_END_WAIT + Duration::from_secs(2));
    let deadline = Instant::now() + Duration::from_secs(5);
    while Path::new(&format!("/proc/{pid}")).exists() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!Path::new(&format!("/proc/{pid}")).exists(), "reaped");

    let ended = Command::new("true").spawn().unwrap();
    let process = HelperProcess {
        child: Mutex::new(Some(ended)),
        askpass: None,
    };
    let started = Instant::now();
    drop(process);
    assert!(started.elapsed() < SUDO_END_WAIT);
}

/// A `sudo` of the user's first on `PATH` gets no password (review S7.6h-k): only a root-owned setuid
/// one is the system's.
#[test]
fn only_a_root_owned_setuid_sudo_is_the_systems() {
    let temp = tempfile::tempdir().unwrap();
    let own = temp.path().join("sudo");
    std::fs::write(&own, "#!/bin/sh\n").unwrap();
    assert!(!is_setuid_root(&own), "the user's own");
    assert!(!is_setuid_root(Path::new("/bin/sh")), "root's, not setuid");
    let system = Path::new("/usr/bin/sudo");
    if system.exists() {
        assert!(is_setuid_root(system));
    }
}
