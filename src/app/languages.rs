//! Options > Languages (ADR-0033; FAR's `config.cpp` `MENU_OPTIONS_LANGUAGES`, `language.cpp`
//! `SelectLanguage`): the interface's menu, then the help's, each line `Name │ Description` of a
//! language file found, the language chosen under the cursor. The interface's change shows at once;
//! Esc in a menu leaves its language as it was, Esc in the first skips the second (FAR's).

use super::App;
use super::dialog::{Dialog, ListAction};
use crate::lang::{self, Language, msg};

impl App {
    pub(super) fn choose_languages(&mut self) {
        let current = lang::chosen().main;
        self.language_menu(lang::interface_languages(), &current, false);
    }

    fn language_menu(&mut self, languages: Vec<Language>, current: &str, help: bool) {
        let width = (languages.iter())
            .map(|language| language.name.chars().count())
            .max()
            .unwrap_or(0);
        let items = (languages.iter())
            .map(|language| format!("{:width$} │ {}", language.name, language.description))
            .collect();
        let cursor = (languages.iter())
            .position(|language| language.name == current)
            .unwrap_or(0);
        let names = languages
            .into_iter()
            .map(|language| language.name)
            .collect();
        let (title, action) = if help {
            (
                msg!(HelpLangTitle, "Help language"),
                ListAction::HelpLanguage(names),
            )
        } else {
            (
                msg!(LangTitle, "Main language"),
                ListAction::Language(names),
            )
        };
        self.show_dialog(Dialog::List {
            title: title.to_string(),
            items,
            cursor,
            top: Default::default(),
            action,
        });
    }

    /// The interface's menu chose `names[index]`: its texts read and shown (only when it changed, as
    /// FAR loads it), then the help's menu; a file that cannot be read is told and the menus end.
    pub(super) fn finish_language(&mut self, names: &[String], index: usize) {
        if let Some(name) = names.get(index)
            && *name != lang::chosen().main
        {
            if let Err(error) = lang::choose_main(name) {
                self.show_dialog(Dialog::error(&msg!(Error, "Error"), vec![error]));
                return;
            }
            // The plugins read their texts again (FAR's `ReloadLanguage`).
            self.plugins.host.language_changed(name);
        }
        let current = lang::chosen().help;
        self.language_menu(help_languages(), &current, true);
    }

    pub(super) fn finish_help_language(&mut self, names: &[String], index: usize) {
        if let Some(name) = names.get(index) {
            lang::choose_help(name);
        }
    }
}

/// The help's languages: its files beside the program (FAR's `*.hlf`, ADR-0034), English when
/// there are none.
fn help_languages() -> Vec<Language> {
    let found: Vec<Language> = crate::help::languages(&lang::program_folder())
        .into_iter()
        .map(|language| Language {
            name: language.name,
            description: language.description,
            file: Some(language.file),
        })
        .collect();
    if found.is_empty() {
        return vec![Language {
            name: lang::ENGLISH.to_string(),
            description: lang::ENGLISH.to_string(),
            file: None,
        }];
    }
    found
}

#[cfg(test)]
mod tests {
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    use super::super::command::Command;
    use super::*;
    use crate::app::Overlay;
    use crate::settings::Settings;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    /// The program's folder with a Russian file, the languages started English.
    fn with_russian(temp: &tempfile::TempDir) {
        let program = temp.path().join("program");
        std::fs::create_dir_all(&program).unwrap();
        std::fs::write(
            program.join("NovaRus.lng"),
            ".Language=Russian,Russian (Русский)\nLangTitle=\"Основной язык\"\nHelpLangTitle=\"Язык помощи\"\n",
        )
        .unwrap();
        // The help's own files (ADR-0034): its menu lists them.
        for (file, language) in [
            ("NovaEng.hlf", "English,English"),
            ("NovaRus.hlf", "Russian,Russian (Русский)"),
        ] {
            let text = format!(".Language={language}\n@Contents\n x\n");
            std::fs::write(program.join(file), text).unwrap();
        }
        let place = lang::Place {
            program,
            settings: temp.path().join("settings"),
        };
        lang::start("English", "English", place, "en");
    }

    fn list(app: &App) -> (String, Vec<String>, usize) {
        let Some(Overlay::Dialog(Dialog::List {
            title,
            items,
            cursor,
            ..
        })) = &app.overlay
        else {
            panic!("no list");
        };
        (title.clone(), items.clone(), *cursor)
    }

    #[test]
    fn the_interfaces_menu_then_the_helps_and_the_change_shows_at_once() {
        let temp = tempfile::tempdir().unwrap();
        with_russian(&temp);
        let mut app = App::new(temp.path(), 100, 40, &Settings::default());

        app.execute(Command::Languages);
        let (title, items, cursor) = list(&app);
        assert_eq!(title, "Main language");
        assert_eq!(items, ["English │ English", "Russian │ Russian (Русский)"]);
        assert_eq!(cursor, 0, "the language chosen");
        app.handle_key(key(KeyCode::Down));
        app.handle_key(key(KeyCode::Enter));
        let (title, _, cursor) = list(&app);
        assert_eq!(
            title, "Язык помощи",
            "the help's, in the language just chosen"
        );
        assert_eq!(cursor, 0);
        app.handle_key(key(KeyCode::Down));
        app.handle_key(key(KeyCode::Enter));
        assert!(app.overlay.is_none());
        let saved = app.to_settings().language;
        assert_eq!(
            (saved.main.as_str(), saved.help.as_str()),
            ("Russian", "Russian")
        );
    }

    #[test]
    fn esc_in_the_first_menu_keeps_both_languages_and_skips_the_second() {
        let temp = tempfile::tempdir().unwrap();
        with_russian(&temp);
        let mut app = App::new(temp.path(), 100, 40, &Settings::default());

        app.execute(Command::Languages);
        app.handle_key(key(KeyCode::Down));
        app.handle_key(key(KeyCode::Esc));
        assert!(app.overlay.is_none());
        assert_eq!(lang::chosen().main, "English");

        app.execute(Command::Languages);
        app.handle_key(key(KeyCode::Enter));
        app.handle_key(key(KeyCode::Down));
        app.handle_key(key(KeyCode::Esc));
        let saved = app.to_settings().language;
        assert_eq!(
            (saved.main.as_str(), saved.help.as_str()),
            ("English", "English")
        );
    }
}
