//! The Screens list's lines (F12): opened on the window in front, kept in step with the tasks, the
//! searches and the commands while it is open; Enter on a line and Del on an ended one.

use crate::app::text_cut::truncate_path;
use crate::lang::msg;
use crate::platform::files::AsText as _;

use super::{NAME_AT, ScreenEntry, command_columns, list_width, screen_line, task_label};
use crate::app::dialog::{Dialog, ListAction};
use crate::app::fileops::{report_dialog, report_lines, report_topic};
use crate::app::find::search_label;
use crate::app::{App, Overlay, Screen};
use crate::jobs::tasks::Status;

impl App {
    /// F12: the cursor on the window in front (FAR's `GetBottomWindow` selected).
    pub(in crate::app) fn show_screens(&mut self) {
        let front = match self.screen {
            Screen::Panels => ScreenEntry::Panels,
            _ => ScreenEntry::Window(self.front_window()),
        };
        let at = (self.screen_list().0.iter()).position(|entry| *entry == front);
        self.show_screens_at(at.unwrap_or(0));
    }

    /// The Screens list with the cursor on the line `cursor` (or the last one).
    pub(in crate::app) fn show_screens_at(&mut self, cursor: usize) {
        let (ids, items) = self.screen_list();
        self.show_dialog(Dialog::List {
            title: msg!(ScreensTitle, "Screens").to_string(),
            cursor: cursor.min(items.len() - 1),
            items,
            top: Default::default(),
            action: ListAction::Screens(ids),
        });
    }

    /// While the Screens list is open its lines follow the tasks, searches and commands; the cursor
    /// stays on what it stood on.
    pub(in crate::app) fn refresh_screens_list(&mut self) -> bool {
        let open = |overlay: &Option<Overlay>| {
            matches!(
                overlay,
                Some(Overlay::Dialog(Dialog::List {
                    action: ListAction::Screens(_),
                    ..
                }))
            )
        };
        if !open(&self.overlay) {
            return false;
        }
        let (now_ids, now_items) = self.screen_list();
        let Some(Overlay::Dialog(Dialog::List {
            items,
            cursor,
            action: ListAction::Screens(ids),
            ..
        })) = &mut self.overlay
        else {
            return false;
        };
        if *items == now_items && *ids == now_ids {
            return false;
        }
        let same = ids
            .get(*cursor)
            .and_then(|entry| now_ids.iter().position(|now| now == entry));
        *cursor = same.unwrap_or_else(|| (*cursor).min(now_items.len() - 1));
        (*items, *ids) = (now_items, now_ids);
        true
    }

    /// The Screens list's lines and what each stands for.
    pub(in crate::app) fn screen_list(&self) -> (Vec<ScreenEntry>, Vec<String>) {
        let width = list_width(self.layout.width);
        let mut ids = vec![ScreenEntry::Panels];
        let mut items = vec![screen_line(
            0,
            msg!(ScreensPanels, "Panels").text(),
            "",
            width,
        )];
        // FAR's `WindowMenu` line: the type, `*` when the file is modified, the name.
        for window in self.window_lines() {
            let mark = if window.modified { '*' } else { ' ' };
            // A long path loses its middle, not the file's name.
            let room = width.saturating_sub(NAME_AT + 2);
            let name = format!("{mark} {}", truncate_path(&window.name, room));
            items.push(screen_line(ids.len(), window.kind, &name, width));
            ids.push(ScreenEntry::Window(window.id));
        }
        for task in self.tasks.iter() {
            let target = task.target.text().into_owned();
            items.push(screen_line(
                ids.len(),
                &task_label(task),
                &format!("-> {target}"),
                width,
            ));
            ids.push(ScreenEntry::Task(task.id));
        }
        for (index, results) in self.background_searches().iter().enumerate() {
            let label = search_label(results);
            items.push(screen_line(ids.len(), &label, &results.subject(), width));
            ids.push(ScreenEntry::Search(index));
        }
        for (index, command) in self.terminal.detached.iter().enumerate() {
            let kind = if command.ended {
                msg!(ScrCommandEnded, "Command ended").text()
            } else {
                msg!(ScrCommand, "Command").text()
            };
            let columns = command_columns(&command.line, width.saturating_sub(NAME_AT));
            items.push(screen_line(ids.len(), kind, &columns, width));
            ids.push(ScreenEntry::Command(index));
        }
        (ids, items)
    }

    /// Enter in the Screens list.
    pub(in crate::app) fn choose_screen(&mut self, ids: &[ScreenEntry], index: usize) {
        let id = match ids.get(index).copied() {
            Some(ScreenEntry::Task(id)) => id,
            Some(entry) => return self.enter_screen(entry),
            None => return,
        };
        let Some(task) = self.tasks.get(id) else {
            return;
        };
        if task.is_active() {
            return self.enter_screen(ScreenEntry::Task(id));
        }
        let title = task_label(task);
        let mut lines = vec![task.target.text().into_owned()];
        if let Some(report) = task.report() {
            lines.extend(report_lines(report));
            lines.extend(crate::app::notice::verified_line(report));
        }
        let (failed, topic) = (task.status() == Status::Failed, report_topic(task.report()));
        let retry = task.retry_request();
        self.tasks.remove(id);
        self.show_dialog(report_dialog(&title, lines, failed, retry, topic));
    }

    /// Del in the Screens list: an ended task leaves; the list stays open.
    pub(in crate::app) fn remove_screen(&mut self, ids: &[ScreenEntry], index: usize) {
        match ids.get(index).copied() {
            Some(ScreenEntry::Task(id)) => self.tasks.remove(id),
            Some(ScreenEntry::Search(search)) => self.forget_find(search),
            Some(ScreenEntry::Command(command)) => self.forget_detached(command),
            // FAR's list closes no window.
            Some(ScreenEntry::Panels | ScreenEntry::Window(_)) | None => {}
        }
        self.show_screens_at(index);
    }
}
