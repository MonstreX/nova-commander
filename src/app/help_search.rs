//! F7 in the help: FAR's "Search" dialog as the help shows it (`GetSearchReplaceString` with no
//! picker, no replace, no previous or all: "Search for" with its `HelpSearch` history, the four
//! options, "Find" and "Cancel"), and the lines it takes.

use crate::app::form::{Control, EditHistory, Form, Item};
use crate::app::line_input::LineInput;
use crate::app::viewer::search::{self, SearchParams};
use crate::editor::view::search::line_has;
use crate::lang::msg;

const TEXT: usize = 1;
const CASE: usize = 3;
const WORDS: usize = 4;
const FUZZY: usize = 5;
const REGEX: usize = 6;
/// The "Find" button.
pub const FIND: usize = 8;

fn check(x: u16, y: u16, label: &str, checked: bool) -> Item {
    let label = label.to_string();
    Item::new(x, y, Control::Check { label, checked })
}

fn button(label: &str, default: bool) -> Item {
    let label = label.to_string();
    Item::new(0, 9, Control::Button { label, default })
}

/// The dialog with the help's last parameters (FAR's 76 by 12, `YFix` 2 as the editor's).
pub fn form(params: &SearchParams) -> Form {
    let mut text = LineInput::with_text(&params.text);
    text.select_all();
    let items = vec![
        Item::new(
            5,
            2,
            Control::Text(msg!(SearchReplaceSearchFor, "&Search for").to_string()),
        ),
        Item::new(5, 3, Control::Edit(text))
            .wide(66)
            .with_history(EditHistory::new("HelpSearch").use_last()),
        Item::new(0, 4, Control::Separator),
        check(
            5,
            5,
            msg!(FindFileCase, "&Case sensitive").text(),
            params.case_sensitive,
        ),
        check(
            5,
            6,
            msg!(FindFileWholeWords, "&Whole words").text(),
            params.whole_words,
        ),
        check(
            5,
            7,
            msg!(FindFileFuzzy, "Fu&zzy search").text(),
            params.fuzzy,
        ),
        check(
            39,
            5,
            msg!(SearchReplaceRegexp, "R&egular expressions").text(),
            params.regex,
        ),
        Item::new(0, 8, Control::Separator),
        button(msg!(SearchReplaceFind, "Find").text(), true),
        button(msg!(Cancel, "Cancel").text(), false),
    ];
    let mut form = Form::new(
        msg!(SearchReplaceSearchTitle, "Search").text(),
        76,
        12,
        items,
    );
    follow(&mut form);
    form.focus_item(TEXT);
    form
}

/// FAR's `DN_BTNCLICK` of "Regular expressions": "Fuzzy search" off with it.
pub fn follow(form: &mut Form) {
    form.items[FUZZY].disabled = form.is_checked(REGEX);
}

/// The parameters the dialog was left with.
pub fn read(form: &Form, old: &SearchParams) -> SearchParams {
    SearchParams {
        text: form.edit_text(TEXT).to_string(),
        case_sensitive: form.is_checked(CASE),
        whole_words: form.is_checked(WORDS),
        fuzzy: form.is_checked(FUZZY),
        regex: form.is_checked(REGEX),
        ..old.clone()
    }
}

/// What takes a line for `params`: none for an empty text or a regular expression that does not
/// build (its error from [`error`]).
pub fn matcher(params: &SearchParams) -> Option<impl Fn(&str) -> bool + use<>> {
    let (pattern, _) = search::pattern(params).ok().flatten()?;
    Some(move |line: &str| line_has(line, &pattern, &search::fold))
}

/// The regular expression's error, as the dialog's answer tells it.
pub fn error(params: &SearchParams) -> Option<String> {
    search::pattern(params).err()
}
