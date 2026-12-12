//! The copy / move dialog's and the link dialog's items as FAR places them (`copy.cpp`,
//! `MakeDialogItems<ID_SC_COUNT>`), their texts FAR's (ADR-0033).

use super::super::form::{Control, EditHistory, Form, Item, ListLine, shown_width};
use super::super::line_input::LineInput;
use super::links::{first_link_type, link_item, link_types};
use super::{EXISTING_LINES, HEIGHT, LINK_HEIGHT, WIDTH};
use crate::lang::msg;

/// FAR's target line (`ID_SC_TARGETEDIT`): its history "Copy", the last line when it is empty.
fn copy_line(target: &str) -> Item {
    let mut input = LineInput::with_text(target);
    input.select_all();
    (Item::new(5, 3, Control::Edit(input)).wide(66))
        .with_history(EditHistory::new("Copy").use_last().edit_path())
}

fn text(label: &str) -> Control {
    Control::Text(label.to_string())
}

fn radio(label: &str, checked: bool, group: bool) -> Control {
    Control::Radio {
        label: label.to_string(),
        checked,
        group,
    }
}

/// A drop-down list at row `y` from column 29, 42 wide.
fn drop_down(y: u16, lines: Vec<ListLine>, chosen: usize) -> Item {
    let list = Control::DropDown {
        lines,
        chosen,
        open: None,
        caption: None,
        bottom_title: None,
    };
    Item::new(29, y, list).wide(42)
}

/// "Already existing files": FAR's choices, a separator, "Also ask on R/O files" marked.
fn existing_lines() -> Vec<ListLine> {
    let mut lines: Vec<ListLine> = (EXISTING_LINES.iter())
        .map(|line| ListLine::Choice(line.to_string()))
        .collect();
    lines.push(ListLine::Separator);
    lines.push(ListLine::Toggle {
        label: msg!(CopyAskRO, "Also ask on &R/O files").to_string(),
        checked: true,
    });
    lines
}

/// "Access rights": the title and its radio buttons, each after the previous label and four spaces
/// (FAR's `copy.cpp`, the places by the labels of the language shown).
fn rights_items() -> [Item; 4] {
    let title = msg!(CopySecurity, "&Access rights:");
    let (default, copy, inherit) = (
        msg!(CopySecurityDefault, "Defau&lt"),
        msg!(CopySecurityCopy, "Co&py"),
        msg!(CopySecurityInherit, "&Inherit"),
    );
    let default_x = 5 + shown_width(&title) + 1;
    let copy_x = default_x + shown_width(&default) + 5;
    let inherit_x = copy_x + shown_width(&copy) + 5;
    [
        Item::new(5, 5, text(&title)),
        Item::new(default_x, 5, radio(&default, true, true)),
        Item::new(copy_x, 5, radio(&copy, false, false)),
        Item::new(inherit_x, 5, radio(&inherit, false, false)),
    ]
}

/// The buttons' row: the default one, the tree, the filter (disabled until "Use filter" is checked:
/// `transfer_filter`), cancel.
fn buttons(y: u16, default: &str) -> [Item; 4] {
    [
        Item::new(0, y, Control::button(default, true)),
        Item::new(
            0,
            y,
            Control::button(&msg!(CopyDlgTree, "F10-&Tree"), false),
        ),
        Item::new(
            0,
            y,
            Control::button(&msg!(CopySetFilter, "Filt&er"), false),
        )
        .disabled(true),
        Item::new(
            0,
            y,
            Control::button(&msg!(CopyDlgCancel, "Ca&ncel"), false),
        ),
    ]
}

/// The copy / move dialog.
pub(super) fn transfer_form(prompt: &str, target: &str, move_: bool) -> Form {
    let multiple = msg!(CopyMultiActions, "Process &multiple destinations");
    let (links, links_title) = link_item();
    let mut items = vec![
        Item::new(5, 2, text(prompt)),
        copy_line(target),
        Item::new(0, 4, Control::Separator),
    ];
    items.extend(rights_items());
    items.extend([
        Item::new(0, 6, Control::Separator),
        Item::new(
            5,
            7,
            text(&msg!(CopyIfFileExist, "Already e&xisting files:")),
        ),
        drop_down(7, existing_lines(), 0),
        Item::new(
            5,
            8,
            Control::check(
                &msg!(CopyPreserveAllTimestamps, "Preserve all timestamps"),
                false,
            ),
        ),
        links,
        Item::new(5, 10, Control::check(&multiple, false)).disabled(move_),
        // The program's own: after "Process multiple destinations" whatever its length.
        Item::new(
            (5 + 4 + shown_width(&multiple) + 3).max(42),
            10,
            Control::check(&msg!(CopyVerifyTheCopies, "&Verify the copies"), false),
        ),
        Item::new(0, 11, Control::Separator),
        Item::new(
            5,
            12,
            Control::check(&msg!(CopyUseFilter, "&Use filter"), false),
        ),
        Item::new(0, 13, Control::Separator),
    ]);
    let (default, title) = if move_ {
        (
            msg!(CopyDlgRename, "&Rename"),
            msg!(MoveDlgTitle, "Rename/Move"),
        )
    } else {
        (msg!(CopyDlgCopy, "&Copy"), msg!(CopyDlgTitle, "Copy"))
    };
    items.extend(buttons(14, &default));
    items.extend(links_title);
    Form::new(&title, WIDTH, HEIGHT, items)
}

/// FAR's link dialog (`copy.cpp` with `Link`): "Link type" where "Already existing files" was,
/// several destinations, the filter, `{ Create link }`.
pub(super) fn link_form(prompt: &str, target: &str, files: bool) -> Form {
    let lines = (link_types().iter())
        .map(|(line, _)| ListLine::Choice((*line).to_string()))
        .collect();
    let mut items = vec![
        Item::new(5, 2, text(prompt)),
        copy_line(target),
        Item::new(0, 4, Control::Separator),
        Item::new(5, 5, text(&msg!(LinkType, "Link t&ype:"))),
        drop_down(5, lines, first_link_type(files)),
        Item::new(
            5,
            7,
            Control::check(
                &msg!(CopyMultiActions, "Process &multiple destinations"),
                false,
            ),
        ),
        Item::new(0, 8, Control::Separator),
        Item::new(
            5,
            9,
            Control::check(&msg!(CopyUseFilter, "&Use filter"), false),
        ),
        Item::new(0, 10, Control::Separator),
    ];
    items.extend(buttons(11, &msg!(CopyDlgLink, "Create &link")));
    Form::new(&msg!(LinkDlgTitle, "Link"), WIDTH, LINK_HEIGHT, items)
}
