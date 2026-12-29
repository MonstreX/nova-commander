//! What a typed line comes to: conditions, `@`, and the commands the program carries out itself (Windows';
//! Linux's lines are its shell's).

use crate::app::MainView;
use crate::app::user_screen_link::tests::{app_in, run, screen_text, tick_until};
use crate::app::waiting::finish_waiting;

#[test]
fn set_shows_the_variables_that_begin_so() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_in(temp.path());
    run(&mut app, "set NC_SHOWN_ONE=1");
    run(&mut app, "set NC_SHOWN_TWO=2");
    run(&mut app, "set nc_shown_");
    assert_eq!(app.layout.main_view, MainView::Panels, "nothing runs");
    let shown = tick_until(&mut app, |app| {
        screen_text(app).contains("\nNC_SHOWN_ONE=1\nNC_SHOWN_TWO=2\n")
    });
    assert!(shown, "{}", screen_text(&app));
}

#[test]
fn cls_empties_the_user_screen() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_in(temp.path());
    run(&mut app, "cd .");
    assert!(tick_until(&mut app, |app| screen_text(app).contains(">cd .")));
    run(&mut app, "cls");
    let empty = tick_until(&mut app, |app| screen_text(app).trim().is_empty());
    assert!(empty, "{}", screen_text(&app));
}

#[test]
fn a_command_after_a_condition_is_the_programs_own_when_it_is_met() {
    let temp = tempfile::tempdir().unwrap();
    let sub = temp.path().join("sub");
    std::fs::create_dir(&sub).unwrap();
    let mut app = app_in(temp.path());

    run(&mut app, "if exist none* cd sub");
    finish_waiting(&mut app);
    assert_eq!(app.active_panel().path, temp.path(), "not met");
    run(&mut app, "if exist su* cd sub");
    finish_waiting(&mut app);
    assert_eq!(app.active_panel().path, sub);
    run(&mut app, "if not defined NC_NO_SUCH_VARIABLE cd ..");
    finish_waiting(&mut app);
    assert_eq!(app.active_panel().path, temp.path());
}

#[test]
fn cd_takes_variables_and_the_home_folder_of_the_settings() {
    let temp = tempfile::tempdir().unwrap();
    let (home, sub) = (
        temp.path().join("home"),
        temp.path().join("home").join("sub"),
    );
    std::fs::create_dir_all(&sub).unwrap();
    let mut app = app_in(temp.path());
    app.config.command_line.home_folder = "%NC_HOME%".to_string();
    app.terminal
        .environment
        .set("NC_HOME", &home.to_string_lossy());

    run(&mut app, "cd %NC_HOME%\\sub");
    assert_eq!(app.active_panel().path, sub);
    run(&mut app, "cd ~");
    assert_eq!(app.active_panel().path, home);
    run(&mut app, "cd ..");
    run(&mut app, "cd ~\\sub");
    assert_eq!(app.active_panel().path, sub);

    std::fs::create_dir(sub.join("~")).unwrap();
    app.active_panel_mut().reload();
    let listed = tick_until(&mut app, |app| {
        (app.active_panel().entries.iter()).any(|entry| entry.name == "~")
    });
    assert!(listed);
    run(&mut app, "cd ~");
    assert_eq!(
        app.active_panel().path,
        sub.join("~"),
        "a folder of that name"
    );
    app.config.command_line.use_home_folder = false;
    run(&mut app, "cd ..");
    run(&mut app, "cd ~");
    assert_eq!(app.active_panel().path, sub.join("~"));
}

#[test]
fn the_user_screen_shows_the_command_lines_own_prompt() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_in(temp.path());
    app.config.command_line.use_prompt_format = true;
    app.config.command_line.prompt_format = "own$g".to_string();
    run(&mut app, "cd .");
    let shown = tick_until(&mut app, |app| screen_text(app).contains("own>cd ."));
    assert!(shown, "{}", screen_text(&app));
}

#[test]
fn an_at_sign_carries_the_line_out_without_showing_it() {
    let temp = tempfile::tempdir().unwrap();
    let mut app = app_in(temp.path());
    run(&mut app, "@set NC_QUIET=1");
    assert_eq!(
        app.terminal.environment.get("NC_QUIET").as_deref(),
        Some("1")
    );
    assert!(app.terminal.user_screen.is_none(), "not even opened");
    assert_eq!(app.commands().last(), Some("@set NC_QUIET=1"), "as typed");
}
