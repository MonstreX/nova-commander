//! The table's window in the program (API 17, ADR-0038): LookDBF's dialog (`ShowDBF`, `DiProc`) as a
//! plugin's window, its small windows through the program's messages, menus and input lines, a memo
//! in the program's viewer or editor.

use std::io::Write;
use std::path::Path;

use nc_plugin_sdk::{
    ButtonSet, Frame, Host, Menu, MenuItem, Message, MouseEvent, Reply, Window, msg,
};

use crate::config::Config;
use crate::info::{self, NoSum};
use crate::keys::{Act, Ask};
use crate::look::{Coding, Look, chars_of};
use crate::memo::{self, Memo};
use crate::screen::COLORS;
use crate::{exporting, finding, forms, setup};

/// The table's window.
pub struct TableWindow {
    pub look: Look,
    memo: Option<Memo>,
}

/// LookDBF's error (`ShowError`): its title "Error!", the text, OK.
pub fn error(host: &Host, text: &str) {
    let title = msg!(Error, "Error!").text();
    let shown = Message::new(title, &[text])
        .warning()
        .button_set(ButtonSet::Ok);
    let _ = host.show(&shown);
}

impl TableWindow {
    pub fn new(look: Look) -> Self {
        Self { look, memo: None }
    }

    /// The table's text in the coding shown: its 256 characters from the program.
    fn decode(&mut self, host: &Host) {
        let bytes: Vec<u8> = (0..=255).collect();
        let text = host.decode(self.look.coding.page(), &bytes);
        self.look.chars = chars_of(text.as_deref());
    }

    fn act(&mut self, host: &Host, act: Act) -> Reply {
        let mut reply = match act {
            Act::Nothing => Reply::default(),
            Act::Draw => Reply::draw(),
            Act::Close => self.close(),
            Act::Ask(ask) => self.ask(host, ask),
        };
        // Enter's line shows the cursor; none otherwise.
        if reply.draw {
            reply.cursor = Some(self.look.cursor());
        }
        reply
    }

    fn ask(&mut self, host: &Host, ask: Ask) -> Reply {
        match ask {
            Ask::Info => self.info(host),
            Ask::Sum => self.sum(host),
            Ask::Memo { edit } => self.memo(host, edit),
            Ask::Copy => {
                if let Some(value) = self.look.current_value() {
                    host.set_clipboard(value.trim());
                }
                Reply::default()
            }
            Ask::GoTo => self.go_to(host),
            Ask::Rename => self.rename(host),
            Ask::ShowColumn => self.show_column(host),
            Ask::Coding => {
                self.look.coding.dos = !self.look.coding.dos;
                self.decode(host);
                Reply::draw()
            }
            Ask::Store => {
                let act = forms::store(host, &mut self.look);
                self.act(host, act)
            }
            Ask::Record => forms::record(host, &mut self.look),
            Ask::Header => forms::header(host, &mut self.look),
            Ask::Pack => forms::pack(host, &mut self.look),
            Ask::Search => finding::sample(host, &mut self.look),
            Ask::Conditions => finding::conditions(host, &mut self.look),
            Ask::Next => finding::next(host, &mut self.look),
            Ask::Replace => finding::replace(host, &mut self.look),
            Ask::Export => exporting::export(host, &mut self.look),
            Ask::Import => exporting::import(host, &mut self.look),
            Ask::Problem(problem) => {
                forms::problem(host, problem);
                Reply::draw()
            }
            Ask::Key => Reply::default(),
            _ => self.settings(host, ask),
        }
    }

    /// Esc, F10: the template written first when it saves itself.
    fn close(&mut self) -> Reply {
        if self.look.autosave {
            let _ = self.look.save_template();
        }
        Reply::close()
    }

    /// F1, Alt+F1, Shift+F8 and the templates' keys.
    fn settings(&mut self, host: &Host, ask: Ask) -> Reply {
        match ask {
            Ask::Help => {
                host.show_help("Functions");
                return Reply::draw();
            }
            Ask::Configure => {
                let Some(config) = setup::configure(host) else {
                    return Reply::default();
                };
                self.look.apply(&config, true);
                self.memo = None;
            }
            Ask::Table => {
                let Some(page) = setup::table(host, self.look.coding.table) else {
                    return Reply::default();
                };
                self.look.coding = Coding {
                    dos: false,
                    table: (page != 0).then_some(page),
                };
            }
            Ask::SaveTemplate => {
                self.save_template(host);
                return Reply::draw();
            }
            Ask::Release { delete } => {
                if delete {
                    self.look.delete_template();
                }
                self.look.release();
            }
            Ask::SaveAndClose => {
                if !self.look.autosave {
                    let _ = self.look.save_template();
                }
                return self.close();
            }
            _ => return Reply::default(),
        }
        self.decode(host);
        Reply::draw()
    }

    /// Shift+F6: the template written, told.
    fn save_template(&self, host: &Host) {
        if self.look.save_template().is_err() {
            error(
                host,
                msg!(BadTemplate, "Cannot write template file!").text(),
            );
            return;
        }
        let text = msg!(Template, "Template successfully saved!").text();
        let told = Message::new(msg!(Title, "DBF tables").text(), &[text]);
        let _ = host.show(&told.button_set(ButtonSet::Ok));
    }

    /// F2: the structure; Enter on a field makes its column current (LookDBF's `GoField`).
    pub fn info(&mut self, host: &Host) -> Reply {
        let look = &self.look;
        let title = if look.table.count == 0 {
            msg!(Empty, "Empty file!").text()
        } else {
            msg!(FileInfo, "File Information").text()
        };
        let mut items: Vec<MenuItem> = (info::info_lines(look).iter())
            .map(|line| MenuItem::new(line).disabled(true))
            .collect();
        items.push(MenuItem::separator());
        let head = msg!(FieldHead, "Name         Length   Data type").text();
        items.push(MenuItem::new(head).disabled(true));
        let first = items.len();
        let fields = info::field_lines(look);
        items.extend(fields.iter().map(|line| MenuItem::new(line)));
        // An empty table that may be changed: LookDBF's button adding a blank record to show.
        let add = look.table.count == 0 && !look.options.look_only;
        if add {
            items.push(MenuItem::separator());
            items.push(MenuItem::new(msg!(FieldEmpty, "Add empty record").text()));
        }
        let menu = Menu::new(title, items).selected(first).show_ampersand();
        let chosen = host.menu(&menu).and_then(|chosen| chosen.item);
        match chosen.and_then(|item| item.checked_sub(first)) {
            Some(field) if add && field == fields.len() + 1 => self.add_blank(host),
            Some(field) if self.look.columns.go_to_field(field) => Reply::draw(),
            _ => Reply::default(),
        }
    }

    /// A blank record appended to an empty table, then shown.
    fn add_blank(&mut self, host: &Host) -> Reply {
        let blank = self.look.table.blank_record();
        match self.look.table.append(&blank) {
            Ok(count) => {
                self.look.records.grow(count);
                Reply::draw()
            }
            Err(_) => {
                forms::problem(host, crate::keys::Problem::Write);
                Reply::default()
            }
        }
    }

    /// F6: the marked records' sums.
    fn sum(&mut self, host: &Host) -> Reply {
        match info::sum_lines(&mut self.look) {
            Ok(lines) => {
                let items = lines.iter().map(|line| MenuItem::new(line)).collect();
                let title = msg!(Sum, "Sums of numeric fields").text();
                let _ = host.menu(&Menu::new(title, items).wrap().show_ampersand());
            }
            Err(NoSum::NoMarks) => error(host, msg!(NoSelect, "No selected records!").text()),
            Err(NoSum::NoNumbers) => {
                error(host, msg!(NoNumeric, "No visible numeric fields!").text());
            }
        }
        Reply::default()
    }

    /// Alt+F8: a record by its number, `+N` / `-N` from the current one.
    fn go_to(&mut self, host: &Host) -> Reply {
        let prompt = msg!(GoTo, "Go to line").text();
        let Some(text) = host.input("", prompt, "") else {
            return Reply::default();
        };
        let current = self.look.current_record().unwrap_or(1);
        match info::go_to_target(&text, current, self.look.table.count) {
            Some(number) if self.look.records.go_to(number) => Reply::draw(),
            _ => Reply::default(),
        }
    }

    /// Shift+Enter: the column's own name.
    fn rename(&mut self, host: &Host) -> Reply {
        let Some(column) = self.look.columns.current() else {
            return Reply::default();
        };
        let name = self.look.text(&column.name);
        let title = msg!(ColName, "Field Header").text();
        let Some(name) = host.input(title, "", &name) else {
            return Reply::default();
        };
        let page = self.look.coding.page();
        let bytes = host
            .encode(page, &name)
            .unwrap_or_else(|| name.into_bytes());
        self.look.columns.rename(bytes);
        Reply::draw()
    }

    /// Shift+Ins with several columns hidden: which one comes back.
    fn show_column(&mut self, host: &Host) -> Reply {
        let names = info::hidden_names(&self.look);
        let items = names.iter().map(|name| MenuItem::new(name)).collect();
        let title = msg!(ColIns, "Show field").text();
        let chosen = host.menu(&Menu::new(title, items).wrap().show_ampersand());
        let Some(item) = chosen.and_then(|chosen| chosen.item) else {
            return Reply::default();
        };
        let which = self.look.columns.hidden.len().saturating_sub(item + 1);
        if self.look.columns.show(which) {
            Reply::draw()
        } else {
            Reply::default()
        }
    }

    /// F3 / F4 on a memo field: the memo in a temporary file in the program's viewer or editor
    /// (LookDBF's `ShowMemo`). As LookDBF's, F4's changes are not written back to the memo file; a
    /// saved change is told so instead of lost without a word (review M7).
    fn memo(&mut self, host: &Host, edit: bool) -> Reply {
        let Some(number) = self.look.current_record() else {
            return Reply::default();
        };
        let Some(record) = self.look.record(number) else {
            return Reply::default();
        };
        let Some(field) = self.look.current_field() else {
            return Reply::default();
        };
        let block = memo::block_of(crate::value::bytes(field, &record));
        if block == 0 {
            return Reply::default();
        }
        let Some(memo) = self.open_memo(host) else {
            return Reply::default();
        };
        let Ok(text) = memo.read(block) else {
            error(
                host,
                msg!(NoMemBlock, "Cannot find Memo-block in Memo-file!").text(),
            );
            return Reply::default();
        };
        let name = self
            .look
            .columns
            .current()
            .map_or(String::new(), |c| self.look.text(&c.name));
        let title = info::memo_title(&name, number, block);
        let Ok((path, mut file)) = nc_plugin_sdk::system::temp_file("memo", ".txt") else {
            return Reply::default();
        };
        if file.write_all(&text).is_ok() {
            drop(file);
            let page = Some(self.look.coding.number());
            if edit {
                if host.edit_file(&path, Some(&title), page) == Some(true) {
                    let text = msg!(
                        MemoNotSaved,
                        "The memo was edited in a copy: the table keeps its own."
                    );
                    let told = Message::new(msg!(Title, "DBF tables").text(), &[text.text()]);
                    let _ = host.show(&told.button_set(ButtonSet::Ok));
                }
            } else {
                let _ = host.view_file(&path, Some(&title), page);
            }
        }
        let _ = std::fs::remove_file(&path);
        Reply::draw()
    }

    fn open_memo(&mut self, host: &Host) -> Option<&mut Memo> {
        if self.memo.is_none() {
            let table = &self.look.table;
            let opened = memo::kind_of(table.header.kind).and_then(|kind| {
                let path = memo::memo_path(&table.path, kind, &self.look.config.memo);
                Memo::open(&path, kind).ok()
            });
            if opened.is_none() {
                error(host, msg!(NoMemFile, "Could not open Memo-file!").text());
            }
            self.memo = opened;
        }
        self.memo.as_mut()
    }
}

impl Window for TableWindow {
    fn init(&mut self, host: &Host, width: u16, height: u16) -> Reply {
        host.colors(&COLORS);
        self.decode(host);
        self.look.resize(usize::from(width), usize::from(height));
        Reply::draw()
    }

    fn draw(&mut self, _host: &Host, frame: &mut Frame<'_>) {
        self.look.draw(frame);
    }

    fn key(&mut self, host: &Host, key: &str, ch: Option<char>) -> Reply {
        let act = self.look.key_typed(key, ch);
        self.act(host, act)
    }

    fn mouse(&mut self, host: &Host, mouse: &MouseEvent) -> Reply {
        let act = self.look.mouse(mouse);
        self.act(host, act)
    }

    fn resize(&mut self, _host: &Host, width: u16, height: u16) -> Reply {
        self.look.resize(usize::from(width), usize::from(height));
        Reply::draw()
    }
}

/// The table at `path` shown in its window until it closes (LookDBF's `ShowDBF`); an empty one: F2's
/// structure only.
pub fn show(host: &Host, path: &Path, options: crate::look::Options) {
    let mut look = match Look::open(path, options, (80, 25)) {
        Ok(look) => look,
        Err(err) if err.kind() == std::io::ErrorKind::InvalidData => {
            error(host, msg!(BadFile, "File is damaged or non-DBF!").text());
            return;
        }
        Err(_) => {
            error(host, msg!(NoOpen, "Cannot open file!").text());
            return;
        }
    };
    look.apply(&Config::load(&|key| host.setting(key)), false);
    look.entry = look.flags();
    look.load_template();
    let mut window = TableWindow::new(look);
    if window.look.table.count == 0 {
        window.decode(host);
        let _ = window.info(host);
        if window.look.table.count == 0 {
            return;
        }
    }
    let title = path
        .file_name()
        .map_or_else(|| path.to_string_lossy(), |name| name.to_string_lossy())
        .into_owned();
    if let Err(err) = host.open_window(&title, None, &mut window) {
        error(host, &err.message);
    }
}
