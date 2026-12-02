//! far2l's task list (Ctrl+W on Linux, `plist.cpp`'s `ShowProcessList`; the behaviour, not the code):
//! every process as `time │ PID │ user │ name │ CPU │ RSS`, read again each second (Ctrl+R turns that
//! off and on) with each one's processor load since the reading before; sorted by t/T time, n/N name,
//! i/I PID, c/C CPU, m/M RSS; Del asks and sends `SIGTERM` (a second at most waited for the end),
//! Shift+Del `SIGKILL`; Enter takes the active panel to the process's `/proc/PID`. The cursor starts on
//! the last line and stays there (End), on the first (Home) or on its process (any other key); a key
//! typed puts the next reading off a second. Over far2l: a failed kill is told (far2l's
//! `CannotKillProcess`, unused there). Not taken: far2l's Ctrl+Alt+F filter (the program's menus have
//! none yet).

use crate::lang::{Msg, msg};
use std::collections::HashMap;
use std::time::{Duration, Instant};

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::app::dialog::{ConfirmAction, Dialog};
use crate::app::plugins::MenuOutcome;
use crate::app::{App, Overlay, PluginMenu};
use crate::platform::process::{self as os, EndSignal, ProcessFacts};
use crate::plugin_host::windows::{MenuLine, MenuRequest};

/// far2l's `AUTOREFRESH_MSEC`.
const REFRESH: Duration = Duration::from_secs(1);
/// far2l's `CPU_LOAD_PLACEHOLDER`: a process's load before it has been read twice.
const NO_LOAD: &str = "  ??.?%";
/// far2l's `ProcessListBottom` but its filter.
const BOTTOM: Msg = msg!(
    ScrProcessKeys,
    "Ctrl+R, Kill: [Shift+]Del Sort: t/T time, n/N name, i/I PID, c/C CPU, m/M RSS"
);
const KILL_TITLE: Msg = msg!(KillProcessTitle, "Kill task");
/// far2l's wait for the end after `SIGTERM`: a hundred looks 10 ms apart.
const END_LOOKS: u32 = 100;
const END_LOOK: Duration = Duration::from_millis(10);
/// far2l's sort keys; each capital sorts the other way.
const SORT_KEYS: &str = "tTnNiIcCmM";

/// Where the cursor goes when the list is read again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Keep {
    /// On its process (or its line, the process gone).
    Chosen,
    Top,
    Bottom,
}

/// A process shown and its load since the reading before (none at the first).
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub facts: ProcessFacts,
    pub load: Option<f64>,
}

/// The list between its readings.
#[derive(Debug)]
pub struct ProcessList {
    rows: Vec<Row>,
    sort: char,
    auto: bool,
    keep: Keep,
    /// Each process's processor time at the last reading.
    before: HashMap<u32, u64>,
    read_at: Option<Instant>,
    /// When it is read again; none with Ctrl+R's autorefresh off.
    due: Option<Instant>,
}

impl Default for ProcessList {
    /// far2l's start: by time, the oldest first, read each second, the cursor on the last line.
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            sort: 'T',
            auto: true,
            keep: Keep::Bottom,
            before: HashMap::new(),
            read_at: None,
            due: None,
        }
    }
}

/// The list kept while its question stands in front, and its cursor's process and line.
#[derive(Debug)]
pub struct Kept {
    list: Box<ProcessList>,
    chosen: Option<(u32, usize)>,
}

/// far2l's `FormatWallTime`: `hh:mm.ss` below 99 hours, else days as `dNNN.NNN` in eight characters.
pub fn wall_time(seconds: u64) -> String {
    let hours = seconds / 3600;
    if hours < 99 {
        return format!("{hours:02}:{:02}.{:02}", seconds / 60 % 60, seconds % 60);
    }
    let days = f64::from(u32::try_from(seconds).unwrap_or(u32::MAX)) / 86_400.0;
    match hours / 24 {
        10_000.. => format!("d{days:07.0}"),
        1000.. => format!("d{days:07.2}"),
        100.. => format!("d{days:07.3}"),
        _ => format!("d{days:07.4}"),
    }
}

/// far2l's load column: seven characters, more digits for a smaller load.
pub fn load_text(load: Option<f64>) -> String {
    let Some(load) = load else {
        return NO_LOAD.to_string();
    };
    let text = if load <= 9.0 {
        format!("{load:.2}%")
    } else if load <= 99.0 {
        format!("{load:.1}%")
    } else {
        format!("{:.0}%", load.trunc())
    };
    let width = NO_LOAD.len();
    format!("{text:>width$.width$}")
}

/// far2l's line of a process: its age, number, user, name, load and resident memory in MiB.
pub fn line(row: &Row) -> String {
    let facts = &row.facts;
    format!(
        "{} │ {:>8} │ {:<12.12} │ {:<16.16} │ {} │ {:>8} Mb",
        wall_time(facts.age_s),
        facts.pid,
        facts.user,
        facts.name,
        load_text(row.load),
        facts.rss_kb / 1024
    )
}

/// far2l's title: the columns, whether it reads itself again, the sort key.
pub fn title(auto: bool, sort: char) -> String {
    let auto = if auto {
        msg!(ScrAutoOn, "on")
    } else {
        msg!(ScrAutoOff, "off")
    };
    msg!(
        ScrTaskListTitle,
        "Task list (Time, PID, User, Name, CPU, RSS), AutoRefresh: {0}, Sort: {1}"
    )
    .fill(&[&auto, &sort])
}

/// far2l's orders: T the oldest first, n the names backwards, i the numbers up, C and M the biggest
/// first; the other letter of each the other way.
pub fn sort_rows(rows: &mut [Row], key: char) {
    let load = |row: &Row| row.load.unwrap_or(-1.0);
    match key {
        'T' => rows.sort_by_key(|row| std::cmp::Reverse(row.facts.age_s)),
        't' => rows.sort_by_key(|row| row.facts.age_s),
        'n' => rows.sort_by(|a, b| b.facts.name.cmp(&a.facts.name)),
        'N' => rows.sort_by(|a, b| a.facts.name.cmp(&b.facts.name)),
        'i' => rows.sort_by_key(|row| row.facts.pid),
        'I' => rows.sort_by_key(|row| std::cmp::Reverse(row.facts.pid)),
        'C' => rows.sort_by(|a, b| load(b).total_cmp(&load(a))),
        'c' => rows.sort_by(|a, b| load(a).total_cmp(&load(b))),
        'M' => rows.sort_by_key(|row| std::cmp::Reverse(row.facts.rss_kb)),
        'm' => rows.sort_by_key(|row| row.facts.rss_kb),
        _ => {}
    }
}

/// Milliseconds as a float for the load (a second's are far below `u32`'s end).
fn millis(value: u64) -> f64 {
    f64::from(u32::try_from(value).unwrap_or(u32::MAX))
}

impl ProcessList {
    /// The processes read anew, each one's load since the reading before, in the list's order.
    fn take(&mut self, facts: Vec<ProcessFacts>, now: Instant) {
        let elapsed = self.read_at.map_or(1, |at| {
            u64::try_from(now.duration_since(at).as_millis()).unwrap_or(u64::MAX)
        });
        let elapsed = millis(elapsed.max(1));
        self.rows = (facts.into_iter())
            .map(|facts| {
                let load = (self.before.get(&facts.pid))
                    .and_then(|&cpu| facts.cpu_ms.checked_sub(cpu))
                    .map(|used| millis(used) * 100.0 / elapsed);
                Row { facts, load }
            })
            .collect();
        self.before = (self.rows.iter())
            .map(|row| (row.facts.pid, row.facts.cpu_ms))
            .collect();
        sort_rows(&mut self.rows, self.sort);
        self.read_at = Some(now);
        self.due = self.auto.then(|| now + REFRESH);
    }

    /// The cursor's line after a reading: far2l's `keep`.
    fn position(&self, chosen: Option<(u32, usize)>) -> usize {
        let last = self.rows.len().saturating_sub(1);
        match (self.keep, chosen) {
            (Keep::Top, _) => 0,
            (Keep::Chosen, Some((pid, at))) => (self.rows.iter())
                .position(|row| row.facts.pid == pid)
                .unwrap_or_else(|| at.min(last)),
            _ => last,
        }
    }

    /// The process under the cursor `selected` and its line.
    fn chosen(&self, selected: usize) -> Option<(u32, usize)> {
        (self.rows.get(selected)).map(|row| (row.facts.pid, selected))
    }
}

/// The menu of `list` with the cursor on `selected`, `rows` the screen's.
pub fn menu(list: Box<ProcessList>, selected: usize, rows: u16) -> PluginMenu {
    let request = MenuRequest {
        title: title(list.auto, list.sort),
        bottom: BOTTOM.to_string(),
        lines: (list.rows.iter())
            .map(|row| MenuLine {
                text: line(row),
                ..MenuLine::default()
            })
            .collect(),
        selected,
        wrap: true,
        show_ampersand: true,
        // far2l's `ScrY - 4`, as FAR's list.
        max_height: Some(usize::from(rows).saturating_sub(super::TASK_LIST_ROWS_LEFT)),
        ..MenuRequest::default()
    };
    let mut menu = PluginMenu::new(request);
    menu.processes = Some(list);
    menu
}

impl App {
    /// The list read and shown; false when the processes cannot be read (the list does not open).
    pub(in crate::app) fn show_processes(
        &mut self,
        mut list: Box<ProcessList>,
        chosen: Option<(u32, usize)>,
    ) -> bool {
        let Ok(facts) = os::processes() else {
            return false;
        };
        list.take(facts, Instant::now());
        let selected = list.position(chosen);
        self.overlay = Some(Overlay::PluginMenu(Box::new(menu(
            list,
            selected,
            self.layout.height,
        ))));
        true
    }

    /// A key in far2l's list.
    pub(in crate::app) fn process_list_key(&mut self, mut menu: Box<PluginMenu>, key: KeyEvent) {
        let Some(mut list) = menu.processes.take() else {
            return;
        };
        let chosen = list.chosen(menu.selected);
        let shift = key.modifiers == KeyModifiers::SHIFT;
        let plain = key.modifiers == KeyModifiers::NONE;
        match key.code {
            KeyCode::Char(letter) if (plain || shift) && SORT_KEYS.contains(letter) => {
                list.sort = letter;
                self.read_processes_again(list, chosen);
            }
            KeyCode::Char('r') if key.modifiers == KeyModifiers::CONTROL => {
                list.auto = !list.auto;
                if list.auto {
                    return self.read_processes_again(list, chosen);
                }
                list.due = None;
                menu.title = title(list.auto, list.sort);
                menu.processes = Some(list);
                self.overlay = Some(Overlay::PluginMenu(menu));
            }
            KeyCode::Delete if plain || shift => {
                let signal = if shift {
                    EndSignal::Kill
                } else {
                    EndSignal::Terminate
                };
                match chosen {
                    Some((pid, _)) => self.ask_end_process(list, chosen, pid, signal),
                    None => {
                        menu.processes = Some(list);
                        self.overlay = Some(Overlay::PluginMenu(menu));
                    }
                }
            }
            _ => self.move_in_processes(menu, list, key),
        }
    }

    /// Any other key: the menu's own (Home and End keep the cursor at their end, others on its
    /// process, the next reading a second off); Enter goes to the process's folder.
    fn move_in_processes(
        &mut self,
        mut menu: Box<PluginMenu>,
        mut list: Box<ProcessList>,
        key: KeyEvent,
    ) {
        list.keep = match key.code {
            KeyCode::Home => Keep::Top,
            KeyCode::End => Keep::Bottom,
            _ => Keep::Chosen,
        };
        if list.auto && !matches!(key.code, KeyCode::Home | KeyCode::End) {
            list.due = Some(Instant::now() + REFRESH);
        }
        match menu.handle_key(key) {
            MenuOutcome::Stay => {
                menu.processes = Some(list);
                self.overlay = Some(Overlay::PluginMenu(menu));
            }
            MenuOutcome::Esc => {}
            MenuOutcome::Chosen { item, .. } => {
                let pid = item
                    .and_then(|item| list.rows.get(item))
                    .map(|row| row.facts.pid);
                if let Some(folder) = pid.and_then(os::process_folder) {
                    let target = crate::vfs::VfsPath::local(folder);
                    self.enter_drive_folder(
                        self.active,
                        &target,
                        msg!(DriveChangeDirectory, "Change directory").text(),
                    );
                }
            }
        }
    }

    fn read_processes_again(&mut self, list: Box<ProcessList>, chosen: Option<(u32, usize)>) {
        if !self.show_processes(list, chosen) {
            self.overlay = None;
        }
    }

    /// far2l's question before Del or Shift+Del; the list comes back whatever the answer.
    fn ask_end_process(
        &mut self,
        list: Box<ProcessList>,
        chosen: Option<(u32, usize)>,
        pid: u32,
        signal: EndSignal,
    ) {
        self.task_list.processes = Some(Kept { list, chosen });
        let name = match signal {
            EndSignal::Terminate => "SIGTERM",
            EndSignal::Kill => "SIGKILL",
        };
        self.show_dialog(Dialog::Confirm {
            title: format!("{KILL_TITLE} ({name}, pid: {pid})"),
            lines: vec![
                msg!(
                    KillProcessWarning,
                    "You will lose any unsaved information in this program"
                )
                .to_string(),
                msg!(AskKillProcess, "Do you wish to kill selected task?").to_string(),
            ],
            buttons: vec![
                msg!(KillProcessKill, "Kill").text(),
                msg!(Cancel, "Cancel").text(),
            ],
            focused: 0,
            danger: true,
            action: ConfirmAction::EndProcess(pid, signal),
        });
    }

    /// "Kill": the signal sent; after `SIGTERM` far2l's second at most for the end. A failure is told.
    pub(in crate::app) fn end_process(&mut self, pid: u32, signal: EndSignal) {
        if let Err(error) = os::end_process(pid, signal) {
            return self.show_dialog(Dialog::error(
                KILL_TITLE.text(),
                vec![
                    msg!(CannotKillProcess, "Cannot kill the specified task").to_string(),
                    error.to_string(),
                ],
            ));
        }
        if signal == EndSignal::Terminate {
            for _ in 0..END_LOOKS {
                if !os::process_alive(pid) {
                    break;
                }
                std::thread::sleep(END_LOOK);
            }
        }
    }

    /// The list again once its question is answered; true when it came back.
    pub(in crate::app) fn resume_process_list(&mut self) -> bool {
        let Some(Kept { list, chosen }) = self.task_list.processes.take() else {
            return false;
        };
        self.show_processes(list, chosen)
    }

    /// far2l's autorefresh: the list read again once its second is up.
    pub(in crate::app) fn pump_process_list(&mut self) -> bool {
        let due = matches!(&self.overlay, Some(Overlay::PluginMenu(menu))
        if menu.processes.as_ref().is_some_and(|list| {
            list.due.is_some_and(|due| Instant::now() >= due)
        }));
        if !due {
            return false;
        }
        let Some(Overlay::PluginMenu(mut menu)) = self.overlay.take() else {
            return false;
        };
        let Some(list) = menu.processes.take() else {
            return false;
        };
        let chosen = list.chosen(menu.selected);
        self.read_processes_again(list, chosen);
        true
    }
}

#[cfg(test)]
#[path = "process_list_tests.rs"]
mod tests;
