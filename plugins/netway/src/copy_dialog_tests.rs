use super::*;
use nc_plugin_sdk::ItemKind;

/// NetBox's items of the viewer's and the editor's dialog: the settings in three lines, the presets
/// with "Custom", the reuse check box and the settings' button; no prompt, target, "New and updated"
/// nor queue (F5 / F6 are the program's dialog's).
#[test]
fn the_items_are_netboxs_and_their_slots_match() {
    let params = CopyParams::default();
    for upload in [false, true] {
        let copying = Copying {
            upload,
            moving: false,
        };
        let items = items(copying, &params);
        assert_eq!(items.len(), SLOTS.ok + 2, "upload: {upload}");
        assert_eq!(items[0].text, " Transfer settings ");
        assert_eq!(items[SLOTS.info].text, "Transfer type: Binary");
        assert_eq!(items[SLOTS.preset].kind, ItemKind::List);
        assert_eq!(
            items[SLOTS.preset].lines,
            [
                "Default",
                "Text files (ASCII)",
                "Binary all",
                "No preserve time",
                "Custom"
            ]
        );
        assert_eq!(items[SLOTS.reuse].text, "Use &same settings next time");
        assert_eq!(items[SLOTS.reuse].kind, ItemKind::Check);
        assert_eq!(items[SLOTS.settings].text, "Transfer settin&gs...");
        assert!(items[SLOTS.settings].no_close && !items[SLOTS.settings].disabled);
        assert_eq!(items[SLOTS.ok].text, "&Ok");
        assert!(
            (items.iter()).all(|item| !item.text.contains("queue") && !item.text.contains("&New")),
            "{items:#?}"
        );
    }
    assert_eq!(title(true), "Move");
    assert_eq!(title(false), "Copy");
}

/// The settings' line wrapped into the lister's three rows.
#[test]
fn the_settings_wrap_into_three_lines() {
    let params = CopyParams {
        include_mask: "*.txt; *.log; *.md; *.csv; *.json; *.xml; *.yaml".to_string(),
        preserve_time: false,
        calculate_size: false,
        speed_limit: 1024,
        newer_only: true,
        ..CopyParams::default()
    };
    let lines = info_lines(&params, Attrs::download());
    assert_eq!(lines.len(), 3);
    assert!(lines.iter().all(|line| line.chars().count() <= INFO_WIDTH));
    assert!(lines[0].starts_with("Transfer type: Binary; Do not preserve timestamp;"));
    assert!(!lines[1].is_empty());
    assert_eq!(info_lines(&CopyParams::default(), Attrs::default())[1], "");
}
