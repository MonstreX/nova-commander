//! The choice for a source whose target name exists: the dialog's, the question when it is Ask,
//! Rename with a name, and the read-only question before writing into a read-only file.

use super::engine::{Action, Run, Stopped};
use super::{Answer, Existing, Question, sides, texts};
use crate::vfs::{Entry, VfsPath};

impl Run<'_> {
    /// The dialog's choice for an existing target, the question when it is Ask, then the read-only
    /// question when the choice writes into a read-only file.
    pub(super) fn decide(
        &mut self,
        source: &VfsPath,
        target: &VfsPath,
        read_only: bool,
    ) -> Result<Action, Stopped> {
        let mut name = None;
        let answer = match self.exists {
            Some(answer) => answer,
            None => match self.request.existing {
                Existing::Ask => {
                    let question = Question::Exists {
                        source: sides::facts(source),
                        target: sides::facts(target),
                        append: self.request.link.is_none(),
                        free: sides::free_name(target),
                    };
                    let reply = self.host.ask(question);
                    if reply.for_all {
                        self.exists = Some(reply.answer);
                    }
                    name = reply.name;
                    reply.answer
                }
                Existing::Overwrite => Answer::Overwrite,
                Existing::Skip => Answer::Skip,
                Existing::Rename => Answer::Rename,
                Existing::Append => Answer::Append,
                Existing::OnlyNewer
                    if sides::facts(target).modified < sides::facts(source).modified =>
                {
                    Answer::Overwrite
                }
                Existing::OnlyNewer => Answer::Skip,
            },
        };
        let writes = matches!(answer, Answer::Overwrite | Answer::Append);
        if writes && read_only && !self.may_write_read_only(target)? {
            return Ok(Action::Skip);
        }
        match answer {
            Answer::Overwrite => Ok(Action::Replace(target.clone())),
            Answer::Append => Ok(Action::Append(target.clone())),
            Answer::Rename => match name {
                Some(name) => self.rename_to(source, &name),
                None => Ok(Action::New(sides::free_name(target))),
            },
            Answer::Cancel => self.stop(),
            _ => Ok(Action::Skip),
        }
    }

    /// FAR's Rename with a name (its `Retry`): a free name is written, one that exists is asked about
    /// again; a folder, or the source itself, fails.
    fn rename_to(&mut self, source: &VfsPath, name: &VfsPath) -> Result<Action, Stopped> {
        match sides::stat(name) {
            Err(_) => Ok(Action::New(name.clone())),
            Ok(existing) if sides::is_real_folder(&existing) => {
                self.fail(name, &texts::FOLDER_EXISTS);
                Ok(Action::Skip)
            }
            Ok(_) if sides::is_same(source, name) => {
                self.fail_itself(source, &texts::ONTO_ITSELF);
                Ok(Action::Skip)
            }
            Ok(existing) => self.decide(source, name, existing.attributes.is_read_only()),
        }
    }

    fn may_write_read_only(&mut self, target: &VfsPath) -> Result<bool, Stopped> {
        if !self.request.ask_read_only {
            return Ok(true);
        }
        if let Some(all) = self.read_only {
            return Ok(all);
        }
        let reply = self.host.ask(Question::ReadOnly {
            target: target.clone(),
        });
        let yes = match reply.answer {
            Answer::Overwrite => true,
            Answer::Cancel => return self.stop(),
            _ => false,
        };
        if reply.for_all {
            self.read_only = Some(yes);
        }
        Ok(yes)
    }

    /// A moved file, folder or link, its copy made: whether its source may go (FAR's `DeleteAfterMove`
    /// of `ShellCopy`, the copy between disks: a read-only one is asked about; a plugin's side deletes
    /// without the question, as FAR's plugins do).
    pub(super) fn may_remove_moved(
        &mut self,
        source: &VfsPath,
        destination: &VfsPath,
        entry: &Entry,
    ) -> Result<bool, Stopped> {
        if !entry.attributes.is_read_only() || sides::disks(source, destination).is_none() {
            return Ok(true);
        }
        self.may_delete_read_only(source)
    }

    /// A moved read-only file, its copy made: whether its source may go (FAR's `DeleteAfterMove`,
    /// asked as the dialog's "Also ask on R/O files" says, which starts as Confirmations' switch).
    pub(super) fn may_delete_read_only(&mut self, source: &VfsPath) -> Result<bool, Stopped> {
        if !self.request.ask_read_only {
            return Ok(true);
        }
        if let Some(all) = self.delete_read_only {
            return Ok(all);
        }
        let reply = self.host.ask(Question::DeleteReadOnly {
            source: source.clone(),
        });
        let yes = match reply.answer {
            Answer::Overwrite => true,
            Answer::Cancel => return self.stop(),
            _ => false,
        };
        if reply.for_all {
            self.delete_read_only = Some(yes);
        }
        Ok(yes)
    }
}
