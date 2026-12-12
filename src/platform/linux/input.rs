//! The terminal's input read here, as far2l's TTY backend reads it (its behaviour): the bytes of the
//! standard input (the terminal's own when that is redirected) through `platform::tty` into the
//! console's records, the window's size changes by SIGWINCH written into a pipe. Asked of the terminal
//! while the program runs: the mouse (buttons, drags, moves, SGR's coordinates), Windows Terminal's
//! win32-input-mode and the keypad's application keys; raw mode, the alternate screen and the focus
//! reports are main's (crossterm's).

use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, IsTerminal, Read, Write};
use std::os::fd::{AsFd, BorrowedFd};
use std::os::unix::net::UnixStream;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::Errno;

use crate::platform::input::{ConsoleRecord, TerminalAnswers};
use crate::platform::tty::Parser;

/// The program reads the terminal itself here.
pub const READS_CONSOLE: bool = true;

/// xterm's mouse reporting: buttons, drags, every move, SGR's coordinates (far2l's `ChangeMouse`, less
/// the highlight tracking that waits for an answer).
const MOUSE_ON: &[u8] = b"\x1b[?1000h\x1b[?1002h\x1b[?1003h\x1b[?1006h";
const MOUSE_OFF: &[u8] = b"\x1b[?1006l\x1b[?1003l\x1b[?1002l\x1b[?1000l";
/// Windows Terminal's whole key records (far2l's `?9001`), the keypad's application keys (`DECKPAM`).
const KEYS_ON: &[u8] = b"\x1b[?9001h\x1b=";
/// U12b: what the terminal draws, asked once - its primary device attributes (4: sixel; VTE's
/// GNOME Terminal and Ptyxis, Konsole, xterm as a VT340 name no variable of their own) and its cell's
/// pixels (`CSI 16 t`); the answers come with the keys, kept by the parser ([`terminal_answers`]).
const QUESTIONS: &[u8] = b"\x1b[c\x1b[16t";
const KEYS_OFF: &[u8] = b"\x1b>\x1b[?9001l";

/// The modes are asked of the terminal: [`end_console_input`] takes them back.
static BEGUN: AtomicBool = AtomicBool::new(false);
static TERMINAL: Mutex<Option<Terminal>> = Mutex::new(None);

/// Where the keys come from.
enum Input {
    Standard(io::Stdin),
    /// The standard input is not the terminal.
    Tty(File),
}

impl Input {
    fn fd(&self) -> BorrowedFd<'_> {
        match self {
            Self::Standard(stdin) => stdin.as_fd(),
            Self::Tty(file) => file.as_fd(),
        }
    }
}

/// The write end of the pipe the program's own window writes its keys and clicks into (ADR-0039).
static INJECTED: Mutex<Option<UnixStream>> = Mutex::new(None);

/// `bytes` read as if the terminal had sent them (the window over the monitor's keys and mouse, as
/// xterm's bytes); nothing while the input is not begun.
pub fn inject_terminal_bytes(bytes: &[u8]) {
    if let Ok(mut injected) = INJECTED.lock()
        && let Some(stream) = injected.as_mut()
    {
        let _ = stream.write_all(bytes);
    }
}

struct Terminal {
    input: Input,
    /// The read end of the pipe SIGWINCH writes into.
    resized: UnixStream,
    /// The read end of [`INJECTED`].
    injected: UnixStream,
    signal: signal_hook::SigId,
    parser: Parser,
    queue: VecDeque<ConsoleRecord>,
}

fn write_modes(modes: &[&[u8]]) -> io::Result<()> {
    let mut out = io::stdout().lock();
    for mode in modes {
        out.write_all(mode)?;
    }
    out.flush()
}

/// Asks the terminal for the program's modes and starts listening for the window's size.
pub fn begin_console_input(mouse: bool) -> io::Result<()> {
    let input = if io::stdin().is_terminal() {
        Input::Standard(io::stdin())
    } else {
        Input::Tty(File::open("/dev/tty")?)
    };
    let (resized, sender) = UnixStream::pair()?;
    resized.set_nonblocking(true)?;
    sender.set_nonblocking(true)?;
    let signal = signal_hook::low_level::pipe::register(signal_hook::consts::SIGWINCH, sender)?;
    let (injected, writer) = UnixStream::pair()?;
    injected.set_nonblocking(true)?;
    if let Ok(mut kept) = INJECTED.lock() {
        *kept = Some(writer);
    }
    let terminal = Terminal {
        input,
        resized,
        injected,
        signal,
        parser: Parser::new(super::double_click_time()),
        queue: VecDeque::new(),
    };
    *TERMINAL
        .lock()
        .map_err(|_| io::Error::other("the input is broken"))? = Some(terminal);
    BEGUN.store(true, Ordering::SeqCst);
    let mouse_mode: &[u8] = if mouse { MOUSE_ON } else { MOUSE_OFF };
    write_modes(&[KEYS_ON, mouse_mode, QUESTIONS])
}

/// The mouse on or off, as Options > Interface says.
pub fn set_console_mouse(mouse: bool) -> io::Result<()> {
    if !BEGUN.load(Ordering::SeqCst) {
        return Ok(());
    }
    write_modes(&[if mouse { MOUSE_ON } else { MOUSE_OFF }])
}

/// The terminal's modes back; called on every way out, the panic hook too (which may come while the
/// input is being read), so it never waits, never fails and never panics.
pub fn end_console_input() {
    if !BEGUN.swap(false, Ordering::SeqCst) {
        return;
    }
    let _ = write_modes(&[MOUSE_OFF, KEYS_OFF]);
    if let Ok(mut terminal) = TERMINAL.try_lock()
        && let Some(terminal) = terminal.take()
    {
        signal_hook::low_level::unregister(terminal.signal);
    }
}

/// What the terminal answered of itself so far (U12b), as [`read_console`] read it.
pub fn terminal_answers() -> TerminalAnswers {
    match TERMINAL.lock() {
        Ok(terminal) => terminal
            .as_ref()
            .map(|terminal| terminal.parser.answers())
            .unwrap_or_default(),
        Err(_) => TerminalAnswers::default(),
    }
}

/// The next record; `None` when none came within `wait`.
pub fn read_console(wait: Duration) -> io::Result<Option<ConsoleRecord>> {
    let mut terminal = TERMINAL
        .lock()
        .map_err(|_| io::Error::other("the input is broken"))?;
    let terminal = terminal
        .as_mut()
        .ok_or_else(|| io::Error::other("the terminal's input is not begun"))?;
    terminal.next(wait)
}

impl Terminal {
    fn next(&mut self, wait: Duration) -> io::Result<Option<ConsoleRecord>> {
        let end = Instant::now().checked_add(wait);
        loop {
            if let Some(record) = self.queue.pop_front() {
                return Ok(Some(record));
            }
            let now = Instant::now();
            self.queue.extend(self.parser.tick(now));
            if !self.queue.is_empty() {
                continue;
            }
            let until = [end, self.parser.deadline()].into_iter().flatten().min();
            let (input, resized, injected) =
                self.wait(until.map(|until| until.saturating_duration_since(now)))?;
            if resized {
                self.take_resizes();
                return Ok(Some(ConsoleRecord::Resized));
            }
            if injected {
                self.read_injected();
            }
            if input {
                self.read_input()?;
            } else if !injected && end.is_some_and(|end| Instant::now() >= end) {
                return Ok(None);
            }
        }
    }

    /// The window's bytes (ADR-0039) through the terminal's parser.
    fn read_injected(&mut self) {
        let mut buffer = [0_u8; 4096];
        while let Ok(read) = self.injected.read(&mut buffer) {
            if read == 0 {
                break;
            }
            let records = self.parser.feed(&buffer[..read], Instant::now());
            self.queue.extend(records);
        }
    }

    /// Waits up to `timeout` (`None`: as long as it takes); whether the input, the size and the
    /// window's bytes have news.
    fn wait(&self, timeout: Option<Duration>) -> io::Result<(bool, bool, bool)> {
        let timeout = timeout.map(|timeout| Timespec {
            tv_sec: i64::try_from(timeout.as_secs()).unwrap_or(i64::MAX),
            tv_nsec: i64::from(timeout.subsec_nanos()),
        });
        let input = self.input.fd();
        let mut ready = [
            PollFd::new(&input, PollFlags::IN),
            PollFd::new(&self.resized, PollFlags::IN),
            PollFd::new(&self.injected, PollFlags::IN),
        ];
        match poll(&mut ready, timeout.as_ref()) {
            Ok(_) => {}
            Err(Errno::INTR) => return Ok((false, false, false)),
            Err(error) => return Err(error.into()),
        }
        // A terminal gone shows as a hang-up: the read then tells it.
        Ok((
            !ready[0].revents().is_empty(),
            !ready[1].revents().is_empty(),
            !ready[2].revents().is_empty(),
        ))
    }

    fn read_input(&mut self) -> io::Result<()> {
        let mut buffer = [0_u8; 4096];
        match rustix::io::read(self.input.fd(), &mut buffer[..]) {
            Ok(0) => Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "the terminal is gone",
            )),
            Ok(read) => {
                let records = self.parser.feed(&buffer[..read], Instant::now());
                self.queue.extend(records);
                Ok(())
            }
            Err(Errno::INTR | Errno::AGAIN) => Ok(()),
            Err(error) => Err(error.into()),
        }
    }

    /// Everything the signal wrote: several size changes are one.
    fn take_resizes(&mut self) {
        let mut buffer = [0_u8; 64];
        while matches!(self.resized.read(&mut buffer), Ok(read) if read > 0) {}
    }
}
