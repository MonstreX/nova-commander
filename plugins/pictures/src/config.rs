//! The plugin's settings under PictureView's value names: where it comes in (Enter / Ctrl+PgDn on a
//! file, F3, the quick view, the command line's prefix), the extensions it never looks at, the formats
//! turned off, the neighbours decoded ahead, the window's ways (full screen, loop jumping, marks by
//! Space, free positioning), the zoom on a picture's load and between pictures, the mouse's zoom, and
//! the title's and the quick view's templates.

use std::path::Path;

/// PictureView's ignored extensions (`DEFAULT_INGORED_EXT`).
pub const IGNORED: &str = "7z,aif,aifc,aiff,ape,arj,asf,au,avi,bat,bbs,bz2,bzip2,cab,cmd,deb,dll,dmg,exe,flv,gz,gzip,hfs,ion,iso,jar,lha,lnk,lzh,lzma,lzma86,m1v,m2v,mid,midi,mkv,mp2,mp3,mp4,mpe,mpeg,mpeg4,mpg,msi,ogg,rmi,rpm,snd,swm,tar,taz,tbz,tbz2,tgz,tpz,txt,vob,wav,wim,wm,wma,wmd,wmv,wv,xar,z,zip";

/// The extensions of the formats the decoders read: F3's and the quick view's masks.
pub const PICTURES: &str = "*.bmp,*.dib,*.dds,*.exr,*.ff,*.gif,*.hdr,*.ico,*.jpg,*.jpeg,*.jpe,*.jfif,*.png,*.apng,*.pbm,*.pgm,*.ppm,*.pnm,*.pam,*.qoi,*.tga,*.tif,*.tiff,*.webp,*.3fr,*.arw,*.cr2,*.cr3,*.crw,*.dcr,*.dng,*.erf,*.iiq,*.kdc,*.mef,*.mos,*.mrw,*.nef,*.nrw,*.orf,*.pef,*.raf,*.raw,*.rw2,*.rwl,*.sr2,*.srf,*.srw,*.x3f";

/// Whether the file name at `path` has an extension of [`PICTURES`].
pub fn is_named_picture(path: &Path) -> bool {
    let Some(extension) = path.extension().and_then(|ext| ext.to_str()) else {
        return false;
    };
    (PICTURES.split(','))
        .filter_map(|mask| mask.strip_prefix("*."))
        .any(|known| known.eq_ignore_ascii_case(extension))
}

/// The formats the decoders read, by the names the title shows (U10c: a camera's RAW last).
pub const FORMATS: [&str; 15] = [
    "BMP", "DDS", "OPENEXR", "FARBFELD", "GIF", "HDR", "ICO", "JPEG", "PNG", "PNM", "QOI", "TGA",
    "TIFF", "WEBP", "RAW",
];

/// PictureView's default title template, its decoder and display parts ours.
pub const TITLE: &str = "\\{S* \\}\\NL12\\{t  <\\D>\\}\\{w  \\W\u{d7}\\H\u{d7}\\Bb\\}\\{T [\\W0\u{d7}\\H0]   \\Z%\\{I   \\I\\}\\{P   [\\P]\\}   (\\D\\{F:\\F\\}\\{C:[\\C]\\}:\\R)  \\E=\\Tms\\} - Pictures";
/// Its quick view lines: `$` first centres one, `#` puts it to the right.
pub const QUICK: [&str; 3] = [
    "$ Pictures: \\NL24 ",
    " \\W\u{d7}\\H\u{d7}\\Bb  \\Z%\\{P  [\\P]\\}  (\\D\\{F:\\F\\}\\{C:[\\C]\\})",
    "#\\{T\\E=\\Tms\\}",
];

/// What stays as the next picture comes (PictureView's "Keep zoom and pos between pictures").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    /// Nothing: the zoom on a picture's load.
    Nothing,
    /// The zoom and the place from the picture's centre.
    Center,
    /// The zoom and the place from its edges.
    Edges,
    /// The zoom only.
    Zoom,
}

/// What the window draws the picture by (PictureView's display module, `DisplayModule` here): the
/// terminal's pixels when the program found it draws them, else cells; or one named.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Display {
    Auto,
    Cells,
    Sixel,
    Kitty,
    /// A window of the program's own over the classic console (PictureView's own way).
    Window,
}

/// Where the mouse's wheel zooms (PictureView's `MouseZoomMode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseZoom {
    /// About the screen's centre.
    ToCenter,
    /// The point under the cursor brought to the centre.
    CenterPoint,
    /// The point under the cursor kept under it.
    HoldPoint,
}

/// The settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// Enter and Ctrl+PgDn on a file (PictureView's "Enter archive", `HookArc`).
    pub hook_enter: bool,
    /// F3 (`HookView`).
    pub hook_view: bool,
    /// The quick view (`HookQuickView`).
    pub hook_quick: bool,
    /// The command line's prefix, without the colon (`Prefix`).
    pub prefix: String,
    /// The extensions never looked at, lower case (`IgnoredExtList`).
    pub ignored: Vec<String>,
    /// The formats turned off, as [`FORMATS`] names them.
    pub off: Vec<String>,
    /// The neighbours decoded ahead (`AutoCachingRP`).
    pub ahead: bool,
    /// The window starts full screen: no title line (`FullScreenStartup`).
    pub full_screen: bool,
    /// Past the last picture the first, before the first the last (`LoopJump`).
    pub loop_jump: bool,
    /// Space marks the picture before the next (`MarkBySpace`).
    pub mark_by_space: bool,
    /// The picture moved past the screen's edges (`FreePosition`).
    pub free_position: bool,
    /// A picture fitted as it loads, else at 100% (`AutoZoom`).
    pub auto_zoom: bool,
    /// The fitting's least and most zoom in percent, when set (`AutoZoomMin`, `AutoZoomMax`).
    pub zoom_min: Option<u32>,
    pub zoom_max: Option<u32>,
    pub keep: Keep,
    pub mouse_zoom: MouseZoom,
    pub display: Display,
    /// The console's title (`TitleTemplate`) and the quick view's three lines (`QViewTemplate1..3`).
    pub title: String,
    pub quick: [String; 3],
}

impl Default for Config {
    fn default() -> Self {
        Self {
            hook_enter: true,
            // On at first, unlike PictureView: F3 shows a picture (the owner 2026-12-21, U15a).
            hook_view: true,
            hook_quick: true,
            prefix: "pic".to_string(),
            ignored: list_of(IGNORED),
            off: Vec::new(),
            ahead: true,
            full_screen: false,
            loop_jump: false,
            mark_by_space: false,
            free_position: false,
            auto_zoom: true,
            zoom_min: None,
            zoom_max: None,
            keep: Keep::Center,
            mouse_zoom: MouseZoom::HoldPoint,
            display: Display::Auto,
            title: TITLE.to_string(),
            quick: QUICK.map(str::to_string),
        }
    }
}

/// A comma separated list of extensions, lower case, without dots and blanks.
pub fn list_of(text: &str) -> Vec<String> {
    text.split([',', ';'])
        .map(|ext| ext.trim().trim_start_matches("*.").trim_start_matches('.'))
        .filter(|ext| !ext.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// A percent from its setting: a number from 1 to 10000.
fn percent(text: &str) -> Option<u32> {
    text.trim()
        .trim_end_matches('%')
        .parse()
        .ok()
        .filter(|n| (1..=10_000).contains(n))
}

impl Config {
    /// The settings read by `get`, PictureView's defaults for those not there.
    pub fn load(get: &dyn Fn(&str) -> Option<String>) -> Self {
        let mut config = Self::default();
        let flag = |key: &str, default: bool| match get(key).as_deref().map(str::trim) {
            Some("0") => false,
            Some(text) if !text.is_empty() => true,
            _ => default,
        };
        config.hook_enter = flag("HookArc", config.hook_enter);
        config.hook_view = flag("HookView", config.hook_view);
        config.hook_quick = flag("HookQuickView", config.hook_quick);
        if let Some(prefix) =
            get("Prefix").map(|text| text.trim().trim_end_matches(':').to_string())
            && !prefix.is_empty()
        {
            config.prefix = prefix;
        }
        if let Some(ignored) = get("IgnoredExtList") {
            config.ignored = list_of(&ignored);
        }
        if let Some(off) = get("DisabledFormats") {
            config.off = (off.split(',').map(|name| name.trim().to_uppercase()))
                .filter(|name| FORMATS.contains(&name.as_str()))
                .collect();
        }
        config.ahead = flag("AutoCachingRP", config.ahead);
        config.full_screen = flag("FullScreenStartup", config.full_screen);
        config.loop_jump = flag("LoopJump", config.loop_jump);
        config.mark_by_space = flag("MarkBySpace", config.mark_by_space);
        config.free_position = flag("FreePosition", config.free_position);
        config.auto_zoom = flag("AutoZoom", config.auto_zoom);
        let bound = |on: &str, value: &str| {
            flag(on, false).then(|| get(value).as_deref().and_then(percent).unwrap_or(100))
        };
        config.zoom_min = bound("AutoZoomMinFlag", "AutoZoomMin");
        config.zoom_max = bound("AutoZoomMaxFlag", "AutoZoomMax");
        config.load_ways(get, &flag);
        config
    }

    /// The zoom kept between pictures, the mouse's zoom and the templates.
    fn load_ways(
        &mut self,
        get: &dyn Fn(&str) -> Option<String>,
        flag: &dyn Fn(&str, bool) -> bool,
    ) {
        let number = |key: &str| get(key).and_then(|text| text.trim().parse::<u32>().ok());
        self.keep = if flag("KeepZoomBetweenFiles", true) {
            match number("KeepPanCorner") {
                Some(1) => Keep::Edges,
                Some(2) => Keep::Zoom,
                _ => Keep::Center,
            }
        } else {
            Keep::Nothing
        };
        self.mouse_zoom = match number("MouseZoomMode") {
            Some(0) => MouseZoom::ToCenter,
            Some(1) => MouseZoom::CenterPoint,
            _ => MouseZoom::HoldPoint,
        };
        self.display = match number("DisplayModule") {
            Some(1) => Display::Cells,
            Some(2) => Display::Sixel,
            Some(3) => Display::Kitty,
            Some(4) => Display::Window,
            _ => Display::Auto,
        };
        if let Some(title) = get("TitleTemplate").filter(|text| !text.is_empty()) {
            self.title = title;
        }
        for (line, key) in
            self.quick
                .iter_mut()
                .zip(["QViewTemplate1", "QViewTemplate2", "QViewTemplate3"])
        {
            if let Some(text) = get(key) {
                *line = text;
            }
        }
    }

    /// The settings written by `set` under their names.
    pub fn save(&self, set: &mut dyn FnMut(&str, &str)) {
        let flag = |on: bool| if on { "1" } else { "0" };
        set("HookArc", flag(self.hook_enter));
        set("HookView", flag(self.hook_view));
        set("HookQuickView", flag(self.hook_quick));
        set("Prefix", &self.prefix);
        set("IgnoredExtList", &self.ignored.join(","));
        set("DisabledFormats", &self.off.join(","));
        set("AutoCachingRP", flag(self.ahead));
        set("FullScreenStartup", flag(self.full_screen));
        set("LoopJump", flag(self.loop_jump));
        set("MarkBySpace", flag(self.mark_by_space));
        set("FreePosition", flag(self.free_position));
        set("AutoZoom", flag(self.auto_zoom));
        set("AutoZoomMinFlag", flag(self.zoom_min.is_some()));
        set("AutoZoomMin", &self.zoom_min.unwrap_or(100).to_string());
        set("AutoZoomMaxFlag", flag(self.zoom_max.is_some()));
        set("AutoZoomMax", &self.zoom_max.unwrap_or(100).to_string());
        set("KeepZoomBetweenFiles", flag(self.keep != Keep::Nothing));
        let corner = match self.keep {
            Keep::Edges => "1",
            Keep::Zoom => "2",
            Keep::Nothing | Keep::Center => "0",
        };
        set("KeepPanCorner", corner);
        let mouse = match self.mouse_zoom {
            MouseZoom::ToCenter => "0",
            MouseZoom::CenterPoint => "1",
            MouseZoom::HoldPoint => "2",
        };
        set("MouseZoomMode", mouse);
        let display = match self.display {
            Display::Auto => "0",
            Display::Cells => "1",
            Display::Sixel => "2",
            Display::Kitty => "3",
            Display::Window => "4",
        };
        set("DisplayModule", display);
        set("TitleTemplate", &self.title);
        for (line, key) in
            self.quick
                .iter()
                .zip(["QViewTemplate1", "QViewTemplate2", "QViewTemplate3"])
        {
            set(key, line);
        }
    }

    /// Whether `path`'s extension is one never looked at.
    pub fn is_ignored(&self, path: &Path) -> bool {
        let ext = path
            .extension()
            .map(|ext| ext.to_string_lossy().to_lowercase());
        ext.is_some_and(|ext| self.ignored.contains(&ext))
    }

    /// Whether the format named `name` is turned off.
    pub fn is_off(&self, name: &str) -> bool {
        self.off.iter().any(|off| off == name)
    }
}

#[cfg(test)]
#[path = "config_tests.rs"]
mod tests;
