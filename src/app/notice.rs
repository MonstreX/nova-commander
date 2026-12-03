//! A notice in a panel's status line (owner 2026-12-03: "Verify the copies" passed with nothing told; a
//! window to close after every copy would tire - "on the target panel, in its status line, until a key
//! is pressed"): it stands where the current entry's line is and goes at the next key, which still does
//! what it does.

use std::path::Path;

use super::{App, Side};
use crate::jobs::transfer::Report;
use crate::lang::msg;

/// What a copy's verification found, told when its report has nothing else (a mismatch is an error
/// of its own): none when nothing was verified, or the copy was cancelled (it would read as a whole
/// copy checked; review of 3715898).
pub(super) fn verified_line(report: &Report) -> Option<String> {
    (report.verified > 0 && !report.cancelled).then(|| {
        let files = crate::lang::plural(
            report.verified,
            [
                msg!(TrVerifiedFile, "file"),
                msg!(TrVerifiedFilesFew, "files"),
                msg!(TrVerifiedFilesMany, "files"),
            ],
        );
        msg!(
            TrVerifiedCopies,
            "Verified: {0} {1}, all the same as their sources"
        )
        .fill(&[&report.verified, &files])
    })
}

impl App {
    /// `text` in the status line of the panel showing `target` (the copy's folder), or the folder of a
    /// new name typed (`b.txt`: its parent, review of 3715898), case aside where names ignore it; else
    /// of the passive panel, where a copy usually goes. Only a panel on screen showing files takes it.
    pub(super) fn show_notice(&mut self, target: &Path, text: String) {
        let passive = self.active.other();
        let sides = [passive, self.active];
        let seen = |side: Side| self.panels[side.index()].visible && self.shows_files(side);
        let shows = |side: Side, place: &Path| {
            let shown = self.panels[side.index()].path.to_string();
            crate::platform::files::same_path(&shown, &place.to_string_lossy())
        };
        let places = std::iter::once(target).chain(target.parent());
        let side = places
            .flat_map(|place| sides.into_iter().filter(move |&side| shows(side, place)))
            .find(|&side| seen(side))
            .or_else(|| sides.into_iter().find(|&side| seen(side)))
            .unwrap_or(passive);
        self.panels[side.index()].notice = Some(text);
    }

    /// A mouse record; true when the screen may have changed. A press or the wheel takes a notice away
    /// as a key does (review of 3715898: what it does may move the cursor off what the notice was
    /// about).
    pub fn handle_mouse(&mut self, mouse: super::console_input::Mouse) -> bool {
        use super::console_input::MouseAction;
        let touched = mouse.pressed.any() || matches!(mouse.action, MouseAction::Wheel(_));
        let dismissed = touched && self.dismiss_notice();
        if self.plugin_window_mouse(mouse) {
            return true;
        }
        self.mouse_input(mouse) || dismissed
    }

    /// A key took the notices away (the key goes on to what it does); true when one was shown.
    pub(super) fn dismiss_notice(&mut self) -> bool {
        let shown = self.panels.iter().any(|panel| panel.notice.is_some());
        for panel in &mut self.panels {
            panel.notice = None;
        }
        shown
    }
}

#[cfg(test)]
#[path = "notice_tests.rs"]
mod tests;
