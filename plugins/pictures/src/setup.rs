//! PictureView's configuration (`Configure.cpp`): its tabs as a menu of pages - Main (the actions taken
//! and the prefix, the neighbours decoded ahead, full screen, loop jumping, marks by Space, free
//! positioning), Types (the ignored extensions, the formats turned off), Misc (the zoom on a picture's
//! load and its bounds, the zoom kept between pictures, the mouse's zoom) and OSD (the title's and the
//! quick view's templates); Reset puts PictureView's defaults in the page. Options > Plugins
//! configuration and F9 in the window.

use nc_plugin_sdk::{Dialog, DialogItem, Host, Menu, MenuItem, Value, msg};

use crate::config::{self, Config, Display, FORMATS, Keep, MouseZoom};

/// A page of the settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Main,
    Types,
    Misc,
    Osd,
}

const PAGES: [Page; 4] = [Page::Main, Page::Types, Page::Misc, Page::Osd];

impl Page {
    fn title(self) -> String {
        match self {
            Self::Main => msg!(TabMain, "&1 Main"),
            Self::Types => msg!(TabTypes, "&2 Types"),
            Self::Misc => msg!(TabMisc, "&3 Misc"),
            Self::Osd => msg!(TabOsd, "&4 OSD"),
        }
        .text()
        .to_string()
    }

    /// Whether the page has Reset.
    fn resets(self) -> bool {
        matches!(self, Self::Types | Self::Osd)
    }

    /// The page's items for `config`, its buttons last.
    pub fn items(self, config: &Config) -> Vec<DialogItem> {
        let mut items = match self {
            Self::Main => main_items(config),
            Self::Types => types_items(config),
            Self::Misc => misc_items(config),
            Self::Osd => osd_items(config),
        };
        items.push(DialogItem::separator());
        items.push(
            DialogItem::button(msg!(Ok, "OK").text())
                .center_group()
                .default_button(),
        );
        if self.resets() {
            items.push(
                DialogItem::button(msg!(Reset, "Reset").text())
                    .center_group()
                    .same_row(),
            );
        }
        items.push(
            DialogItem::button(msg!(Cancel, "Cancel").text())
                .center_group()
                .same_row(),
        );
        items
    }

    /// `config` with the page's values read.
    pub fn read(self, config: &Config, values: &[Value]) -> Config {
        let value = |at: usize| values.get(at).cloned().unwrap_or_default();
        let mut config = config.clone();
        match self {
            Self::Main => read_main(&mut config, &value),
            Self::Types => read_types(&mut config, &value),
            Self::Misc => read_misc(&mut config, &value),
            Self::Osd => read_osd(&mut config, &value),
        }
        config
    }

    /// The page's values put back to PictureView's defaults.
    fn reset(self, config: &Config) -> Config {
        let defaults = Config::default();
        let mut config = config.clone();
        if self == Self::Types {
            config.ignored = defaults.ignored;
            config.off = defaults.off;
        } else {
            config.title = defaults.title;
            config.quick = defaults.quick;
        }
        config
    }
}

fn main_items(c: &Config) -> Vec<DialogItem> {
    vec![
        DialogItem::text(msg!(Actions, "Process actions, prefix:").text()),
        DialogItem::edit(&c.prefix).width(12).same_row(),
        DialogItem::check(msg!(HookEnter, "Ente&r archive").text(), c.hook_enter),
        DialogItem::check(msg!(HookQuick, "&QuickView").text(), c.hook_quick).same_row(),
        DialogItem::check(msg!(HookView, "&View").text(), c.hook_view).same_row(),
        DialogItem::separator(),
        DialogItem::text(msg!(Ahead, "Advance decoding of neighbor images:").text()),
        DialogItem::check(msg!(AheadReal, "In real panel&s").text(), c.ahead).same_row(),
        DialogItem::separator(),
        DialogItem::text(msg!(Misc, "Miscellaneous settings:").text()),
        DialogItem::check(
            msg!(FullStart, "&Fullscreen on startup").text(),
            c.full_screen,
        ),
        DialogItem::check(msg!(LoopJump, "Loop &jumping").text(), c.loop_jump),
        DialogItem::check(msg!(MarkSpace, "&Mark by Space").text(), c.mark_by_space),
        DialogItem::check(msg!(FreePos, "Free positionin&g").text(), c.free_position),
        DialogItem::separator(),
        DialogItem::text(msg!(DisplayBy, "Display module:").text()),
        DialogItem::radio(
            msg!(DisplayAuto, "&Auto").text(),
            c.display == Display::Auto,
        )
        .group(),
        DialogItem::radio(
            msg!(DisplayCells, "&Cells").text(),
            c.display == Display::Cells,
        )
        .same_row(),
        DialogItem::radio("Si&xel", c.display == Display::Sixel).same_row(),
        DialogItem::radio("&Kitty", c.display == Display::Kitty).same_row(),
        DialogItem::radio(
            msg!(DisplayWindow, "&Window").text(),
            c.display == Display::Window,
        )
        .same_row(),
    ]
}

fn read_main(c: &mut Config, value: &dyn Fn(usize) -> Value) {
    let prefix = value(1).text.trim().trim_end_matches(':').to_string();
    if !prefix.is_empty() {
        c.prefix = prefix;
    }
    c.hook_enter = value(2).checked();
    c.hook_quick = value(3).checked();
    c.hook_view = value(4).checked();
    c.ahead = value(7).checked();
    c.full_screen = value(10).checked();
    c.loop_jump = value(11).checked();
    c.mark_by_space = value(12).checked();
    c.free_position = value(13).checked();
    c.display = if value(17).checked() {
        Display::Cells
    } else if value(18).checked() {
        Display::Sixel
    } else if value(19).checked() {
        Display::Kitty
    } else if value(20).checked() {
        Display::Window
    } else {
        Display::Auto
    };
}

/// The formats' check boxes start here, five a row.
const FORMATS_AT: usize = 3;

fn types_items(c: &Config) -> Vec<DialogItem> {
    let mut items = vec![
        DialogItem::text(msg!(Ignored, "Ignored &extensions (comma-separated)").text()),
        DialogItem::edit(&c.ignored.join(",")).width(60),
        DialogItem::text(msg!(Formats, "Formats read:").text()),
    ];
    for (at, name) in FORMATS.iter().enumerate() {
        let check = DialogItem::check(name, !c.is_off(name));
        items.push(if at % 5 == 0 { check } else { check.same_row() });
    }
    items
}

fn read_types(c: &mut Config, value: &dyn Fn(usize) -> Value) {
    c.ignored = config::list_of(&value(1).text);
    c.off = (FORMATS.iter().enumerate())
        .filter(|(at, _)| !value(FORMATS_AT + at).checked())
        .map(|(_, name)| (*name).to_string())
        .collect();
}

fn misc_items(c: &Config) -> Vec<DialogItem> {
    let bound = |on: Option<u32>| on.unwrap_or(100).to_string();
    let keep = c.keep != Keep::Nothing;
    vec![
        DialogItem::check(
            msg!(AutoSize, "&Autosize on image load").text(),
            c.auto_zoom,
        ),
        DialogItem::check(msg!(MinSize, "Mi&nimal size:").text(), c.zoom_min.is_some()),
        DialogItem::edit(&bound(c.zoom_min)).width(6).same_row(),
        DialogItem::text("%").same_row(),
        DialogItem::check(msg!(MaxSize, "Ma&ximal size:").text(), c.zoom_max.is_some()),
        DialogItem::edit(&bound(c.zoom_max)).width(6).same_row(),
        DialogItem::text("%").same_row(),
        DialogItem::separator(),
        DialogItem::check(
            msg!(KeepZoom, "Keep zoom and pos between pictures").text(),
            keep,
        ),
        DialogItem::radio(
            msg!(KeepCenter, "From image &center").text(),
            c.keep == Keep::Center,
        )
        .group(),
        DialogItem::radio(
            msg!(KeepEdges, "From image &edges").text(),
            c.keep == Keep::Edges,
        )
        .same_row(),
        DialogItem::radio(
            msg!(KeepOnly, "Keep &zoom only").text(),
            c.keep == Keep::Zoom,
        )
        .same_row(),
        DialogItem::separator(),
        DialogItem::text(msg!(MouseZoom, "Mouse zoom mode:").text()),
        DialogItem::radio(
            msg!(ToCenter, "T&o center of current view").text(),
            c.mouse_zoom == MouseZoom::ToCenter,
        )
        .group(),
        DialogItem::radio(
            msg!(CenterPoint, "C&enter point under cursor").text(),
            c.mouse_zoom == MouseZoom::CenterPoint,
        ),
        DialogItem::radio(
            msg!(HoldPoint, "&Hold point under cursor").text(),
            c.mouse_zoom == MouseZoom::HoldPoint,
        ),
    ]
}

fn read_misc(c: &mut Config, value: &dyn Fn(usize) -> Value) {
    let bound = |on: usize, at: usize| {
        let text = value(at).text;
        let number = text.trim().trim_end_matches('%').parse::<u32>().ok();
        value(on)
            .checked()
            .then(|| number.unwrap_or(100).clamp(1, 10_000))
    };
    c.auto_zoom = value(0).checked();
    c.zoom_min = bound(1, 2);
    c.zoom_max = bound(4, 5);
    c.keep = if !value(8).checked() {
        Keep::Nothing
    } else if value(10).checked() {
        Keep::Edges
    } else if value(11).checked() {
        Keep::Zoom
    } else {
        Keep::Center
    };
    c.mouse_zoom = if value(14).checked() {
        MouseZoom::ToCenter
    } else if value(15).checked() {
        MouseZoom::CenterPoint
    } else {
        MouseZoom::HoldPoint
    };
}

fn osd_items(c: &Config) -> Vec<DialogItem> {
    let labels = [
        msg!(Line1, "&Line 1:").text().to_string(),
        msg!(Line2, "L&ine 2:").text().to_string(),
        msg!(Line3, "Li&ne 3:").text().to_string(),
    ];
    let mut items = vec![
        DialogItem::text(msg!(TitleTemplate, "&Title template").text()),
        DialogItem::edit(&c.title).width(66),
        DialogItem::text(msg!(QuickTemplate, "QView template").text()),
    ];
    for (label, line) in labels.iter().zip(&c.quick) {
        items.push(DialogItem::text(label));
        items.push(DialogItem::edit(line).width(58).same_row());
    }
    items
}

fn read_osd(c: &mut Config, value: &dyn Fn(usize) -> Value) {
    let title = value(1).text;
    if !title.is_empty() {
        c.title = title;
    }
    for (at, line) in c.quick.iter_mut().enumerate() {
        *line = value(4 + at * 2).text;
    }
}

/// How a page's dialog ended.
enum Ended {
    Saved(Config),
    Reset,
    Cancelled,
}

/// The page's dialog for `config`.
fn page_dialog(host: &Host, page: Page, config: &Config) -> Ended {
    let items = page.items(config);
    let ok = items.len() - if page.resets() { 3 } else { 2 };
    let dialog = Dialog::new(msg!(Title, "Pictures").text(), items).help("Config");
    let closed = host.dialog(&dialog);
    match closed.button {
        Some(button) if button == ok => Ended::Saved(page.read(config, &closed.values)),
        Some(button) if page.resets() && button == ok + 1 => Ended::Reset,
        _ => Ended::Cancelled,
    }
}

/// The settings' pages until Esc; the settings as saved, `None` when nothing was.
pub fn configure(host: &Host) -> Option<Config> {
    let mut config = Config::load(&|key| host.setting(key));
    let mut saved = false;
    let mut selected = 0;
    loop {
        let items = PAGES
            .iter()
            .map(|page| MenuItem::new(&page.title()))
            .collect();
        let menu = Menu::new(msg!(Title, "Pictures").text(), items)
            .selected(selected)
            .help("Config");
        let chosen = host.menu(&menu).and_then(|chosen| chosen.item);
        let Some(page) = chosen.and_then(|at| PAGES.get(at).copied()) else {
            return saved.then_some(config);
        };
        selected = chosen.unwrap_or(0);
        let mut shown = config.clone();
        loop {
            match page_dialog(host, page, &shown) {
                Ended::Saved(new) => {
                    new.save(&mut |key, value| host.set_setting(key, value));
                    config = new;
                    saved = true;
                    break;
                }
                Ended::Reset => shown = page.reset(&shown),
                Ended::Cancelled => break,
            }
        }
    }
}

#[cfg(test)]
#[path = "setup_tests.rs"]
mod tests;
