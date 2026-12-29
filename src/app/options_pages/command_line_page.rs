//! Options > "Command line settings" (U19c).

use super::super::App;
use super::{Field, check};
use crate::lang::msg;
use crate::platform::process::COMMANDS_IN_SHELL;

/// FAR's `CmdlineSettings`; the home folder of `cd ~` is a POSIX shell's own (far2l's page has none).
pub(super) fn command_line() -> Vec<Field> {
    /// FAR's width of the two lines.
    const WIDTH: u16 = 33;
    let mut fields = vec![
        check(
            msg!(ConfigCmdlineEditBlock, "Persistent &blocks").text(),
            |app| app.config.command_line.persistent_blocks,
            |app, on| {
                app.config.command_line.persistent_blocks = on;
                app.take_block_rules();
            },
        ),
        check(
            msg!(ConfigCmdlineDelRemovesBlocks, "&Del removes blocks").text(),
            |app| app.config.command_line.del_removes_blocks,
            |app, on| {
                app.config.command_line.del_removes_blocks = on;
                app.take_block_rules();
            },
        ),
        check(
            msg!(ConfigCmdlineAutoComplete, "&AutoComplete").text(),
            |app| app.config.command_line.auto_complete,
            |app, on| app.config.command_line.auto_complete = on,
        ),
        Field::CheckedText {
            label: msg!(
                ConfigCmdlineUsePromptFormat,
                "Set command line prompt &format"
            )
            .text(),
            width: WIDTH,
            get: |app| {
                let settings = &app.config.command_line;
                (settings.use_prompt_format, settings.prompt_format.clone())
            },
            set: |app, on, format| {
                app.config.command_line.use_prompt_format = on;
                app.config.command_line.prompt_format = format;
            },
        },
    ];
    if !COMMANDS_IN_SHELL {
        fields.push(Field::CheckedText {
            label: msg!(ConfigCmdlineUseHomeDir, "Use &home dir").text(),
            width: WIDTH,
            get: |app| {
                let settings = &app.config.command_line;
                (settings.use_home_folder, settings.home_folder.clone())
            },
            set: |app, on, folder| {
                app.config.command_line.use_home_folder = on;
                app.config.command_line.home_folder = folder;
            },
        });
    }
    fields
}

impl App {
    fn take_block_rules(&mut self) {
        let rules = crate::app::block_rules(&self.config.command_line);
        self.command_line.set_rules(rules);
    }
}
