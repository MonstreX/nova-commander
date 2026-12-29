//! The signals of background tasks outside the screen (ADR-0010 §5, FAR's `copy_progress` and
//! `taskbar`): `{45%} Copying` in the console title, the progress on the taskbar button (`OSC 9;4`,
//! Windows Terminal and ConEmu; other consoles ignore it), and a flash of the button when a task ends
//! while the window is elsewhere. The title the console had is put back when no task runs and when the
//! program ends. Also the console's cursor, sized as FAR sizes it (`SetConsoleCursorInfo`, not a VT
//! shape): FAR's while the panels and their lines have it, the one the console had while a command
//! fills the console and when the program ends (FAR's `InitialCursorInfo`).

use std::io::{self, Write};

use ratatui::crossterm::cursor::SetCursorStyle;
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::SetTitle;

use crate::app::{App, MainView, TaskTitle};
use crate::platform;
use crate::platform::user_console;

/// The program's name after the window's or the task's title, as FAR puts `- Far`.
const PROGRAM: &str = "Nova Commander";

pub struct Signals {
    /// The console's title before the first task; `None` when it could not be read.
    original: Option<String>,
    /// What the `title` command asked for: shown while no task runs, gone with the program.
    user: Option<String>,
    /// The screen's own title shown (`App::screen_title`), over the `title` command's.
    screen: Option<String>,
    /// The panels' title (`App::panels_title`), under the `title` command's.
    panels: Option<String>,
    shown: Option<TaskTitle>,
    /// FAR's cursor is shown (`None`: nothing set yet).
    far_cursor: Option<bool>,
}

impl Signals {
    pub fn new() -> Self {
        let original = platform::process::console_title();
        // A title that cannot be read is kept on the terminal's own stack (review E15).
        if original.is_none() {
            platform::process::remember_title();
        }
        Self {
            original,
            user: None,
            screen: None,
            panels: None,
            shown: None,
            far_cursor: None,
        }
    }

    /// Called once per loop of the event loop: changes the title and the taskbar progress when they
    /// change; flashes the taskbar button for a task that ended while the console was not in front.
    pub fn update(&mut self, app: &mut App, focused: bool) -> io::Result<()> {
        self.update_cursor(far_cursor(app.layout.main_view));
        if app.take_task_ended() && !focused {
            platform::process::flash_console_window();
        }
        let user = app.take_user_title();
        let screen = app.screen_title();
        let panels = app.panels_title();
        let base_changed = user.is_some() || screen != self.screen || panels != self.panels;
        if let Some(title) = user {
            // FAR: an empty title is none.
            self.user = (!title.is_empty()).then_some(title);
        }
        self.screen = screen;
        self.panels = panels;
        let wanted = app.task_title();
        if wanted == self.shown {
            if base_changed && self.shown.is_none() {
                self.show_base()?;
            }
            return Ok(());
        }
        match &wanted {
            Some(title) => {
                set_title(&title_text(title))?;
                let (state, percent) = taskbar_state(title);
                progress(state, percent)?;
            }
            None => {
                self.show_base()?;
                progress(0, 0)?;
            }
        }
        self.shown = wanted;
        Ok(())
    }

    /// The title while no task runs: the screen's, the `title` command's, the panels' (FAR's
    /// `{folder} - Far`), or the console's own.
    fn show_base(&self) -> io::Result<()> {
        let named = |title: &String| format!("{title} - {PROGRAM}");
        let screen = self.screen.as_ref().map(named);
        let panels = self.panels.as_ref().map(named);
        match screen
            .as_ref()
            .or(self.user.as_ref())
            .or(panels.as_ref())
            .or(self.original.as_ref())
        {
            Some(title) => set_title(title),
            None => Ok(()),
        }
    }

    /// FAR's `console_session::activate`: a command gets the console's own cursor
    /// (`SetInitialCursorType`), the panels FAR's. A size the console does not take changes nothing
    /// else: it is tried again on the next loop.
    fn update_cursor(&mut self, far: bool) {
        if self.far_cursor == Some(far) {
            return;
        }
        let set = if far {
            set_far_cursor_size()
        } else {
            restore_cursor_size()
        };
        if set.is_ok() {
            self.far_cursor = Some(far);
        }
    }

    /// The title the console had when the program started.
    pub fn original_title(&self) -> Option<String> {
        self.original.clone()
    }

    /// The console's own title back and no progress on the taskbar button.
    pub fn restore(&self) -> io::Result<()> {
        if self.original.is_none() {
            platform::process::put_back_title();
        }
        let base = self.user.is_some() || self.screen.is_some() || self.panels.is_some();
        if self.shown.is_none() && !base {
            return Ok(());
        }
        if let Some(original) = &self.original {
            set_title(original)?;
        }
        progress(0, 0)
    }
}

/// Whether the console shows FAR's cursor: while the panels and their lines have it, not while a
/// command or a command brought back from the background fills the console.
fn far_cursor(view: MainView) -> bool {
    view == MainView::Panels
}

/// FAR's `CursorSize1`: the cursor 15% of the cell high, a line under the character, as its insert
/// mode has it in a window.
const FAR_CURSOR_SIZE: u32 = 15;

/// The height the console's cursor had when the program started (FAR's `InitialCursorInfo`).
static INITIAL_CURSOR_SIZE: std::sync::OnceLock<Option<u32>> = std::sync::OnceLock::new();

/// Takes the size the console's cursor has now as the one to put back: called first, before the
/// screen is switched (FAR's `InitConsole`).
pub fn remember_cursor_size() -> Option<u32> {
    *INITIAL_CURSOR_SIZE.get_or_init(platform::process::console_cursor_size)
}

fn set_far_cursor_size() -> io::Result<()> {
    remember_cursor_size();
    platform::process::set_console_cursor_size(FAR_CURSOR_SIZE)
}

/// The cursor the console had back.
pub fn restore_cursor_size() -> io::Result<()> {
    match remember_cursor_size() {
        Some(size) => platform::process::set_console_cursor_size(size),
        None => Ok(()),
    }
}

/// After a panic: the title the console had, no progress on the taskbar button. Nothing here may fail.
pub fn restore_after_panic(original: Option<&str>) {
    if let Some(title) = original {
        set_title(title).ok();
    }
    restore_cursor_size().ok();
    progress(0, 0).ok();
}

fn set_title(title: &str) -> io::Result<()> {
    if user_console::takes_sequences() {
        return execute!(io::stdout(), SetTitle(title));
    }
    platform::process::set_console_title(title);
    Ok(())
}

/// The console's cursor as the app wants it: FAR's big one for the editor's overtype (its
/// `CursorSize3`), else the user's own shape.
pub fn show_block_cursor(block: bool) -> io::Result<()> {
    if !user_console::takes_sequences() {
        let size = if block { 99 } else { FAR_CURSOR_SIZE };
        return platform::process::set_console_cursor_size(size);
    }
    let style = match block {
        true => SetCursorStyle::SteadyBlock,
        false => SetCursorStyle::DefaultUserShape,
    };
    execute!(io::stdout(), style)
}

/// `{45%} Copying - program`; while a total is counted there is no percent to give.
fn title_text(title: &TaskTitle) -> String {
    match title.percent {
        Some(percent) => format!("{{{percent}%}} {} - {PROGRAM}", title.text),
        None => format!("{} - {PROGRAM}", title.text),
    }
}

/// State 1 normal, 3 indeterminate (FAR's `taskbar::indeterminate`), 4 paused (yellow: nothing moves).
fn taskbar_state(title: &TaskTitle) -> (u8, u64) {
    match (title.stalled, title.percent) {
        (true, percent) => (4, percent.unwrap_or(0)),
        (false, Some(percent)) => (1, percent),
        (false, None) => (3, 0),
    }
}

/// `OSC 9;4;state;percent`: the taskbar button's progress (state 0 removes it).
fn progress(state: u8, percent: u64) -> io::Result<()> {
    if !user_console::takes_sequences() {
        return Ok(());
    }
    let mut out = io::stdout();
    write!(out, "\x1b]9;4;{state};{percent}\x07")?;
    out.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fars_cursor_is_the_panels_and_a_command_gets_the_consoles() {
        assert!(far_cursor(MainView::Panels));
        for view in [MainView::CommandOutput, MainView::Detached(0)] {
            assert!(!far_cursor(view), "{view:?}");
        }
    }

    fn title(percent: Option<u64>, stalled: bool) -> TaskTitle {
        TaskTitle {
            text: "Copying".to_string(),
            percent,
            stalled,
        }
    }

    #[test]
    fn with_a_total_still_counted_there_is_no_percent_and_the_button_is_indeterminate() {
        assert_eq!(title_text(&title(None, false)), "Copying - Nova Commander");
        assert_eq!(taskbar_state(&title(None, false)), (3, 0));
        assert_eq!(taskbar_state(&title(None, true)), (4, 0));
    }

    #[test]
    fn with_the_total_known_the_percent_is_shown() {
        assert_eq!(
            title_text(&title(Some(45), false)),
            "{45%} Copying - Nova Commander"
        );
        assert_eq!(taskbar_state(&title(Some(45), false)), (1, 45));
        assert_eq!(taskbar_state(&title(Some(45), true)), (4, 45));
    }
}
