//! The F5 / F6 target as FAR reads it (`copy.cpp`): a `\` at its end makes it a folder (made when
//! missing), and several items for a name that is not there ask "Does it specify a folder name or file
//! name?" (Folder / File / Cancel) for each destination; a mask names each item and asks nothing.

use crate::lang::msg;

use super::App;
use super::dialog::{ConfirmAction, Dialog};
use crate::jobs::transfer::{Request, TargetIs};
use crate::platform::files::exact_path;
use crate::vfs::VfsPath;

/// Where a typed target is and what it is: the null device (`nul`, `/dev/null`; not for links), a folder
/// when it ends with a separator (`newdir\`, `D:\`), else a name as found, from `base`.
pub(super) fn target_of(
    base: &VfsPath,
    typed: &str,
    link: Option<crate::platform::files::NewLink>,
) -> (VfsPath, TargetIs) {
    use crate::platform::files::{NULL_DEVICE, is_null_target};
    if link.is_none() && is_null_target(typed) {
        return (VfsPath::local(NULL_DEVICE), TargetIs::Nul);
    }
    let target = super::typed_local::resolve_typed(base, typed);
    if typed.ends_with(std::path::is_separator) {
        (target, TargetIs::Folder)
    } else {
        (target, TargetIs::AsFound)
    }
}

/// FAR's condition for its question: several items, no mask, no `\` typed, and nothing of that name on
/// the disk. Behind a provider the job finds out (only a job calls a provider).
fn needs_question(request: &Request) -> bool {
    let missing = |path: &std::path::Path| !exact_path(path).exists();
    request.sources.len() > 1
        && request.target_is == TargetIs::AsFound
        && !request.is_masked()
        && request.target.as_local().is_some_and(missing)
}

impl App {
    /// FAR's `os::env::expand` of the typed targets (`%TEMP%\x`, far2l's `$HOME/x`), but for the other
    /// panel's folder as offered (copy.cpp: a folder's name may hold a `%`).
    pub(super) fn expand_targets(&self, targets: &mut [String], plugin_text: Option<&str>) {
        let bare = |text: &str| text.trim_end_matches(std::path::is_separator).to_string();
        let passive = bare(&self.passive_panel().path.to_string());
        for target in targets {
            if bare(target) != passive && Some(target.as_str()) != plugin_text {
                *target = self.terminal.environment.expand(target);
            }
        }
    }

    /// The destinations of an F5 / F6 started once their disks were looked at off the screen's thread
    /// (a window and Esc past 300 ms, ADR-0019, R19); one that needs FAR's question asks it first.
    pub(super) fn plan_transfers(&mut self, requests: Vec<Request>) {
        self.wait_to_start(None, move || {
            if let Some(at) = requests.iter().position(needs_question) {
                return Box::new(move |app: &mut App| app.ask_folder_or_file(requests, at));
            }
            let planned = (requests.into_iter())
                .map(|request| {
                    let volumes = crate::jobs::tasks::volumes::of_transfer(&request);
                    (request, volumes)
                })
                .collect();
            Box::new(move |app: &mut App| app.start_planned_transfers(planned))
        });
        self.label_waiting(msg!(TrLookingAtTheDisks, "Looking at the disks…").text());
    }

    fn ask_folder_or_file(&mut self, requests: Vec<Request>, at: usize) {
        let target: &VfsPath = &requests[at].target;
        self.show_dialog(Dialog::Confirm {
            title: msg!(Warning, "Warning").to_string(),
            lines: vec![
                target.to_string(),
                msg!(
                    TrFolderOrFile,
                    "Does it specify a folder name or file name?"
                )
                .to_string(),
            ],
            buttons: vec![
                msg!(TrFolderButton, "Folder").text(),
                msg!(TrFileButton, "File").text(),
                msg!(Cancel, "Cancel").text(),
            ],
            focused: 0,
            danger: true,
            action: ConfirmAction::FolderOrFile(requests, at),
        });
    }

    /// The question's button: Folder makes the target and the items go into it; File writes each under
    /// the name; Cancel (and Esc) ends the operation, every destination of it.
    pub(super) fn folder_or_file(&mut self, mut requests: Vec<Request>, at: usize, button: usize) {
        requests[at].target_is = match button {
            0 => TargetIs::Folder,
            1 => TargetIs::FileName,
            _ => return,
        };
        self.plan_transfers(requests);
    }
}
