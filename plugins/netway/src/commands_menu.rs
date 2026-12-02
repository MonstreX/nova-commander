//! NetBox's commands of a connected panel (`TWinSCPPlugin::CommandsMenu`, `TWinSCPFileSystem::
//! ApplyCommand`, `ShowInformation`, `HomeDirectory`): Ctrl+G "Apply command" - the command with WinSCP's
//! patterns run on the server for the selected files (once with `!&`), directories and recursion as
//! chosen, its output shown in the viewer or put on the clipboard - and "Server and protocol information".

use nc_plugin_sdk::{Dialog, DialogItem, Message, Value, Which, msg};

use crate::NetWay;
use crate::custom_command::{self, Data};
use crate::sftp::child;
use crate::shell::quoted;

/// WinSCP's `ccApplyToDirectories`, `ccRecursive`, `ccShowResults`, `ccCopyResults` (its `ccLocal`, 0x100,
/// comes with the local command).
pub const TO_DIRECTORIES: i64 = 0x01;
pub const RECURSIVE: i64 = 0x02;
pub const SHOW_RESULTS: i64 = 0x200;
pub const COPY_RESULTS: i64 = 0x400;

const COMMAND: usize = 1;
const TO_DIRECTORIES_ITEM: usize = 10;
const RECURSIVE_ITEM: usize = 11;
const SHOW_ITEM: usize = 12;
const COPY_ITEM: usize = 13;
const OK: usize = 15;

/// NetBox's "Apply command" dialog for `command` with `params`.
pub fn apply_items(command: &str, params: i64) -> Vec<DialogItem> {
    let set = |flag: i64| params & flag != 0;
    vec![
        DialogItem::text(
            msg!(
                EnterCommandToProcessSelected,
                "Enter &command to process selected files"
            )
            .text(),
        ),
        DialogItem::edit(command)
            .history("WinscpApplyCmd", false)
            .focus(),
        DialogItem::text(
            msg!(
                PatternsExclamationMarkFileName,
                "Patterns: !! - exclamation mark; ! - file name"
            )
            .text(),
        ),
        DialogItem::text(
            msg!(
                ListOfSelectedFilesQuoted,
                "!&& - list of selected files (quoted, space-delimited)"
            )
            .text(),
        ),
        DialogItem::text(
            msg!(
                CurrentRemotePathCurrentHostname,
                "!/ - current remote path; !@ - current hostname"
            )
            .text(),
        ),
        DialogItem::text(
            msg!(
                UCurrentUsernamePCurrent,
                "!U - current username; !P - current password (if known)"
            )
            .text(),
        ),
        DialogItem::text(
            msg!(
                PromptDefaultPromptsUserFor,
                "!?prompt[\\]?default! - prompts user for parameter value"
            )
            .text(),
        ),
        DialogItem::separator(),
        DialogItem::radio(msg!(RemoteCommand, "&Remote command").text(), true).group(),
        DialogItem::radio(msg!(LocalCommand, "&Local command").text(), false)
            .same_row()
            .disabled(true),
        DialogItem::check(
            msg!(ApplyToDirectories, "&Apply to directories").text(),
            set(TO_DIRECTORIES),
        ),
        DialogItem::check(
            msg!(ExecuteRecursively, "&Execute recursively").text(),
            set(RECURSIVE),
        )
        .same_row(),
        DialogItem::check(
            msg!(ShowResultsInConsole, "&Show results in console").text(),
            set(SHOW_RESULTS),
        ),
        DialogItem::check(
            msg!(CopyResultsToClipboard, "Copy results to clip&board").text(),
            set(COPY_RESULTS),
        )
        .same_row(),
        DialogItem::separator(),
        DialogItem::button("OK").default_button(),
        DialogItem::button(msg!(Cancel, "Cancel").text()).same_row(),
    ]
}

/// The command and the params the dialog's `values` give.
pub fn applied(values: &[Value]) -> (String, i64) {
    let value = |item: usize| values.get(item).cloned().unwrap_or_default();
    let flag = |item: usize, bit: i64| if value(item).checked() { bit } else { 0 };
    let params = flag(TO_DIRECTORIES_ITEM, TO_DIRECTORIES)
        | flag(RECURSIVE_ITEM, RECURSIVE)
        | flag(SHOW_ITEM, SHOW_RESULTS)
        | flag(COPY_ITEM, COPY_RESULTS);
    (value(COMMAND).text.trim().to_string(), params)
}

/// The command lines run for `items` (names under the folder, a folder's marked): one with `!&`, else one
/// per item a command applies to (folders only with "Apply to directories").
pub fn command_lines(
    command: &str,
    data: &Data,
    items: &[(String, bool)],
    (params, answers): (i64, &[String]),
) -> Vec<String> {
    let cd = format!("cd {} && ", quoted(&data.folder));
    let applies = |(_, folder): &&(String, bool)| !folder || params & TO_DIRECTORIES != 0;
    let names: Vec<String> = items
        .iter()
        .filter(applies)
        .map(|(name, _)| name.clone())
        .collect();
    if custom_command::takes_list(command) {
        let line = custom_command::expanded(command, data, ("", &names), answers);
        return vec![cd + &line];
    }
    (names.iter())
        .map(|name| cd.clone() + &custom_command::expanded(command, data, (name, &names), answers))
        .collect()
}

impl NetWay {
    /// Ctrl+G: NetBox's "Apply command" on the panel `instance`'s selected files at `path`.
    pub(crate) fn apply_command(&mut self, instance: &str, path: &str, targets: &[String]) -> bool {
        if targets.is_empty() {
            let message = Message::new(
                msg!(ApplyCommand, "Apply command").text(),
                &[msg!(NoFilesSelected, "No files selected").text()],
            )
            .buttons(&[msg!(Ok, "&OK").text()]);
            self.host.show(&message);
            return false;
        }
        let command = self.host.setting("ApplyCommandCommand").unwrap_or_default();
        let params = self.host.int_setting("ApplyCommandParams", 0);
        let dialog = Dialog::new(
            msg!(ApplyCommand, "Apply command").text(),
            apply_items(&command, params),
        )
        .help("ApplyCommand");
        let closed = self.host.dialog(&dialog);
        if closed.button != Some(OK) {
            return false;
        }
        let (command, params) = applied(&closed.values);
        self.host.set_setting("ApplyCommandCommand", &command);
        self.host.set_int("ApplyCommandParams", params);
        let mut answers = Vec::new();
        for prompt in custom_command::prompts(&command) {
            let title = msg!(ApplyCommandParameter, "Apply command parameter");
            match self
                .host
                .input(title.text(), &prompt.prompt, &prompt.default)
            {
                Some(answer) => answers.push(answer),
                None => return false,
            }
        }
        match self.run_command(instance, path, targets, (&command, params, &answers)) {
            Ok(output) => self.show_output(&command, params, &output),
            Err(failure) => self.error(&failure),
        }
        true
    }

    /// The command run on the server; its output.
    fn run_command(
        &self,
        instance: &str,
        path: &str,
        targets: &[String],
        (command, params, answers): (&str, i64, &[String]),
    ) -> Result<String, String> {
        let remote = self
            .remotes
            .get(instance)
            .ok_or(msg!(LostConnection, "Lost connection."))?;
        let runtime = self
            .runtime
            .as_ref()
            .ok_or(msg!(LostConnection, "Lost connection."))?;
        let commands = (remote.fs.commands()).ok_or(msg!(
            CannotExecuteArbitraryCommand,
            "Cannot execute arbitrary command."
        ))?;
        let data = Data {
            folder: path.to_string(),
            host: remote.plan.host.clone(),
            user: remote.plan.user.clone(),
            password: remote.plan.password.clone(),
        };
        let fs = &remote.fs;
        let work = async {
            let items = selected(fs, path, targets, params & RECURSIVE != 0).await?;
            let mut output = String::new();
            for line in command_lines(command, &data, &items, (params, answers)) {
                let ran = commands.run(&line).await?;
                output.push_str(&ran.out);
                output.push_str(&ran.err);
                if ran.status != 0 {
                    return Err(ran.failure());
                }
            }
            Ok(output)
        };
        let host = self.host;
        (runtime.wait(work, &|| host.cancelled()))
            .map_err(|_| msg!(Cancelled, "Cancelled").to_string())?
    }

    /// "Show results in console": the output in the viewer; "Copy results to clipboard".
    fn show_output(&self, command: &str, params: i64, output: &str) {
        if params & COPY_RESULTS != 0 {
            self.host.set_clipboard(output);
        }
        if params & SHOW_RESULTS == 0 {
            return;
        }
        // A new file only its owner's (review R1v C6: a fixed name, written through a link planted
        // there); the viewer deletes it as it closes.
        let Ok((path, mut file)) = nc_plugin_sdk::system::temp_file("nc-netway", ".txt") else {
            return;
        };
        let text = format!("$ {command}\n{output}");
        let written = std::io::Write::write_all(&mut file, text.as_bytes());
        drop(file);
        if written.is_err() || !self.host.view(&path, true) {
            let _ = std::fs::remove_file(&path);
        }
    }

    /// NetBox's "Server and protocol information" of the panel `instance`.
    pub(crate) fn information(&self, instance: &str) {
        let Some(remote) = self.remotes.get(instance) else {
            return;
        };
        let yes = |can: bool| {
            if can {
                msg!(Yes2, "Yes")
            } else {
                msg!(No2, "No")
            }
        };
        let fs = &remote.fs;
        // WinSCP's `TSessionInfo` of each file system: its base protocol and what it can do.
        let (session, transfer) = match fs.protocol() {
            "SCP" => ("SSH-2", "SCP"),
            "SFTP" => ("SSH-2", "SFTP-3"),
            "FTP" => ("FTP", "FTP"),
            "WebDAV" => ("HTTP", "WebDAV"),
            other => ("HTTP", other),
        };
        let ssh = session == "SSH-2";
        let lines = [
            msg!(ServerInformation, " Server information ").to_string(),
            msg!(SessionProtocol, "Session protocol: {0}").fill(&[&session]),
            msg!(FileTransferProtocol, "File transfer protocol: {0}").fill(&[&transfer]),
            msg!(
                ServerHostKeyFingerprint,
                "Server host key fingerprint (SHA256): {0}"
            )
            .fill(&[&(remote.connection.as_ref())
                .and_then(|connection| connection.fingerprint.as_deref())
                .unwrap_or(msg!(Unknown, "Unknown").text())]),
            msg!(
                ProtocolCapabilitiesInformation,
                " Protocol capabilities/information "
            )
            .to_string(),
            msg!(CanChangePermissions, "Can change permissions: {0}")
                .fill(&[&yes(ssh || transfer == "FTP")]),
            msg!(CanChangeOwnerGroup, "Can change owner/group: {0}").fill(&[&yes(ssh)]),
            msg!(
                CanExecuteArbitraryCommand,
                "Can execute arbitrary command: {0}"
            )
            .fill(&[&yes(fs.commands().is_some())]),
            msg!(CanCreateSymlinkHardlink, "Can create symlink/hardlink: {0}").fill(&[&yes(ssh)]),
            msg!(CanDuplicateRemoteFiles, "Can duplicate remote files: {0}")
                .fill(&[&yes(fs.commands().is_some())]),
            msg!(CanCalculateChecksum, "Can calculate file checksum: {0}")
                .fill(&[&yes(!fs.sums().is_empty())]),
            msg!(
                NativeTextAsciiMode,
                "Native text (ASCII) mode transfers: {0}"
            )
            .fill(&[&yes(false)]),
            msg!(CanResumeTransfers, "Can resume transfers: {0}")
                .fill(&[&yes(fs.can(crate::fs::Capability::Resume))]),
        ];
        let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
        let message = Message::new(
            msg!(
                ServerAndProtocolInformation,
                "Server and protocol information"
            )
            .text(),
            &lines,
        )
        .left_align()
        .buttons(&[
            msg!(CopyToClipboard, "&Copy to Clipboard").text(),
            msg!(Close, "&Close").text(),
        ]);
        if self.host.show(&message) == Some(0) {
            self.host.set_clipboard(&lines.join("\r\n"));
        }
    }

    /// NetBox's "Home directory": the panel at the user's home folder.
    pub(crate) fn home_directory(&self, instance: &str) {
        let (Some(remote), Some(runtime)) = (self.remotes.get(instance), self.runtime.as_ref())
        else {
            return;
        };
        let home = runtime.wait(remote.fs.canonicalize("."), &|| false);
        match home {
            Ok(Ok(home)) => {
                remote.unfollowed_to(&home);
                let _ = self.host.set_folder(Which::Active, &home, None);
            }
            Ok(Err(error)) => self.error(&error.to_string()),
            Err(_) => {}
        }
    }
}

/// The selected items with whether each is a folder; recursively, a folder's items too (as paths under
/// the folder).
pub(crate) async fn selected(
    fs: &crate::fs::Fs,
    path: &str,
    targets: &[String],
    recursive: bool,
) -> Result<Vec<(String, bool)>, String> {
    let listed = fs.list_raw(path).await?;
    let mut items = Vec::new();
    let mut folders: Vec<String> = Vec::new();
    for name in targets {
        let folder = (listed.iter()).any(|item| &item.name == name && item.is_dir && !item.is_link);
        items.push((name.clone(), folder));
        if folder && recursive {
            folders.push(name.clone());
        }
    }
    while let Some(folder) = folders.pop() {
        for item in fs.list_raw(&child(path, &folder)).await? {
            let name = format!("{folder}/{}", item.name);
            let inner = item.is_dir && !item.is_link;
            if inner {
                folders.push(name.clone());
            }
            items.push((name, inner));
        }
    }
    Ok(items)
}

#[cfg(test)]
#[path = "commands_menu_tests.rs"]
mod tests;
