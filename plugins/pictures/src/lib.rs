//! Pictures (FAR's PictureView, U6): a picture in a window of the plugin's own (API 17, ADR-0038),
//! drawn in character cells - fitted, filling the screen, at 100% or zoomed, scrolled, a TIFF's pages
//! and an animation's frames. Opened by Enter / Ctrl+PgDn on a picture, by F3 when its setting says
//! so, from the plugin commands menu (F11), the command line (`pic:file`); the quick view (Ctrl+Q)
//! shows it fitted. A picture of an archive's panel is copied to the disk first (`fetch`).

pub mod browse;
pub mod config;
pub mod copy;
pub mod decode;
pub mod fetch;
pub mod files;
pub mod ico;
pub mod keys;
pub mod loader;
pub mod osd;
pub mod pages;
pub mod pixels;
pub mod raw;
pub mod render;
pub mod setup;
pub mod template;
pub mod view;
pub mod window;

use std::path::{Path, PathBuf};

use nc_plugin_sdk::{
    Error, Frame, Host, Info, KeyAnswer, OpenHow, Plugin, Viewed, Which, export_plugin, msg,
};

use config::Config;
use loader::State;
use view::View;

/// The plugin.
pub struct Pictures {
    host: Host,
    /// The quick view's picture: its file and state.
    quick: Option<(PathBuf, State)>,
}

impl Pictures {
    fn config(&self) -> Config {
        Config::load(&|key| self.host.setting(key))
    }

    /// `name` in `folder` when it has none of its own.
    fn full(name: &str, folder: Option<&Path>) -> PathBuf {
        let path = PathBuf::from(name.trim().trim_matches('"'));
        match folder {
            Some(folder) if path.is_relative() => folder.join(path),
            _ => path,
        }
    }
}

impl Drop for Pictures {
    fn drop(&mut self) {
        loader::end();
    }
}

impl Plugin for Pictures {
    fn new(host: Host) -> Self {
        Self { host, quick: None }
    }

    fn info(&self) -> Info {
        Info {
            title: "Pictures".to_string(),
            description: "Pictures shown in the console: zoomed, scrolled, paged and animated"
                .to_string(),
            author: "after PictureView by Skakov Pavel and Maximus5".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
        }
    }

    fn commands(&self) -> Vec<String> {
        vec![msg!(Title, "Pictures").text().to_string()]
    }

    /// F11: the panel's current file; one of a plugin's panel by Ctrl+PgDn, which copies it first, as
    /// PictureView posts it.
    fn run_command(&mut self, _index: usize) -> Result<Option<String>, String> {
        let Some(panel) = self.host.panel(Which::Active) else {
            return Ok(None);
        };
        let items = self.host.panel_items(Which::Active);
        let Some(item) = items.get(panel.current).filter(|item| !item.folder) else {
            return Ok(None);
        };
        let path = match &item.path {
            Some(path) => PathBuf::from(path),
            None if panel.plugin.is_none() => Path::new(&panel.folder).join(&item.name),
            None => {
                if self.config().hook_enter {
                    self.host.post_keys("Ctrl+PgDn");
                }
                return Ok(None);
            }
        };
        fetch::show(&self.host, &path);
        Ok(None)
    }

    fn config_items(&self) -> Vec<String> {
        vec![msg!(Title, "Pictures").text().to_string()]
    }

    fn configure(&mut self, _index: usize) -> bool {
        setup::configure(&self.host).is_some()
    }

    fn prefixes(&self) -> Vec<String> {
        vec![self.config().prefix]
    }

    /// Enter and Ctrl+PgDn on any file (PictureView's `OpenFilePlugin`): its bytes tell.
    fn file_masks(&self) -> Vec<String> {
        if self.config().hook_enter {
            vec!["*".to_string()]
        } else {
            Vec::new()
        }
    }

    fn view_masks(&self) -> Vec<String> {
        vec![config::PICTURES.to_string()]
    }

    fn open_command(
        &mut self,
        _prefix: &str,
        command: &str,
        folder: Option<&Path>,
    ) -> Result<KeyAnswer, Error> {
        if !command.trim().is_empty() {
            fetch::show(&self.host, &Self::full(command, folder));
        }
        Ok(KeyAnswer::default())
    }

    fn open_file(
        &mut self,
        path: &Path,
        how: OpenHow,
        _folder: Option<&Path>,
    ) -> Result<KeyAnswer, Error> {
        let config = self.config();
        let hooked = match how {
            OpenHow::Enter | OpenHow::PgDn => config.hook_enter,
            OpenHow::View => config.hook_view,
            _ => false,
        };
        if !hooked || !browse::is_picture(&config, path) {
            return Ok(KeyAnswer::pass());
        }
        fetch::show(&self.host, path);
        Ok(KeyAnswer::default())
    }

    /// The quick view: the picture fitted in its area, decoded on its own thread meanwhile, the
    /// quick view's template lines under it.
    fn quick_view(&mut self, path: &Path, frame: &mut Frame<'_>) -> Viewed {
        let config = self.config();
        if self.quick.as_ref().is_none_or(|(file, _)| file != path) {
            if !config.hook_quick || !browse::is_picture(&config, path) {
                self.quick = None;
                return Viewed::Pass;
            }
            self.quick = Some((path.to_path_buf(), State::start(path.to_path_buf(), 0)));
        }
        let Some((_, state)) = self.quick.as_mut() else {
            return Viewed::Pass;
        };
        state.poll();
        let state = &*state;
        self.host.colors(&render::COLORS);
        let Some(first) = (match state {
            State::Loading(_, started) => {
                // U8c: a big picture takes a while; the quick view says so meanwhile.
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let seconds = started.elapsed().as_secs();
                let text = msg!(Decoding, "Decoding {0}... {1} s").fill(&[&name, &seconds]);
                osd::draw_centered(frame, &text);
                return Viewed::DrawnMore;
            }
            State::Failed(_) => return Viewed::Pass,
            State::Ready(picture) | State::Rough(picture, _) => picture.frames.first(),
        }) else {
            return Viewed::Pass;
        };
        let rows = frame.height - osd::quick_rows(frame.height);
        let view = View {
            area: (u32::from(frame.width), u32::from(rows) * 2),
            ..View::default()
        };
        render::draw(first, &view, frame, 0, rows);
        // U8b: in the terminal's real pixels where it draws them, as PictureView's quick view.
        if let pixels::Mode::Pixels { cell, protocol, .. } =
            pixels::Mode::of(config.display, frame.graphics, None)
        {
            let area = (u32::from(frame.width) * cell.0, u32::from(rows) * cell.1);
            let fine = View { area, ..view };
            if let Some(mut shown) = pixels::picture(first, &fine, cell, (frame.width, rows), 0) {
                // Review U8: the decoding's time in the key, so a file decoded anew (rewritten while
                // away) is never shown by the painter's escapes kept for the old one.
                let decoded = state.picture().map_or((0, 0), |p| (p.millis, p.page));
                // Review of U11: the frame's size too, a RAW's preview and full picture told apart.
                let size = (first.width, first.height);
                shown.key = pixels::key_of(&(path, frame.width, rows, cell, decoded, size));
                shown.protocol = protocol;
                frame.picture(shown);
            }
        }
        let zoom = view.percent((first.width, first.height));
        let facts = osd::facts_of(path, state, zoom, None);
        osd::draw_quick(frame, &config.quick, &facts);
        // U11c: a RAW's preview shown, asked again till its full picture comes.
        if matches!(state, State::Rough(..)) {
            Viewed::DrawnMore
        } else {
            Viewed::Drawn
        }
    }
}

export_plugin!(Pictures);
