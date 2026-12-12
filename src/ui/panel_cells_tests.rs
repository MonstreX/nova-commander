//! A panel cell's text: names cut and aligned, the mark, sizes and counted folders, FAR's labels of
//! folders and links, the status line's link target, blank times.

use super::*;
use crate::ui::columns::ColumnFlags;
use crate::ui::panel_names::aligned_name;

fn column(kind: ColumnKind, width: usize) -> Column {
    Column {
        kind,
        flags: ColumnFlags::default(),
        width,
    }
}

#[test]
fn a_counted_folder_shows_its_size_old_with_a_tilde_growing_with_an_ellipsis() {
    let wide = column(ColumnKind::Size, 8);
    let shown = |state| {
        let folder = Entry {
            name: "d".to_string(),
            is_dir: true,
            size: 1234,
            folder_size: state,
            ..Entry::default()
        };
        cell(&folder, &wide, false, true, false).text
    };
    assert_eq!(shown(FolderSize::Precise), "    1234");
    assert_eq!(shown(FolderSize::Outdated), "~   1234");
    assert_eq!(shown(FolderSize::Counting), "   1234…");
    assert_eq!(shown(FolderSize::Unknown), "<Folder>");
}

fn file(name: &str, size: u64) -> Entry {
    Entry {
        name: name.to_string(),
        size,
        ..Entry::default()
    }
}

#[test]
fn extensions_align_three_from_the_right() {
    assert_eq!(aligned_name("readme.md", 12).unwrap(), "readme   md ");
    assert_eq!(aligned_name("main.rs", 10).unwrap(), "main   rs ");
    assert_eq!(aligned_name("a.json", 8).unwrap(), "a   json");
    assert_eq!(aligned_name("Makefile", 10), None);
    assert_eq!(aligned_name(".gitignore", 12), None);
    assert_eq!(aligned_name("toolong.txt", 5), None);
}

#[test]
fn names_are_cut_and_flagged() {
    let name = column(ColumnKind::Name, 5);
    let cell = cell(&file("notes.txt", 1), &name, false, false, false);
    assert_eq!(cell.text, "notes");
    assert!(cell.too_long);
    let status = Column {
        flags: ColumnFlags {
            right_align: true,
            ..ColumnFlags::default()
        },
        ..name
    };
    let cell = super::cell(&file("notes.txt", 1), &status, false, false, true);
    assert_eq!(cell.text, "s.txt");
}

#[test]
fn mark_column_shows_selection() {
    let marked = Column {
        flags: ColumnFlags {
            mark: true,
            ..ColumnFlags::default()
        },
        ..column(ColumnKind::Name, 8)
    };
    assert_eq!(
        cell(&file("a", 0), &marked, true, false, false).text,
        "√ a     "
    );
    assert_eq!(
        cell(&file("a", 0), &marked, false, false, false).text,
        "  a     "
    );
}

#[test]
fn directories_show_far_labels() {
    let parent = Entry {
        name: "..".to_string(),
        is_dir: true,
        is_parent: true,
        ..Entry::default()
    };
    let folder = Entry {
        is_dir: true,
        ..file("src", 0)
    };
    let narrow = column(ColumnKind::Size, 6);
    let wide = column(ColumnKind::Size, 10);
    assert_eq!(size_text(&folder, 0, &narrow), "Folder");
    assert_eq!(size_text(&parent, 0, &narrow), "  Up  ");
    assert_eq!(size_text(&folder, 0, &wide), "  <Folder>");
    assert_eq!(size_text(&parent, 0, &wide), "  <  Up  >");
    assert_eq!(size_text(&file("a", 123_456), 123_456, &narrow), "123456");
    assert_eq!(
        size_text(&file("a", 1_234_567), 1_234_567, &narrow),
        "1206 K"
    );
}

#[test]
fn links_have_an_arrow_after_the_name_when_asked_and_the_status_line_names_the_target() {
    let link = Entry {
        is_dir: true,
        link: Some(LinkKind::Symlink),
        link_target: Some("E:\\dev\\docs".to_string()),
        ..file("docs", 0)
    };
    let name = column(ColumnKind::Name, 10);
    assert_eq!(
        cell(&link, &name, false, true, false).text,
        "docs      ",
        "off by default"
    );
    let arrows = CellLook {
        link_arrows: true,
        ..CellLook::plain(true)
    };
    assert_eq!(
        cell_in(&link, &name, false, &arrows, false).text,
        "docs →    "
    );
    let long = Entry {
        name: "documentation".to_string(),
        ..link.clone()
    };
    let cut = cell_in(&long, &name, false, &arrows, false);
    assert_eq!((cut.text.as_str(), cut.too_long), ("document →", true));
    let status = column(ColumnKind::Name, 24);
    assert_eq!(
        cell(&link, &status, false, true, true).text,
        "docs → E:\\dev\\docs      "
    );
    // Too long: the name stays, the target keeps its end.
    let narrow = column(ColumnKind::Name, 14);
    assert_eq!(
        cell(&link, &narrow, false, true, true).text,
        "docs → …v\\docs"
    );
    // Even the name does not fit: its end, as for other long names.
    let tiny = column(ColumnKind::Name, 6);
    assert_eq!(cell(&link, &tiny, false, true, true).text, "v\\docs");
    // The size column grows to the whole label.
    let mut status_columns = vec![column(ColumnKind::Name, 30), column(ColumnKind::Size, 6)];
    fit_status_columns(&link, &mut status_columns);
    assert_eq!((status_columns[0].width, status_columns[1].width), (27, 9));
    assert_eq!(size_text(&link, 0, &status_columns[1]), "<Symlink>");
    // Short of room, the date and time make way for the name and the target.
    let mut narrow_status = vec![
        column(ColumnKind::Name, 10),
        column(ColumnKind::Size, 6),
        column(ColumnKind::Date, 8),
        column(ColumnKind::Time, 5),
    ];
    fit_status_columns(&link, &mut narrow_status);
    let kinds: Vec<(ColumnKind, usize)> = narrow_status
        .iter()
        .map(|column| (column.kind, column.width))
        .collect();
    assert_eq!(kinds, vec![(ColumnKind::Name, 22), (ColumnKind::Size, 9)]);
    // A target that cannot be read (a WSL link): the plain name, the date stays.
    let unread = Entry {
        link_target: None,
        ..link.clone()
    };
    assert_eq!(
        cell(&unread, &narrow, false, true, true).text,
        "docs          "
    );
    let mut with_date = vec![column(ColumnKind::Name, 4), column(ColumnKind::Date, 8)];
    fit_status_columns(&unread, &mut with_date);
    assert_eq!(with_date.len(), 2);
    // A file kept in the cloud is no link: no arrow.
    let cloud = Entry {
        link: Some(LinkKind::Reparse(0x9000_101A)),
        ..file("a.txt", 1)
    };
    assert_eq!(cell(&cloud, &name, false, false, false).text, "a.txt     ");
}

#[test]
fn links_show_far_labels() {
    let link = |is_dir, kind| Entry {
        is_dir,
        link: Some(kind),
        ..file("link", 0)
    };
    let wide = column(ColumnKind::Size, 10);
    let narrow = column(ColumnKind::Size, 8);
    let junction = link(true, LinkKind::Junction);
    assert_eq!(size_text(&junction, 0, &wide), "<Junction>");
    assert_eq!(size_text(&junction, 0, &narrow), "Junction");
    let symlink = link(true, LinkKind::Symlink);
    assert_eq!(size_text(&symlink, 0, &wide), " <Symlink>");
    // A link to a file too: it has no size of its own.
    assert_eq!(
        size_text(&link(false, LinkKind::Symlink), 0, &wide),
        " <Symlink>"
    );
    assert_eq!(
        size_text(&link(true, LinkKind::Reparse(0x9000_101A)), 0, &wide),
        " <CLOUD_1>"
    );
    assert_eq!(
        size_text(&link(true, LinkKind::Reparse(0x1234)), 0, &wide),
        " ?Symlink?"
    );
    // Files behind other reparse points (OneDrive, deduplication) keep their size.
    assert_eq!(
        size_text(&link(false, LinkKind::Reparse(0x9000_101A)), 7, &wide),
        "         7"
    );
    assert_eq!(
        size_text(
            &link(false, LinkKind::from_reparse_tag(0x8000_0013)),
            0,
            &wide
        ),
        "         0"
    );
}

#[test]
fn missing_times_leave_blank_cells() {
    let entry = file("a", 0);
    assert_eq!(
        cell(&entry, &column(ColumnKind::Date, 8), false, false, false).text,
        "        "
    );
    let now = SystemTime::now();
    assert_eq!(
        date_and_time(None, &column(ColumnKind::WriteTime, 14), now),
        " ".repeat(14)
    );
    let allocated = column(ColumnKind::Allocated, 6);
    assert_eq!(cell(&entry, &allocated, false, false, false).text, "      ");
    let on_disk = Entry {
        allocated: Some(4096),
        ..file("a", 1)
    };
    assert_eq!(
        cell(&on_disk, &allocated, false, false, false).text,
        "  4096"
    );
    assert_eq!(right("abcdef", 3), "def");
}
