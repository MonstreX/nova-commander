use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::style::Color;

use crate::app::{App, Command};
use crate::settings::Settings;

const FILE: &str = ".Language=English,English\n\
@Contents\n$^#The program#\n ~One~@One@ and #bold# text\n\n@One\n$ #One#\n x\n";

#[test]
fn the_window_has_fars_frame_title_lines_colours_and_key_bar() {
    let temp = tempfile::tempdir().unwrap();
    let program = temp.path().join("program");
    std::fs::create_dir_all(&program).unwrap();
    std::fs::write(program.join("NovaEng.hlf"), FILE).unwrap();
    let place = crate::lang::Place {
        program,
        settings: temp.path().join("settings"),
    };
    crate::lang::start("English", "English", place, "en");
    let mut app = App::new(temp.path(), 60, 20, &Settings::default());
    app.execute(Command::Help);
    let mut terminal = Terminal::new(TestBackend::new(60, 20)).unwrap();
    terminal
        .draw(|frame| super::super::draw(frame, &mut app))
        .unwrap();
    let buffer = terminal.backend().buffer();
    let line = |y: u16| -> String { (0..60).map(|x| buffer[(x, y)].symbol()).collect() };
    // The window from (4, 2), 52 by 16.
    assert!(line(2).contains("╔") && line(2).contains(" Help - Nova Commander "));
    let centred: String = line(3).chars().skip(5 + (50 - 11) / 2).take(11).collect();
    assert_eq!(centred, "The program", "centred in the 50 columns inside");
    let from = |y: u16, x: usize| -> String { line(y).chars().skip(x).collect() };
    assert!(
        from(4, 4).starts_with("╟──") && from(4, 55).starts_with('╢'),
        "the line under the fixed ones: {}",
        line(4)
    );
    assert!(line(5).contains(" One and bold text"));
    assert!(
        line(19).starts_with("1Help"),
        "the help's key bar: {}",
        line(19)
    );
    assert!(line(19).contains("Zoom") && line(19).contains("Search"));
    let cell = |x: u16, y: u16| (buffer[(x, y)].fg, buffer[(x, y)].bg);
    assert_eq!(cell(6, 5), (Color::White, Color::Black), "the chosen link");
    assert_eq!(cell(14, 5), (Color::White, Color::Cyan), "highlighted");
    assert_eq!(cell(20, 5), (Color::Black, Color::Cyan), "the text");
}
