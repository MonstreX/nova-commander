use super::*;

fn words(list: &[&str]) -> Vec<String> {
    list.iter().map(|word| (*word).to_string()).collect()
}

#[test]
fn the_users_terminal_comes_first_with_its_words_and_dash_e() {
    let list = candidates(Some("kitty  --single-instance"));
    assert_eq!(list[0], words(&["kitty", "--single-instance", "-e"]));
    assert_eq!(list[1], words(&["x-terminal-emulator", "-e"]));
    assert_eq!(list.len(), EMULATORS.len() + 1);
}

#[test]
fn without_the_users_terminal_debians_choice_is_first() {
    for user in [None, Some(""), Some("   ")] {
        let list = candidates(user);
        assert_eq!(list.len(), EMULATORS.len(), "{user:?}");
        assert_eq!(list[0], words(&["x-terminal-emulator", "-e"]));
    }
    let list = candidates(None);
    assert!(list.contains(&words(&["gnome-terminal", "--"])));
    assert!(list.contains(&words(&["xfce4-terminal", "-x"])));
    assert_eq!(list.last(), Some(&words(&["xterm", "-e"])));
}

#[test]
fn an_emulator_that_fails_at_once_or_is_missing_does_not_show() {
    let nothing: [OsString; 0] = [];
    assert!(!shows(&words(&["false"]), &nothing));
    assert!(!shows(&words(&["nc-no-such-terminal-emulator"]), &nothing));
    assert!(!shows(&[], &nothing));
}

#[test]
fn an_emulator_that_succeeds_or_keeps_running_shows() {
    assert!(shows(&words(&["true"]), &[]));
    let line = [OsString::from("-c"), OsString::from("sleep 3")];
    assert!(shows(&words(&["sh"]), &line));
}
