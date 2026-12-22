use std::collections::HashMap;

use super::*;

fn load(pairs: &[(&str, &str)]) -> Config {
    let map: HashMap<String, String> = (pairs.iter())
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();
    Config::load(&|key| map.get(key).cloned())
}

#[test]
fn the_defaults_are_picture_views() {
    let config = load(&[]);
    assert!(config.hook_enter);
    // F3 is the pictures' at first, unlike PictureView (U15a).
    assert!(config.hook_view);
    assert!(config.hook_quick);
    assert_eq!(config.prefix, "pic");
    assert!(config.is_ignored(Path::new("a.ZIP")));
    assert!(config.is_ignored(Path::new("c:/x/readme.txt")));
    assert!(!config.is_ignored(Path::new("a.png")));
    assert!(!config.is_ignored(Path::new("noext")));
}

#[test]
fn the_settings_are_read_by_their_names() {
    let config = load(&[
        ("HookArc", "0"),
        ("HookView", "0"),
        ("HookQuickView", "0"),
        ("Prefix", " img: "),
        ("IgnoredExtList", "*.Raw; .psd ,"),
    ]);
    assert!(!config.hook_enter);
    assert!(!config.hook_view);
    assert!(!config.hook_quick);
    assert_eq!(config.prefix, "img");
    assert_eq!(config.ignored, vec!["raw".to_string(), "psd".to_string()]);
    assert!(config.is_ignored(Path::new("a.PSD")));
    assert!(!config.is_ignored(Path::new("a.zip")));
}

#[test]
fn the_window_settings_are_read_by_picture_views_names() {
    let config = load(&[
        ("DisabledFormats", "gif, nope,WEBP"),
        ("AutoCachingRP", "0"),
        ("FullScreenStartup", "1"),
        ("LoopJump", "1"),
        ("MarkBySpace", "1"),
        ("FreePosition", "1"),
        ("AutoZoom", "0"),
        ("AutoZoomMinFlag", "1"),
        ("AutoZoomMin", "25%"),
        ("AutoZoomMaxFlag", "1"),
        ("AutoZoomMax", "0"),
        ("KeepPanCorner", "1"),
        ("MouseZoomMode", "0"),
        ("TitleTemplate", "\\N"),
        ("QViewTemplate2", ""),
    ]);
    assert_eq!(config.off, vec!["GIF".to_string(), "WEBP".to_string()]);
    assert!(config.is_off("GIF"));
    assert!(!config.is_off("PNG"));
    assert!(!config.ahead);
    assert!(config.full_screen && config.loop_jump && config.mark_by_space);
    assert!(config.free_position);
    assert!(!config.auto_zoom);
    assert_eq!((config.zoom_min, config.zoom_max), (Some(25), Some(100)));
    assert_eq!(config.keep, Keep::Edges);
    assert_eq!(config.mouse_zoom, MouseZoom::ToCenter);
    assert_eq!(config.title, "\\N");
    assert_eq!(config.quick[1], "");
    assert_eq!(config.quick[0], QUICK[0]);
}

#[test]
fn the_zoom_kept_and_the_mouse_zoom_by_their_numbers() {
    assert_eq!(load(&[]).keep, Keep::Center);
    assert_eq!(load(&[("KeepPanCorner", "2")]).keep, Keep::Zoom);
    assert_eq!(load(&[("KeepZoomBetweenFiles", "0")]).keep, Keep::Nothing);
    assert_eq!(load(&[]).mouse_zoom, MouseZoom::HoldPoint);
    assert_eq!(
        load(&[("MouseZoomMode", "1")]).mouse_zoom,
        MouseZoom::CenterPoint
    );
    assert_eq!(load(&[("TitleTemplate", "")]).title, TITLE);
}

#[test]
fn the_display_module_by_its_number() {
    assert_eq!(load(&[]).display, Display::Auto);
    assert_eq!(load(&[("DisplayModule", "1")]).display, Display::Cells);
    assert_eq!(load(&[("DisplayModule", "2")]).display, Display::Sixel);
    assert_eq!(load(&[("DisplayModule", "3")]).display, Display::Kitty);
    assert_eq!(load(&[("DisplayModule", "4")]).display, Display::Window);
    assert_eq!(load(&[("DisplayModule", "9")]).display, Display::Auto);
}

#[test]
fn saved_settings_read_back_the_same() {
    let displays = [
        Display::Auto,
        Display::Cells,
        Display::Sixel,
        Display::Kitty,
    ];
    for (keep, display) in [Keep::Nothing, Keep::Center, Keep::Edges, Keep::Zoom]
        .into_iter()
        .zip(displays)
    {
        let config = Config {
            display,
            hook_view: true,
            prefix: "img".to_string(),
            ignored: vec!["zip".to_string()],
            off: vec!["TGA".to_string()],
            ahead: false,
            loop_jump: true,
            zoom_min: Some(10),
            keep,
            mouse_zoom: MouseZoom::CenterPoint,
            title: "t".to_string(),
            quick: ["1".to_string(), "2".to_string(), "3".to_string()],
            ..Config::default()
        };
        let mut saved = std::collections::HashMap::new();
        config.save(&mut |key, value| {
            saved.insert(key.to_string(), value.to_string());
        });
        assert_eq!(Config::load(&|key| saved.get(key).cloned()), config);
    }
}

#[test]
fn an_empty_prefix_keeps_the_default() {
    assert_eq!(load(&[("Prefix", " ")]).prefix, "pic");
    assert_eq!(
        load(&[("IgnoredExtList", "")]).ignored,
        Vec::<String>::new()
    );
}
