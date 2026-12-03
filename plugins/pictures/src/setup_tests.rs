use super::*;

/// The values a dialog of `items` closes with untouched.
fn values(items: &[DialogItem]) -> Vec<Value> {
    items
        .iter()
        .map(|item| Value {
            state: item.state,
            text: item.text.clone(),
        })
        .collect()
}

fn changed() -> Config {
    Config {
        hook_enter: false,
        hook_view: true,
        prefix: "img".to_string(),
        ahead: false,
        full_screen: true,
        loop_jump: true,
        mark_by_space: true,
        free_position: true,
        ignored: vec!["zip".to_string(), "txt".to_string()],
        off: vec!["GIF".to_string(), "WEBP".to_string()],
        auto_zoom: false,
        zoom_min: Some(25),
        zoom_max: Some(400),
        keep: Keep::Edges,
        mouse_zoom: MouseZoom::CenterPoint,
        display: Display::Sixel,
        title: "\\N".to_string(),
        quick: ["a".to_string(), String::new(), "#c".to_string()],
        ..Config::default()
    }
}

#[test]
fn every_page_reads_back_what_it_shows() {
    let config = changed();
    for page in PAGES {
        let items = page.items(&config);
        assert_eq!(
            page.read(&Config::default(), &values(&items)).is_off("GIF"),
            page == Page::Types
        );
    }
    let read = |page: Page| page.read(&Config::default(), &values(&page.items(&config)));
    let main = read(Page::Main);
    assert_eq!(
        (
            main.hook_enter,
            main.hook_view,
            main.hook_quick,
            main.prefix.as_str()
        ),
        (false, true, true, "img")
    );
    assert_eq!(
        (
            main.ahead,
            main.full_screen,
            main.loop_jump,
            main.mark_by_space,
            main.free_position
        ),
        (false, true, true, true, true)
    );
    let types = read(Page::Types);
    assert_eq!(types.ignored, config.ignored);
    assert_eq!(types.off, config.off);
    let misc = read(Page::Misc);
    assert_eq!(
        (misc.auto_zoom, misc.zoom_min, misc.zoom_max),
        (false, Some(25), Some(400))
    );
    assert_eq!(
        (misc.keep, misc.mouse_zoom),
        (Keep::Edges, MouseZoom::CenterPoint)
    );
    let osd = read(Page::Osd);
    assert_eq!(osd.title, "\\N");
    assert_eq!(osd.quick, config.quick);
}

/// U7c: each display module's radio reads back as that module, the console's window the last.
#[test]
fn the_display_modules_read_back() {
    let read = |display: Display| {
        let config = Config {
            display,
            ..Config::default()
        };
        let items = Page::Main.items(&config);
        Page::Main.read(&Config::default(), &values(&items)).display
    };
    assert_eq!(read(Display::Window), Display::Window);
    assert_eq!(read(Display::Kitty), Display::Kitty);
    assert_eq!(read(Display::Sixel), Display::Sixel);
    assert_eq!(read(Display::Cells), Display::Cells);
    assert_eq!(read(Display::Auto), Display::Auto);
}

#[test]
fn the_zoom_kept_and_the_mouse_zoom_by_the_radios() {
    let mut config = changed();
    config.keep = Keep::Nothing;
    config.mouse_zoom = MouseZoom::ToCenter;
    let items = Page::Misc.items(&config);
    let misc = Page::Misc.read(&Config::default(), &values(&items));
    assert_eq!(misc.keep, Keep::Nothing);
    assert_eq!(misc.mouse_zoom, MouseZoom::ToCenter);
    config.keep = Keep::Zoom;
    config.mouse_zoom = MouseZoom::HoldPoint;
    config.zoom_min = None;
    let items = Page::Misc.items(&config);
    let misc = Page::Misc.read(&Config::default(), &values(&items));
    assert_eq!(misc.keep, Keep::Zoom);
    assert_eq!(misc.mouse_zoom, MouseZoom::HoldPoint);
    assert_eq!(misc.zoom_min, None);
}

#[test]
fn an_empty_prefix_or_title_keeps_the_old_one() {
    let config = changed();
    let mut shown = values(&Page::Main.items(&Config::default()));
    shown[1].text = " : ".to_string();
    assert_eq!(Page::Main.read(&config, &shown).prefix, "img");
    let mut shown = values(&Page::Osd.items(&Config::default()));
    shown[1].text = String::new();
    assert_eq!(Page::Osd.read(&config, &shown).title, "\\N");
}

#[test]
fn a_bound_typed_wrong_is_100_and_kept_in_range() {
    let mut shown = values(&Page::Misc.items(&changed()));
    shown[2].text = "abc".to_string();
    shown[5].text = "99999%".to_string();
    let misc = Page::Misc.read(&Config::default(), &shown);
    assert_eq!((misc.zoom_min, misc.zoom_max), (Some(100), Some(10_000)));
}

#[test]
fn reset_puts_the_defaults_back_in_its_page() {
    let config = changed();
    let types = Page::Types.reset(&config);
    assert_eq!(types.ignored, Config::default().ignored);
    assert!(types.off.is_empty());
    assert_eq!(types.title, "\\N");
    let osd = Page::Osd.reset(&config);
    assert_eq!(osd.title, config::TITLE);
    assert_eq!(osd.quick, config::QUICK.map(str::to_string));
    assert_eq!(osd.off, config.off);
    assert!(Page::Types.resets());
    assert!(!Page::Main.resets());
}

#[test]
fn the_buttons_close_the_pages() {
    let items = Page::Main.items(&Config::default());
    assert_eq!(
        items.last().map(|item| item.kind),
        Some(nc_plugin_sdk::ItemKind::Button)
    );
    let osd = Page::Osd.items(&Config::default());
    assert_eq!(osd.len(), 9 + 4);
    assert!(Page::Osd.title().contains("OSD"));
}
