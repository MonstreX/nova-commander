//! nova-commander: a console file manager in the Norton Commander tradition, the panels over the
//! console's own screen as FAR has them. Portable: settings live next to the executable.

use crate::platform::files::AsText as _;

mod app;
mod editor;
mod help;
mod jobs;
mod lang;
mod platform;
mod plugin_host;
mod settings;
mod terminal;
mod ui;
mod update;
mod vfs;

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ratatui::crossterm::event;

use app::console_input::{Input, Reader};
use app::{App, Dialog};
use settings::Settings;
use ui::main_console::{self, MainTerminal};

/// How long to wait for input before looking at the embedded terminal again.
const FRAME_INTERVAL: Duration = Duration::from_millis(30);

fn main() -> io::Result<()> {
    // The helper with the administrator's rights (ADR-0007): no UI, only its pipe.
    if std::env::args_os()
        .nth(1)
        .is_some_and(|argument| argument == vfs::local::elevated::ELEVATED_ARGUMENT)
    {
        let arguments: Vec<String> = std::env::args_os()
            .skip(2)
            .map(|argument| argument.text().into_owned())
            .collect();
        std::process::exit(vfs::local::elevated::run_helper(&arguments));
    }
    // `sudo`'s askpass for the helper (Linux, far2l's): the program that started it asks the user.
    // After the helper's check: a `sudo` that keeps the environment must not make the helper one.
    if let Some(socket) = platform::elevation::askpass_socket() {
        let prompt = std::env::args().nth(1).unwrap_or_default();
        std::process::exit(platform::elevation::run_askpass(&socket, &prompt));
    }
    // Windows: from Explorer, again in the classic console; Linux: from a desktop with no terminal,
    // again in a terminal emulator.
    if platform::process::reopen_in_plain_console() {
        return Ok(());
    }
    platform::process::use_display_pixels();
    platform::process::survive_ctrl_break();
    platform::process::catch_quit_signals();
    let start_dir = std::env::current_dir()?;
    let settings_path = settings::default_path()?;
    let loaded = settings::load(&settings_path);
    // It installs a panic hook that restores the console, so a crash never leaves the user's console
    // unusable.
    ui::signals::remember_cursor_size();
    let mut terminal = main_console::begin()?;
    let mut signals = ui::signals::Signals::new();
    let panics = settings::plugin_logs_dir(&settings_path).join("nova-commander.log");
    restore_console_on_panic(signals.original_title(), panics);
    let mouse = loaded.as_ref().map_or(true, |settings| settings.mouse);
    let result = platform::input::begin_console_input(mouse).and_then(|()| {
        run(
            &mut terminal,
            &start_dir,
            &settings_path,
            loaded,
            &mut signals,
        )
    });
    // Restoring the console matters more than switching focus reports off, so this goes on after a failure.
    // The console's own title comes back (a task may have shown its progress there). Each step is tried
    // whatever the one before did (a terminal closed under the program takes none), and the settings were
    // saved before all of them (review of the Linux implementation B3).
    if platform::process::is_console_closing() {
        vfs::local::elevated_session::end();
        jobs::tree::worker::wait_for_saves(jobs::tree::worker::LAST_SAVES);
        std::process::exit(
            result
                .and_then(|(saved, code)| saved.map(|()| code))
                .unwrap_or(1),
        );
    }
    platform::input::end_console_input();
    let title_reset = signals.restore();
    let focus_reset = match platform::user_console::takes_sequences() {
        true => ratatui::crossterm::execute!(io::stdout(), event::DisableFocusChange),
        false => Ok(()),
    };
    // The cursor's size is only its look: a console that does not take it is no failure.
    let _ = ui::signals::restore_cursor_size();
    let restored = main_console::end();
    // The helper after the console (review B6): one stuck in a call is not waited for long.
    vfs::local::elevated_session::end();
    // The trees closed with the program finish saving their files.
    jobs::tree::worker::wait_for_saves(jobs::tree::worker::LAST_SAVES);
    let (saved, exit_code) = result?;
    saved?;
    restored?;
    focus_reset?;
    title_reset?;
    // The code `exit` gave on the command line.
    if exit_code != 0 {
        std::process::exit(exit_code);
    }
    Ok(())
}

/// What the panic hook of `main_console::begin` does not put back; it still runs after this. Only for
/// the UI thread: a worker's panic is reported and the program goes on (`jobs::work`), so its text goes
/// to `log` and the console is left as it is (R7 review B1: ratatui's hook left the alternate screen
/// and raw mode for any thread's panic, and the text was printed over the screen).
fn restore_console_on_panic(original_title: Option<String>, log: PathBuf) {
    let screen = std::panic::take_hook();
    let ui_thread = std::thread::current().id();
    std::panic::set_hook(Box::new(move |info| {
        if std::thread::current().id() != ui_thread {
            log_worker_panic(&log, info);
            return;
        }
        platform::input::end_console_input();
        ui::signals::restore_after_panic(original_title.as_deref());
        screen(info);
    }));
}

/// A worker's panic appended to the program's log (nothing told when it cannot be written).
fn log_worker_panic(log: &Path, info: &std::panic::PanicHookInfo<'_>) {
    use std::io::Write;
    let thread = std::thread::current();
    let name = thread.name().unwrap_or("a worker");
    let _ = log.parent().map(std::fs::create_dir_all);
    let opened = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log);
    if let Ok(mut file) = opened {
        let _ = writeln!(file, "{name} panicked: {info}");
    }
}

/// What the program keeps beside its settings: the histories, the viewer's places, the themes, the
/// tree cache, the main user menu, the location menu's favourites.
fn open_stores(app: &mut App, settings_path: &Path) {
    app.open_history(settings::history::history_path(settings_path));
    app.positions = Some(settings::positions::positions_path(settings_path));
    app.themes.built_in = ui::theme::built_in_names();
    app.themes.dir = settings::themes_dir(settings_path);
    app.tasks.tree_cache = Some(jobs::tree::cache::TreeCache::new(settings::tree_cache_dir(
        settings_path,
    )));
    app.set_main_menu_file(settings::user_menu::main_menu_path(settings_path));
    if let Some(file) = settings::favorites_path(settings_path) {
        app.set_favorites_file(file);
    }
}

/// The interface's language before the first screen (ADR-0033): the settings', a first start's the
/// user's own; the language files beside the program, their `.custom` ones beside the settings too.
fn start_languages(settings: &Settings, settings_path: &Path) {
    let place = lang::Place {
        program: settings::program_dir().unwrap_or_default(),
        settings: (settings_path.parent())
            .map(Path::to_path_buf)
            .unwrap_or_default(),
    };
    lang::start(&settings.language.main, &settings.language.help, place);
}

/// What went wrong before the first screen, told over it: the settings file that could not be read,
/// else the settings' language that could not be (English shown, L4).
fn show_start_error(app: &mut App, load_error: Option<&io::Error>) {
    if let Some(error) = load_error {
        app.show_dialog(Dialog::error(
            lang::msg!(SettingsTitle, "Settings").text(),
            vec![
                error.to_string(),
                lang::msg!(
                    SettingsDefaultsUsed,
                    "Defaults are used; the file will not be overwritten."
                )
                .to_string(),
            ],
        ));
    } else if let Some(error) = lang::take_start_error() {
        app.show_dialog(Dialog::error(
            lang::msg!(LangTitle, "Main language").text(),
            vec![error],
        ));
    }
}

/// Runs the UI loop, then saves the settings, unless their file was broken (it is then left untouched so
/// the user's edits are not overwritten with defaults). Returns how the save went, and the exit code.
fn run(
    terminal: &mut MainTerminal,
    start_dir: &Path,
    settings_path: &Path,
    loaded: io::Result<Settings>,
    signals: &mut ui::signals::Signals,
) -> io::Result<(io::Result<()>, i32)> {
    let (settings, load_error) = match loaded {
        Ok(settings) => (settings, None),
        Err(error) => (Settings::default(), Some(error)),
    };
    let mut app = start_app(terminal.size()?, start_dir, settings_path, &settings);
    show_start_error(&mut app, load_error.as_ref());
    // The screen is drawn only when something changed: every draw re-shows the cursor, which restarts
    // the console's blink timer, so drawing on every frame made the cursor flicker.
    let mut dirty = true;
    let mut console_colors = ui::theme::console_colors::ConsoleColors::new(app.console_palette);
    let mut minute = current_minute();
    let mut focused = true;
    let mut input = Reader::default();
    let mut block_cursor = false;
    let mut painter = ui::graphics::Painter::default();
    app.plugin_windows.graphics = find_graphics();
    // A signal from outside (SIGTERM, SIGHUP) ends the loop as F10 does, without its questions.
    while !app.should_quit() && !platform::process::quit_signalled() {
        if app.is_console_wanted() && !app.is_console_given() {
            // The tick gives a command the console, its title and cursor: the pictures go first.
            painter.paint(None, terminal.backend_mut())?;
            signals.update(&mut app, focused)?;
        }
        dirty |= app.tick();
        if app.is_console_given() {
            app.wait_for_command(FRAME_INTERVAL);
            continue;
        }
        if app.take_console_written() {
            take_console_back(terminal, &mut app, &mut console_colors)?;
            dirty = true;
        }
        // A Shift+F9 held while work ran comes in the tick.
        if app.take_save_request() {
            save_setup(&mut app, settings_path, load_error.is_none());
        }
        signals.update(&mut app, focused)?;
        // An animation's next picture encoded on its thread.
        dirty |= painter.ready();
        let now = current_minute();
        if now != minute {
            // The clock in the corner.
            minute = now;
            dirty = true;
        }
        // A viewer or an editor just opened is shown once its text is coloured (FAR's way: no plain
        // frame first); the screen before it stays meanwhile.
        if dirty && !app.holds_paint() && platform::user_console::is_program_window_shown() {
            if !draw(terminal, &mut app, &mut painter)? {
                break;
            }
            // After drawing: a draw is what takes up the theme chosen or moved over.
            dirty = console_colors.update()?;
            if dirty {
                main_console::draw_anew(terminal);
            }
            cursor_shape(&mut block_cursor, app.block_cursor())?;
        }
        let taken = take_input(
            terminal,
            &mut app,
            &mut input,
            &mut focused,
            settings_path,
            &load_error,
        )?;
        dirty |= taken.dirty;
        if taken.gone {
            break;
        }
    }
    // Only the cursor's look: a terminal that is gone takes it no more.
    let _ = cursor_shape(&mut block_cursor, false);
    app.close_history();
    app.close_user_menu();
    app.close_extracted();
    let copies = app.plugin_copies();
    // Before anything that may take its time: a closed window leaves the program a few seconds.
    let saved = match load_error {
        None => settings::save(settings_path, &app.to_settings()),
        Some(_) => Ok(()),
    };
    let ended = (saved, app.exit_code());
    if platform::process::is_console_closing() {
        // Its colours are not put back either.
        std::mem::forget(console_colors);
    } else {
        // A terminal that is gone shows nothing.
        let _ = app.close_user_screen();
    }
    // The plugins end with the program's state; then the copies their panels were opened from go.
    drop(app);
    app::remove_copies_now(&copies);
    Ok(ended)
}

/// The program's state as its loop begins: the settings, the stores, the plugins.
fn start_app(
    size: ratatui::layout::Size,
    start_dir: &Path,
    settings_path: &Path,
    settings: &Settings,
) -> App {
    start_languages(settings, settings_path);
    let mut app = App::new(start_dir, size.width, size.height, settings);
    app.show_version();
    app.listen_for_sudo_passwords();
    app.listen_for_read_questions();
    open_stores(&mut app, settings_path);
    app.start_daily_update_check(&settings_path.with_file_name(update::LAST_CHECK_FILE));
    // `plugins` beside the program (ADR-0004 §7), wherever the settings are (review E1).
    if let Ok(root) = settings::program_dir() {
        // What an update left (its old files, ADR-0036) removed beside the start, off its thread.
        let program = root.clone();
        std::thread::spawn(move || update::clear_leftovers(&program));
        let enabled = |name: &str| settings::plugin_enabled(settings, name);
        app.set_plugins(plugin_host::PluginHost::load(
            &root.join("plugins"),
            &settings::plugin_logs_dir(settings_path),
            &settings.other,
            &enabled,
        ));
    }
    app
}

/// The console after a command had it: its size and colours may be others, and nothing drawn is there any
/// more. After a detach it is another console, which may draw pictures another way.
fn take_console_back(
    terminal: &mut MainTerminal,
    app: &mut App,
    colors: &mut ui::theme::console_colors::ConsoleColors,
) -> io::Result<()> {
    if colors.console_written() {
        app.plugin_windows.graphics = find_graphics();
    }
    let size = terminal.size()?;
    if app.terminal_size() != (size.height, size.width) {
        app.resize(size.width, size.height);
        fit_to_window(terminal);
    }
    main_console::draw_anew(terminal);
    Ok(())
}

/// The console's window looked at (FAR's `IsConsoleViewportSizeChanged`): a console before Windows 10
/// tells of its buffer's size only. Whether it took another size.
fn follow_window(terminal: &mut MainTerminal, app: &mut App) -> bool {
    // A console that does not answer is found gone by its input.
    let Ok(size) = terminal.size() else {
        return false;
    };
    let changed = platform::user_console::DRAWS_ON_USER_SCREEN
        && app.terminal_size() != (size.height, size.width);
    if changed {
        app.resize(size.width, size.height);
        fit_to_window(terminal);
    }
    changed
}

/// The window took another size: the program's part of the console in sight, all of it to be drawn.
fn fit_to_window(terminal: &mut MainTerminal) {
    // Refused, the next key brings the window back.
    let _ = platform::user_console::fit_to_window();
    main_console::draw_anew(terminal);
}

/// The screen drawn; false when the terminal went away under a signal from outside (the program then
/// ends as told, its settings saved: review of the Linux implementation B3).
fn draw(
    terminal: &mut MainTerminal,
    app: &mut App,
    painter: &mut ui::graphics::Painter,
) -> io::Result<bool> {
    let mut wanted = None;
    let drawn = terminal.draw(|frame| {
        ui::draw(frame, app);
        ui::console_cells(frame.buffer_mut());
        if app.console_palette && platform::user_console::takes_sequences() {
            ui::theme::console_palette().paint_exact(frame.buffer_mut());
        }
        wanted = ui::graphics::wanted(app, frame.buffer_mut());
    });
    match drawn {
        Ok(_) => {}
        Err(_) if platform::process::quit_signalled() => return Ok(false),
        Err(error) => return Err(error),
    }
    // A plugin's picture in real pixels over its cells (ADR-0038 §7); a sixel one gone takes the
    // screen drawn anew, which the painter then knows is clear.
    if painter.paint(wanted.as_ref(), terminal.backend_mut())? {
        main_console::draw_anew(terminal);
        return draw(terminal, app, painter);
    }
    Ok(true)
}

/// What the terminal draws pixels by: its environment and a cell's pixels as it reports them.
fn find_graphics() -> plugin_host::plugin_window::Graphics {
    let cell = ratatui::crossterm::terminal::window_size()
        .ok()
        .and_then(|size| {
            let cell = |pixels: u16, cells: u16| pixels.checked_div(cells).unwrap_or(0);
            let found = (cell(size.width, size.columns), cell(size.height, size.rows));
            (found.0 > 0 && found.1 > 0).then_some(found)
        });
    let shown_by = platform::process::shown_by_windows_terminal();
    let console = platform::process::console_picture_cell();
    // A terminal named by an inherited environment draws nothing on a console without sequences.
    let sequences = platform::user_console::takes_sequences();
    let var = |name: &str| std::env::var(name).ok().filter(|_| sequences);
    ui::graphics::detect(&var, cell, shown_by, console)
}

/// What the input queued did: whether the screen may have changed, whether the terminal is gone.
struct Taken {
    dirty: bool,
    gone: bool,
}

/// Everything that is queued, so fast typing never lags behind rendering; the first waited for a
/// frame at most. A terminal gone (closed, its SIGHUP on the way) ends the program, its settings saved.
fn take_input(
    terminal: &mut MainTerminal,
    app: &mut App,
    input: &mut Reader,
    focused: &mut bool,
    settings_path: &Path,
    load_error: &Option<io::Error>,
) -> io::Result<Taken> {
    let mut taken = Taken {
        dirty: follow_window(terminal, app),
        gone: false,
    };
    let mut wait = FRAME_INTERVAL;
    loop {
        let event = match input.next(wait) {
            Ok(Some(event)) => event,
            Ok(None) => return Ok(taken),
            Err(error)
                if platform::process::quit_signalled()
                    || error.kind() == io::ErrorKind::UnexpectedEof =>
            {
                taken.gone = true;
                return Ok(taken);
            }
            Err(error) => return Err(error),
        };
        wait = Duration::ZERO;
        let resized = matches!(event, Input::Resize(..));
        taken.dirty |= handle_input(app, event, focused);
        if resized {
            fit_to_window(terminal);
        }
        if app.take_save_request() {
            save_setup(app, settings_path, load_error.is_none());
        }
        if app.should_quit() {
            return Ok(taken);
        }
    }
}

/// Shift+F9: writes the settings now. A settings file that failed to load is never overwritten.
fn save_setup(app: &mut App, path: &Path, loaded_cleanly: bool) {
    match settings::save_unless_broken(path, &app.to_settings(), loaded_cleanly) {
        Ok(true) => {}
        Ok(false) => app.show_dialog(Dialog::error(
            lang::msg!(SaveSetupTitle, "Save setup").text(),
            vec![
                lang::msg!(
                    SettingsUnreadKept,
                    "The settings file could not be read; it is left untouched."
                )
                .to_string(),
            ],
        )),
        Err(error) => app.show_error(lang::msg!(SaveSetupTitle, "Save setup").text(), &error),
    }
}

/// The console's cursor as the app wants it; sent only when it changes.
fn cursor_shape(shown: &mut bool, block: bool) -> io::Result<()> {
    if *shown == block {
        return Ok(());
    }
    *shown = block;
    ui::signals::show_block_cursor(block)
}

fn current_minute() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() / 60)
}

/// Hands the input to the application; returns whether the screen may have changed.
fn handle_input(app: &mut App, input: Input, focused: &mut bool) -> bool {
    match input {
        // FAR: Esc on a console scrolled away only brings the program back into sight.
        Input::Key(key)
            if key.code == event::KeyCode::Esc
                && platform::user_console::show_program_window().unwrap_or(false) => {}
        Input::Key(key) => app.handle_key(key),
        // FAR's key bar follows Shift/Ctrl/Alt.
        Input::Held(held) => return app.set_held_modifiers(held),
        Input::Mouse(mouse) => return app.handle_mouse(mouse),
        Input::Resize(width, height) => app.resize(width, height),
        Input::Focus(now) => {
            *focused = now;
            app.focus_changed();
        }
        Input::Reported(answers) => return app.terminal_reported(answers),
    }
    true
}
