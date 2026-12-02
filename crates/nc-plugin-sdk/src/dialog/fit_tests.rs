use super::*;

#[test]
fn ok_and_cancel_are_centred_together_the_first_the_default() {
    let [ok, cancel] = DialogItem::ok_cancel("Продолжить", "Отменить", 7);
    assert!(ok.default && !cancel.default);
    assert!(ok.center_group && cancel.center_group);
    assert_eq!((ok.place.1, cancel.place.1), (7, 7));
    assert_eq!(
        (ok.text.as_str(), cancel.text.as_str()),
        ("Продолжить", "Отменить")
    );
}

#[test]
fn a_dialog_its_labels_fit_keeps_its_size() {
    let dialog = Dialog::new(
        "Align",
        vec![
            DialogItem::check("Do not leave &short words at line ends", false).at(5, 4, 5, 4),
            DialogItem::button("Ok").at(16, 7, 21, 7).center_group(),
        ],
    )
    .size(54, 10)
    .fit_texts();
    assert_eq!(dialog.size, Some((54, 10)));
}

#[test]
fn a_longer_label_widens_the_dialog_and_stretches_what_reaches_its_right() {
    let dialog = Dialog::new(
        "Brackets",
        vec![
            DialogItem::single_box("Rules").at(3, 1, 46, 7),
            DialogItem::check("Переход на &скобку (для 'Выделить') и ещё", false).at(5, 2, 5, 2),
            DialogItem::text("&Метка:").at(5, 9, 22, 9),
            DialogItem::edit("").at(5, 10, 25, 10),
            DialogItem::edit("").at(5, 14, 45, 14),
        ],
    )
    .size(50, 19)
    .fit_texts();
    // 5 + 4 + 40 columns, then a blank, the frame and its margin.
    assert_eq!(dialog.size, Some((54, 19)));
    let ends: Vec<i32> = dialog.items.iter().map(|item| item.place.2).collect();
    assert_eq!(
        ends,
        [50, 5, 22, 25, 49],
        "the box and the line at the right side"
    );
}

#[test]
fn a_row_of_buttons_centred_together_and_a_centred_title_are_fitted() {
    let buttons = Dialog::new(
        "Buttons",
        vec![
            DialogItem::button("Продолжить работу")
                .at(10, 5, 0, 5)
                .center_group(),
            DialogItem::button("Отменить всё")
                .at(20, 5, 0, 5)
                .center_group(),
        ],
    )
    .size(30, 8)
    .fit_texts();
    // `{ Продолжить работу }` 21, a blank, `[ Отменить всё ]` 16; the sides 10.
    assert_eq!(buttons.size, Some((48, 8)));
    let centred = Dialog::new(
        "T",
        vec![DialogItem::text("Очень длинный заголовок").at(-1, 2, 0, 2)],
    )
    .size(20, 6)
    .fit_texts();
    assert_eq!(centred.size, Some((33, 6)));
    let free = Dialog::new(
        "Free",
        vec![DialogItem::text("Без размера и очень длинный")],
    )
    .fit_texts();
    assert_eq!(free.size, None, "laid out by the program");
}

/// FAR's `HiStrlen`: the hotkey's `&` takes no column, `&&` shows one `&` (L4).
#[test]
fn a_labels_shown_width_leaves_out_its_hotkey_mark_but_not_a_doubled_one() {
    assert_eq!(shown_width("&Копировать"), 10);
    assert_eq!(shown_width("Save && e&xit"), 11);
    assert_eq!(shown_width("&&&a"), 2);
}
