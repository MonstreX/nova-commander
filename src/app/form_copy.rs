//! A message copied whole: FAR's `Message` puts its title, lines and error text into the clipboard on
//! Ctrl+C / Ctrl+Ins; ours an error question's "Copy" button does it too, the question staying (owner
//! 2026-12-02: a reason to look up, a holder's process to find).

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::{Control, Form, FormOutcome, Item};
use crate::app::clipboard::Clipboard;
use crate::lang::msg;

impl Form {
    /// What Ctrl+C / Ctrl+Ins copies.
    pub fn copyable(mut self, text: String) -> Self {
        self.copy_text = Some(text);
        self
    }

    /// A "Copy" button after the buttons there: it copies the message and leaves the form up.
    pub fn with_copy_button(mut self) -> Self {
        let buttons = self.items.iter().filter(|item| item.is_button());
        let Some(y) = buttons.map(|item| item.y).last() else {
            return self;
        };
        let label = msg!(CopyToClipboard, "Cop&y").to_string();
        // The box widened by the button when the row would not fit (FAR's message: never narrower
        // than its buttons).
        let row: usize = (self.items.iter().filter(|item| item.is_button()))
            .map(|item| item.label_width() + 5)
            .sum::<usize>()
            + label.chars().count()
            + 5;
        self.width = self.width.max(u16::try_from(row + 10).unwrap_or(u16::MAX));
        let button = Control::Button {
            label,
            default: false,
        };
        self.items.push(Item::new(0, y, button));
        self.copy_button = Some(self.items.len() - 1);
        self
    }

    /// FAR's Ctrl+C / Ctrl+Ins (and Ctrl+Num0) over a message, or the "Copy" button pressed: the text
    /// put into the clipboard, the form staying; none for any other key or outcome.
    pub(super) fn copied(
        &self,
        key: KeyEvent,
        outcome: Option<FormOutcome>,
        clipboard: &mut dyn Clipboard,
    ) -> Option<FormOutcome> {
        let text = self.copy_text.as_deref()?;
        let pressed =
            matches!(outcome, Some(FormOutcome::Button(index)) if Some(index) == self.copy_button);
        let ctrl = key.modifiers == KeyModifiers::CONTROL;
        let copy_key = ctrl
            && matches!(
                key.code,
                KeyCode::Char('c' | 'C') | KeyCode::Insert | KeyCode::Char('0')
            );
        let editing = matches!(
            self.items.get(self.focus).map(|item| &item.control),
            Some(Control::Edit(_))
        );
        if !(pressed || (outcome.is_none() && copy_key && !editing)) {
            return None;
        }
        // A clipboard another program holds loses only this copy.
        let _ = clipboard.set_text(text);
        Some(FormOutcome::Stay)
    }
}

impl Item {
    fn is_button(&self) -> bool {
        matches!(self.control, Control::Button { .. })
    }

    fn label_width(&self) -> usize {
        match &self.control {
            Control::Button { label, .. } => label.chars().count(),
            _ => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::clipboard::Memory;
    use crate::app::delete::{Line, message_form};

    fn labels(form: &Form) -> Vec<String> {
        (form.items.iter())
            .filter_map(|item| match &item.control {
                Control::Label(text) => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    /// Owner 2026-12-02: the system's reason was cut in the middle and could not be read; as FAR's
    /// `MessageImpl` it is wrapped, every word of it shown. Ctrl+C and the "Copy" button copy the
    /// whole message and leave it up.
    #[test]
    fn an_error_is_wrapped_whole_and_copied_by_its_button_or_ctrl_c() {
        let reason = "The process cannot access the file because it is being used by another \
                      process. (os error 32)";
        let lines = [
            Line::Centered("Cannot delete the file".to_string()),
            Line::Centered(r"C:\DumpStack.log.tmp".to_string()),
            Line::Separator,
            Line::Wrapped(reason.to_string()),
        ];
        let buttons = ["&Retry", "&Skip", "S&kip all", "&Cancel"];
        let mut form = message_form("Error", &lines, &buttons).with_copy_button();
        let shown = labels(&form);
        assert!(shown.len() > 3, "{shown:?}");
        assert!(shown.iter().all(|line| !line.contains('…')), "{shown:?}");
        assert_eq!(shown[2..].join(" "), reason, "every word, in order");
        let copy = form.copy_button.unwrap();
        assert!(form.items.len() - 1 == copy && form.items[copy].y == form.items[copy - 1].y);
        let clipboard = Memory::default();
        let mut held = clipboard.clone();
        form.focus = copy;
        let enter = KeyEvent::from(KeyCode::Enter);
        assert_eq!(form.handle_key(enter, &mut held), FormOutcome::Stay);
        let copied = clipboard.contents().text.unwrap();
        assert!(
            copied.starts_with("Error\n\nCannot delete the file\n"),
            "{copied}"
        );
        assert!(copied.ends_with(reason), "the reason in one line: {copied}");
        clipboard.put_text("");
        form.focus = copy - 1;
        let ctrl_insert = KeyEvent::new(KeyCode::Insert, KeyModifiers::CONTROL);
        assert_eq!(form.handle_key(ctrl_insert, &mut held), FormOutcome::Stay);
        assert_eq!(clipboard.contents().text.as_deref(), Some(copied.as_str()));
        assert_eq!(
            form.handle_key(enter, &mut held),
            FormOutcome::Button(copy - 1)
        );
    }

    #[test]
    fn far_wraps_at_spaces_and_cuts_a_word_longer_than_a_line() {
        assert_eq!(crate::app::delete::wrapped("ab cd ef", 5), ["ab cd", "ef"]);
        assert_eq!(
            crate::app::delete::wrapped("abcdefg h", 3),
            ["abc", "def", "g h"]
        );
        assert_eq!(crate::app::delete::wrapped("", 3), [""]);
    }
}
