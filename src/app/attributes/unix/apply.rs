//! far2l's dialog's buttons: "Set" makes what the dialog says into the attribute task's request; the
//! owner's and the permissions' Original, the times' Original / Current / Blank and a link's button keep
//! it open (far2l's `DIF_BTNNOCLOSE`).

use super::layout::{
    self, BLANK, CURRENT, GROUP, INFO, INFO_BUTTON, MODE_ORIGINAL, ORIGINAL, OWNER, OWNER_ORIGINAL,
    SET, SUBFOLDERS,
};
use super::rules::{self, list_text, remember};
use super::{APPEND, IMMUTABLE, INFO_TITLES, MODE_BITS, Names, UnixSession};
use crate::app::App;
use crate::app::dialog::{ConfirmAction, Dialog, FormAction};
use crate::app::drive::actions::MenuPlace;
use crate::app::form::{Control, Form};
use crate::jobs::attributes::{Request, TimeEdit, UnixRequest};
use crate::lang::msg;
use crate::platform::files;
use crate::platform::files::AsText as _;

impl App {
    pub(in crate::app::attributes) fn show_unix_attributes(
        &mut self,
        mut form: Form,
        mut session: UnixSession,
    ) {
        rules::marks(&mut form, &session);
        remember(&form, &mut session);
        self.show_dialog(Dialog::Form {
            form,
            action: FormAction::UnixAttributes(Box::new(session)),
        });
    }

    /// A button of the dialog (`None`: Esc).
    pub(in crate::app) fn finish_unix_attributes(
        &mut self,
        mut session: UnixSession,
        form: &Form,
        button: Option<usize>,
    ) {
        let mut form = form.clone();
        // far2l keeps "Show Uid / Gid" in its settings (`Opt.OwnerGroupShowId`), whatever the button.
        self.prefs.owner_group_show_id = session.show_id;
        match button {
            Some(SET) => {
                let request = request(&session, &form);
                self.set_unix_attributes(request, session.link, session.from_menu);
            }
            Some(OWNER_ORIGINAL) => {
                rules::owner_original(&mut form, &mut session);
                self.show_unix_attributes(form, session);
            }
            Some(MODE_ORIGINAL) => {
                rules::mode_original(&mut form, &mut session);
                self.show_unix_attributes(form, session);
            }
            Some(button @ (ORIGINAL | CURRENT | BLANK)) => {
                rules::set_times(&mut form, &mut session, button);
                self.show_unix_attributes(form, session);
            }
            Some(INFO_BUTTON) => self.next_info(form, session),
            _ => {
                if let Some(place) = session.from_menu {
                    self.back_to_drive_menu(place);
                }
            }
        }
    }
}

impl App {
    /// far2l's look before a link is changed: a new target that does not exist (by the link's folder)
    /// is asked about first. Looked at off the screen's thread.
    pub(super) fn set_unix_attributes(
        &mut self,
        request: Request,
        old: Option<String>,
        menu: Option<MenuPlace>,
    ) {
        let (Some(target), [link]) = (request.link_target.clone(), request.items.as_slice()) else {
            return self.start_attributes(request, menu);
        };
        let link = link.clone();
        self.wait_for(Vec::new(), move || {
            let folder = link.parent().unwrap_or(&link);
            let exists = folder.join(files::os_path(&target)).exists();
            Box::new(move |app: &mut App| {
                if exists {
                    return app.start_attributes(request, menu);
                }
                let name = link.text().into_owned();
                let old = old.unwrap_or_default();
                app.show_dialog(Dialog::Confirm {
                    title: msg!(Error, "Error").to_string(),
                    lines: vec![
                        msg!(AttrForSymlink, "For symlink '{0}'").fill(&[&name]),
                        msg!(AttrNoNewTarget, "new target '{0}' does not exist").fill(&[&target]),
                        msg!(AttrCurrentTarget, "(current target '{0}')").fill(&[&old]),
                        String::new(),
                        msg!(
                            TrSkipOrChangeSymlinkTarget,
                            "Skip or change symlink target anyway?"
                        )
                        .to_string(),
                    ],
                    buttons: vec![msg!(Skip, "Skip").text(), msg!(TrChange, "Change").text()],
                    focused: 0,
                    danger: true,
                    action: ConfirmAction::LinkTargetMissing(Box::new(request), menu),
                });
            })
        });
    }

    /// The answer to far2l's question: Change sets all, anything else all but the link's target.
    pub(in crate::app) fn answer_link_target(
        &mut self,
        mut request: Request,
        menu: Option<MenuPlace>,
        change: bool,
    ) {
        if !change {
            request.link_target = None;
        }
        self.start_attributes(request, menu);
    }

    /// A link's button: what the turn shows is looked up off the screen's thread (review of the Linux
    /// implementation B10: `canonicalize` and `file` waited on a dead share there), then shown.
    fn next_info(&mut self, form: Form, session: UnixSession) {
        let Some(target) = session.targets.first().map(|target| target.path.clone()) else {
            return self.show_unix_attributes(form, session);
        };
        let turn = session.info_turn;
        self.wait_for(Vec::new(), move || {
            let real = (turn < 2)
                .then(|| std::fs::canonicalize(&target).ok())
                .flatten();
            let looked = match turn {
                0 => real.map(|path| path.text().into_owned()),
                1 => real.and_then(|path| files::file_description(&path)),
                _ => None,
            };
            Box::new(move |app: &mut App| {
                let (mut form, mut session) = (form, session);
                show_info(&mut form, &mut session, looked);
                app.show_unix_attributes(form, session);
            })
        });
    }
}

/// A link's button: its target (to edit), the object it leads to (`looked`), that object's kind
/// (`looked`), round again (far2l's `SymLinkInfoCycle`).
pub(super) fn show_info(form: &mut Form, session: &mut UnixSession, looked: Option<String>) {
    if session.info_turn == 0 {
        session.symlink = form.edit_text(INFO).to_string();
    }
    let (text, read_only) = match session.info_turn {
        0 | 1 => (looked.unwrap_or_default(), true),
        _ => (session.symlink.clone(), false),
    };
    if let Some(Control::Button { label, .. }) = form.control_mut(INFO_BUTTON) {
        *label = INFO_TITLES[session.info_turn].to_string();
    }
    session.info_turn = (session.info_turn + 1) % 3;
    form.set_edit_text(INFO, &text);
    if let Some(item) = form.items.get_mut(INFO) {
        item.read_only = read_only;
    }
    form.focus_item(INFO_BUTTON);
}

/// The owner or group to give (far2l's `ApplyFileOwnerGroupIfChanged`): the list's name when it is not
/// the start's, or with "Process subfolders" any name chosen (everything inside takes it); blank and
/// "(multiple values)" leave it.
fn given(form: &Form, index: usize, names: &Names, session: &UnixSession) -> String {
    let shown = list_text(form, index, names, session.show_id);
    let Some(name) = Names::name_of(shown) else {
        return String::new();
    };
    let start = &names.lines(session.show_id)[names.start(session.show_id)];
    if session.subfolders || shown != start {
        name.to_string()
    } else {
        String::new()
    }
}

/// A time line to set, or none (far2l sets only the lines given a time: `OAccessTime`...).
fn time_edit(form: &Form, session: &UnixSession, row: usize) -> TimeEdit {
    if !session.touched_times[row] {
        return TimeEdit::default();
    }
    TimeEdit {
        date: form.masked_text(layout::date(row)),
        time: super::ticks_field(&form.masked_text(layout::time(row))),
        as_shown: false,
    }
}

/// What "Set" changes (far2l's `SA_BUTTON_SET`): the bits checked set and those unchecked cleared,
/// `[?]` left; the lists' names; the access and modification lines given a time; a link's new target.
pub fn request(session: &UnixSession, form: &Form) -> Request {
    let state = |at: usize| form.tristate(layout::BOX_ITEMS[at]);
    let mut unix = UnixRequest {
        group: given(form, GROUP, &session.group, session),
        ..UnixRequest::default()
    };
    for (at, bit) in MODE_BITS.iter().enumerate() {
        match state(at) {
            Some(true) => unix.set_mode |= bit,
            Some(false) => unix.clear_mode |= bit,
            None => {}
        }
    }
    if session.flags_readable() {
        unix.immutable = state(IMMUTABLE);
        unix.append = state(APPEND);
    }
    let target = match &session.link {
        Some(_) if session.info_turn == 0 => Some(form.edit_text(INFO).to_string()),
        Some(_) => Some(session.symlink.clone()),
        None => None,
    };
    let mut times: [TimeEdit; 4] = std::array::from_fn(|_| TimeEdit::default());
    // The task's lines are FAR's: write (modification) first, access third.
    times[0] = time_edit(form, session, 1);
    times[2] = time_edit(form, session, 0);
    Request {
        items: (session.targets.iter())
            .map(|target| target.path.clone())
            .collect(),
        wanted: [None; 20],
        owner: given(form, OWNER, &session.owner, session),
        times,
        utc: false,
        format: session.format,
        subfolders: form.is_checked(SUBFOLDERS),
        link_target: target.filter(|target| Some(target) != session.link.as_ref()),
        unix: Some(unix),
    }
}
