//! A pseudo console (ConPTY) with its emulated screen: output is read on a thread and fed to a VT
//! parser; the console's cursor-position requests are answered. Shared by the user screen and the
//! guest shell. Neither way holds the screen's thread (review of the Linux implementation B5, B8): the
//! output waits in a bounded queue (a flood stops its command until it is taken, as a terminal does)
//! and is taken for a slice of time per tick; the keys go to the console on a thread of their own (a
//! big paste into a command that reads nothing waits there).

use std::ffi::OsStr;
use std::io::{self, Read, Write};
use std::num::NonZeroU16;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use portable_pty::{CommandBuilder, MasterPty, PtySize, SlavePty, native_pty_system};

const SCROLLBACK_LINES: usize = 1000;
/// ConPTY asks for the cursor position (DSR) at start-up and waits for the answer.
const CURSOR_POSITION_REQUEST: &[u8] = b"\x1b[6n";
/// The output's chunks (8 KiB each) that may wait to be taken: past them the reader waits.
const WAITING_CHUNKS: usize = 64;
/// How long one tick takes output: the rest waits for the next, the keys are read meanwhile.
const TAKE_BUDGET: Duration = Duration::from_millis(30);

pub(super) struct Pty {
    master: Box<dyn MasterPty + Send>,
    /// To the thread that writes the keys.
    writer: mpsc::Sender<Vec<u8>>,
    parser: vt100::Parser,
    output: Receiver<Vec<u8>>,
    last_output: Instant,
    closed: bool,
}

impl Pty {
    /// Opens a pseudo console; processes are started on the returned slave.
    pub(super) fn open(rows: u16, cols: u16) -> io::Result<(Self, Box<dyn SlavePty + Send>)> {
        let size = pty_size(rows, cols);
        let pair = native_pty_system().openpty(size).map_err(to_io)?;
        let reader = pair.master.try_clone_reader().map_err(to_io)?;
        let writer = spawn_writer(pair.master.take_writer().map_err(to_io)?);
        let pty = Self {
            master: pair.master,
            writer,
            parser: vt100::Parser::new(non_zero(size.rows), non_zero(size.cols), SCROLLBACK_LINES),
            output: spawn_reader(reader),
            last_output: Instant::now(),
            closed: false,
        };
        Ok((pty, pair.slave))
    }

    pub(super) fn screen(&self) -> &vt100::Screen {
        self.parser.screen()
    }

    /// Feeds pending output into the screen, for [`TAKE_BUDGET`] at most. Returns true if anything
    /// arrived.
    pub(super) fn pump(&mut self) -> io::Result<bool> {
        let started = Instant::now();
        let mut received = false;
        while started.elapsed() < TAKE_BUDGET {
            match self.output.try_recv() {
                Ok(chunk) => {
                    received = true;
                    self.receive(&chunk)?;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.closed = true;
                    break;
                }
            }
        }
        Ok(received)
    }

    /// Waits up to `timeout` for output and feeds it. Returns false when none arrived.
    #[cfg(test)]
    pub(super) fn pump_waiting(&mut self, timeout: Duration) -> io::Result<bool> {
        match self.output.recv_timeout(timeout) {
            Ok(chunk) => {
                self.receive(&chunk)?;
                Ok(true)
            }
            Err(mpsc::RecvTimeoutError::Timeout) => Ok(false),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                self.closed = true;
                Ok(false)
            }
        }
    }

    /// The output that came, not yet on the screen (the back shell looks for its marks in it first).
    pub(super) fn take_output(&mut self) -> Vec<u8> {
        let started = Instant::now();
        let mut taken = Vec::new();
        while started.elapsed() < TAKE_BUDGET {
            match self.output.try_recv() {
                Ok(chunk) => taken.extend_from_slice(&chunk),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.closed = true;
                    break;
                }
            }
        }
        if !taken.is_empty() {
            self.last_output = Instant::now();
        }
        taken
    }

    /// Waits up to `timeout` for output, then takes all that came.
    #[cfg(test)]
    pub(super) fn take_output_waiting(&mut self, timeout: Duration) -> Vec<u8> {
        let mut taken = match self.output.recv_timeout(timeout) {
            Ok(chunk) => chunk,
            Err(mpsc::RecvTimeoutError::Timeout) => Vec::new(),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                self.closed = true;
                Vec::new()
            }
        };
        taken.extend(self.take_output());
        taken
    }

    /// `bytes` onto the screen as if they came from the console (the program's own lines too).
    pub(super) fn show(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.receive(bytes)
    }

    /// The screen's cursor is not at the start of a line.
    pub(super) fn mid_line(&self) -> bool {
        self.parser.screen().cursor_position().1 > 0
    }

    fn receive(&mut self, chunk: &[u8]) -> io::Result<()> {
        self.parser.process(chunk);
        self.last_output = Instant::now();
        if contains(chunk, CURSOR_POSITION_REQUEST) {
            let (row, col) = self.parser.screen().cursor_position();
            let answer = format!("\x1b[{};{}R", u32::from(row) + 1, u32::from(col) + 1);
            self.send(answer.as_bytes())?;
        }
        Ok(())
    }

    /// `bytes` to the console, in order, written on the keys' thread.
    pub(super) fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.writer
            .send(bytes.to_vec())
            .map_err(|_| io::Error::from(io::ErrorKind::BrokenPipe))
    }

    pub(super) fn resize(&mut self, rows: u16, cols: u16) -> io::Result<()> {
        let size = pty_size(rows, cols);
        self.parser
            .set_size(non_zero(size.rows), non_zero(size.cols));
        self.master.resize(size).map_err(to_io)
    }

    /// Whether output arrived after `instant`.
    pub(super) fn output_since(&self, instant: Instant) -> bool {
        self.last_output > instant
    }

    pub(super) fn quiet_for(&self, duration: Duration) -> bool {
        self.last_output.elapsed() >= duration
    }

    /// True once the console's output ended (its last process is gone and the slave is closed).
    pub(super) fn is_closed(&self) -> bool {
        self.closed
    }
}

/// The keys' thread: what is sent is written in order; it ends when the console takes no more or the
/// pseudo console is dropped.
fn spawn_writer(mut writer: Box<dyn Write + Send>) -> mpsc::Sender<Vec<u8>> {
    let (sender, receiver) = mpsc::channel::<Vec<u8>>();
    // Without a thread the receiver goes with the closure: a send fails as a broken pipe.
    let _ = thread::Builder::new()
        .name("console input".to_string())
        .spawn(move || {
            while let Ok(bytes) = receiver.recv() {
                if writer
                    .write_all(&bytes)
                    .and_then(|()| writer.flush())
                    .is_err()
                {
                    break;
                }
            }
        });
    sender
}

fn spawn_reader(mut reader: Box<dyn Read + Send>) -> Receiver<Vec<u8>> {
    let (sender, receiver) = mpsc::sync_channel(WAITING_CHUNKS);
    // Without a thread the sender goes with the closure: the output reads as ended (review R24).
    let _ = thread::Builder::new()
        .name("console output".to_string())
        .spawn(move || {
            let mut buffer = [0u8; 8192];
            loop {
                match reader.read(&mut buffer) {
                    Ok(0) | Err(_) => break,
                    Ok(count) => {
                        if sender.send(buffer[..count].to_vec()).is_err() {
                            break;
                        }
                    }
                }
            }
        });
    receiver
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

fn pty_size(rows: u16, cols: u16) -> PtySize {
    PtySize {
        rows: rows.max(1),
        cols: cols.max(1),
        pixel_width: 0,
        pixel_height: 0,
    }
}

fn non_zero(value: u16) -> NonZeroU16 {
    NonZeroU16::new(value).unwrap_or(NonZeroU16::MIN)
}

/// A command for `program` with exactly this process's environment, as `std::process::Command` gives.
/// portable-pty's `CommandBuilder::new` lays the variables stored in the registry over it, which would
/// lose a `PATH` or variables the program was started with (a developer prompt, a venv).
pub(super) fn command(program: impl AsRef<OsStr>) -> CommandBuilder {
    let mut command = CommandBuilder::new(program);
    command.env_clear();
    for (name, value) in std::env::vars_os() {
        command.env(name, value);
    }
    command
}

pub(super) fn to_io(error: impl std::fmt::Display) -> io::Error {
    io::Error::other(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Review of the Linux implementation B5: a command that floods its output (`yes`) never holds a
    /// tick past its slice of time, and B8: keys sent to a command that reads none never wait.
    #[cfg(unix)]
    #[test]
    fn a_flood_of_output_or_keys_never_holds_the_caller() {
        let (mut pty, slave) = Pty::open(24, 80).unwrap();
        let mut child = slave.spawn_command(command("yes")).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while !pty.pump().unwrap() {
            assert!(Instant::now() < deadline, "no output");
        }
        for _ in 0..5 {
            let started = Instant::now();
            pty.pump().unwrap();
            assert!(started.elapsed() < TAKE_BUDGET + Duration::from_millis(200));
        }
        // `yes` reads nothing: a megabyte of keys would fill the console's input.
        let started = Instant::now();
        pty.send(&vec![b'x'; 1 << 20]).unwrap();
        assert!(started.elapsed() < Duration::from_millis(500));
        child.kill().unwrap();
    }

    #[test]
    fn detects_cursor_position_request() {
        assert!(contains(b"ab\x1b[6ncd", CURSOR_POSITION_REQUEST));
        assert!(!contains(b"\x1b[6", CURSOR_POSITION_REQUEST));
    }

    #[test]
    fn commands_get_this_process_environment_not_the_registry_one() {
        let built = command("cmd.exe");
        // cargo puts its own folders into the test's PATH; the registry's PATH has none of them.
        assert_eq!(built.get_env("PATH"), std::env::var_os("PATH").as_deref());
        assert_eq!(
            built.get_env("CARGO_PKG_NAME"),
            Some(OsStr::new("nova-commander"))
        );
        assert_eq!(
            built.iter_full_env_as_str().count(),
            std::env::vars().count()
        );
    }
}
