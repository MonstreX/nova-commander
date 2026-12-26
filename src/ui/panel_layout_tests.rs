//! FAR's Panel settings on the panel's face (`ShowFileList`, `ShowTotalSize`, `ShowSelectedSize`,
//! `ShowScreensCount`): column titles, the status line, the totals and the free size, the sort mode
//! letter, the screens counter.

use super::*;
use crate::settings::PanelLayout;
use crate::vfs::VfsPath;
use ratatui::Terminal;
use ratatui::backend::TestBackend;

const WIDTH: u16 = 60;
const HEIGHT: u16 = 12;

/// A panel on a folder with one file of three bytes, its look as `layout` says.
fn panel_with(layout: PanelLayout) -> (tempfile::TempDir, Panel) {
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(temp.path().join("a.txt"), b"abc").unwrap();
    let panel = Panel::with_settings(VfsPath::local(temp.path()), true, true, layout);
    (temp, panel)
}

/// The screen's rows and where the list is, `screens` given as the counter.
fn drawn(panel: &mut Panel, screens: Option<&str>) -> (Vec<String>, Option<ListArea>) {
    let mut terminal = Terminal::new(TestBackend::new(WIDTH, HEIGHT)).unwrap();
    let modes = crate::app::PanelModes::default();
    let mut list = None;
    terminal
        .draw(|frame| {
            let look = Look {
                focused: true,
                highlighting: None,
                now: std::time::SystemTime::now(),
                mode: modes.spec(panel.view_mode),
                link_arrows: false,
                screens: screens.map(str::to_string),
            };
            list = draw(frame, frame.area(), panel, &look, WIDTH);
        })
        .unwrap();
    let buffer = terminal.backend().buffer();
    let rows = (0..HEIGHT)
        .map(|y| (0..WIDTH).map(|x| buffer[(x, y)].symbol()).collect())
        .collect();
    (rows, list)
}

fn char_at(rows: &[String], x: usize, y: usize) -> char {
    rows[y].chars().nth(x).unwrap()
}

#[test]
fn far_s_defaults_show_titles_status_and_totals() {
    let (_temp, mut panel) = panel_with(PanelLayout::default());
    let (rows, list) = drawn(&mut panel, None);
    let list = list.unwrap();
    assert_eq!((list.top, list.rows), (2, HEIGHT - 5));
    assert!(rows[1].contains("Name"), "{rows:#?}");
    assert_eq!(
        char_at(&rows, 1, 1),
        'n',
        "the sort letter on the titles' row"
    );
    assert!(rows[usize::from(HEIGHT) - 3].starts_with('╟'), "{rows:#?}");
    assert!(rows[usize::from(HEIGHT) - 1].contains("Bytes: 3 B, files: 1, folders: 0"));
}

#[test]
fn without_titles_and_status_the_list_takes_their_rows_and_the_letter_goes_on_the_frame() {
    let layout = PanelLayout {
        column_titles: false,
        status_line: false,
        // The totals would stand over the joints in the frame's middle.
        total_info: false,
        ..PanelLayout::default()
    };
    let (_temp, mut panel) = panel_with(layout);
    let (rows, list) = drawn(&mut panel, None);
    let list = list.unwrap();
    assert_eq!((list.top, list.rows), (1, HEIGHT - 2), "FAR's `m_Height`");
    assert!(!rows.iter().any(|row| row.contains("Name")), "{rows:#?}");
    assert_eq!(
        char_at(&rows, 1, 0),
        'n',
        "the sort letter on the top frame"
    );
    assert!(!rows.iter().any(|row| row.starts_with('╟')), "no separator");
    let bottom = &rows[usize::from(HEIGHT) - 1];
    assert!(
        bottom.contains('╩') || bottom.contains('╧'),
        "the columns' joints on the bottom frame: {bottom}"
    );
}

#[test]
fn the_free_size_stands_alone_or_after_the_totals_as_far_s() {
    let free_only = PanelLayout {
        total_info: false,
        free_info: true,
        ..PanelLayout::default()
    };
    let (_temp, mut panel) = panel_with(free_only);
    assert!(panel.free.is_some(), "read with the folder");
    let (rows, _) = drawn(&mut panel, None);
    let bottom = &rows[usize::from(HEIGHT) - 1];
    assert!(bottom.contains(" free bytes "), "{bottom}");
    assert!(!bottom.contains("Bytes:"), "{bottom}");
    let both = PanelLayout {
        free_info: true,
        ..PanelLayout::default()
    };
    let (_temp, mut panel) = panel_with(both);
    let (rows, _) = drawn(&mut panel, None);
    let bottom = &rows[usize::from(HEIGHT) - 1];
    assert!(bottom.contains(" 3 B (1/0) ═══ "), "{bottom}");
    let neither = PanelLayout {
        total_info: false,
        ..PanelLayout::default()
    };
    let (_temp, mut panel) = panel_with(neither);
    let (rows, _) = drawn(&mut panel, None);
    let bottom = &rows[usize::from(HEIGHT) - 1];
    assert!(
        !bottom.contains("Bytes:") && !bottom.contains("free"),
        "{bottom}"
    );
}

#[test]
fn a_plugins_panel_shows_a_free_size_with_real_names_or_one_its_plugin_tells() {
    let both = PanelLayout {
        free_info: true,
        ..PanelLayout::default()
    };
    let (temp, mut panel) = panel_with(both);
    panel.path = VfsPath::parse("plugin://free/");
    panel.free = None;
    let bottom = |panel: &mut Panel| drawn(panel, None).0[usize::from(HEIGHT) - 1].clone();
    let shown = bottom(&mut panel);
    assert!(shown.contains("Bytes: 3 B, files: 1"), "{shown}");
    assert!(
        !shown.contains("(1/0)") && !shown.contains("free"),
        "FAR: none told, none shown: {shown}"
    );
    panel.look.free = Some(0);
    panel.free = Some(0);
    let shown = bottom(&mut panel);
    assert!(
        shown.contains(" 3 B (1/0) ═══ 0 B "),
        "OPIF_USEFREESIZE: {shown}"
    );
    let totals_off = PanelLayout {
        total_info: false,
        ..both
    };
    panel.layout = totals_off;
    let shown = bottom(&mut panel);
    assert!(
        !shown.contains("free"),
        "FAR: without real names nothing with the totals off: {shown}"
    );
    panel.look.free = None;
    panel.free = None;
    for entry in panel.entries.iter_mut().filter(|entry| !entry.is_parent) {
        entry.real_path = Some(temp.path().join(&entry.name));
    }
    let shown = bottom(&mut panel);
    assert!(
        shown.contains(" ? free bytes "),
        "OPIF_REALNAMES: the disk's, `?` not known: {shown}"
    );
    panel.entries.retain(|entry| entry.is_parent);
    panel.free = Some(0);
    let shown = bottom(&mut panel);
    assert!(
        !shown.contains("free"),
        "empty, nothing said: no real names: {shown}"
    );
    panel.look.real_names = true;
    let shown = bottom(&mut panel);
    assert!(
        shown.contains(" 0 B free bytes "),
        "FAR's empty TmpPanel, OPIF_REALNAMES said: {shown}"
    );
}

#[test]
fn without_the_status_line_the_selection_takes_the_bottom_frame() {
    let layout = PanelLayout {
        status_line: false,
        ..PanelLayout::default()
    };
    let (_temp, mut panel) = panel_with(layout);
    panel.select_all();
    let (rows, _) = drawn(&mut panel, None);
    let bottom = &rows[usize::from(HEIGHT) - 1];
    assert!(bottom.contains("Bytes: 3, files: 1"), "{bottom}");
    assert!(
        !rows
            .iter()
            .take(usize::from(HEIGHT) - 1)
            .any(|row| row.contains("Bytes:")),
        "the totals give way: {rows:#?}"
    );
}

#[test]
fn the_sort_letter_can_be_hidden_and_selected_first_still_shows() {
    let layout = PanelLayout {
        sort_mode_letter: false,
        ..PanelLayout::default()
    };
    let (_temp, mut panel) = panel_with(layout);
    let (rows, _) = drawn(&mut panel, None);
    assert_ne!(char_at(&rows, 1, 1), 'n', "{rows:#?}");
    panel.toggle_selected_first();
    let (rows, _) = drawn(&mut panel, None);
    assert_eq!(char_at(&rows, 1, 1), '^', "FAR draws it without the letter");
}

#[test]
fn the_screens_counter_is_in_the_corner_after_the_letter_on_the_frame() {
    let (_temp, mut panel) = panel_with(PanelLayout::default());
    let (rows, _) = drawn(&mut panel, Some("[1+2]"));
    assert!(rows[0].starts_with("[1+2]"), "{}", rows[0]);
    let layout = PanelLayout {
        column_titles: false,
        ..PanelLayout::default()
    };
    let (_temp, mut panel) = panel_with(layout);
    let (rows, _) = drawn(&mut panel, Some("[1]"));
    assert_eq!(char_at(&rows, 1, 0), 'n');
    assert!(
        rows[0]
            .chars()
            .skip(2)
            .collect::<String>()
            .starts_with("[1]"),
        "{}",
        rows[0]
    );
}
