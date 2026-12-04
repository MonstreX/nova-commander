use std::sync::mpsc::channel;

use super::*;
use crate::plugin_host::plugin_window::Cell;

fn frame() -> Frame {
    Frame {
        width: 1,
        height: 1,
        cells: vec![Cell::BLANK],
    }
}

/// The frame drawn, all of it (`more`: not yet).
fn drawn(more: bool) -> QuickViewed {
    QuickViewed::Drawn {
        frame: frame(),
        picture: None,
        more,
    }
}

const NO_PIXELS: Graphics = Graphics {
    cell: (0, 0),
    found: 0,
};

/// A file for the plugin 0, its answer to come on the sender.
fn asked() -> (PluginShown, std::sync::mpsc::Sender<QuickViewed>) {
    let (reply, answer) = channel();
    let mut shown = PluginShown::new(PathBuf::from("a.png"), vec![0]);
    shown.answer = Some(answer);
    shown.size = (10, 5);
    (shown, reply)
}

#[test]
fn no_plugin_to_ask_is_the_programs_quick_view() {
    let host = PluginHost::default();
    let mut shown = PluginShown::new(PathBuf::from("a.png"), vec![0, 3]);
    assert_eq!(shown.pump(&host, (10, 5), NO_PIXELS), Pumped::Passed);
    assert!(shown.plugins.is_empty());
    let mut none = PluginShown::new(PathBuf::from("a.png"), Vec::new());
    assert_eq!(none.pump(&host, (10, 5), NO_PIXELS), Pumped::Passed);
}

#[test]
fn a_frame_drawn_is_kept_until_the_area_changes() {
    let host = PluginHost::default();
    let (mut shown, reply) = asked();
    assert_eq!(
        shown.pump(&host, (10, 5), NO_PIXELS),
        Pumped::Same,
        "no answer yet"
    );
    reply.send(drawn(false)).unwrap();
    assert_eq!(shown.pump(&host, (10, 5), NO_PIXELS), Pumped::Drawn);
    assert_eq!(shown.frame, Some(frame()));
    assert_eq!(shown.plugin, None, "the host has no plugin 0");
    assert_eq!(shown.pump(&host, (10, 5), NO_PIXELS), Pumped::Same);
    assert_eq!(
        shown.pump(&host, (12, 5), NO_PIXELS),
        Pumped::Passed,
        "asked again: gone"
    );
}

#[test]
fn not_ready_is_asked_again() {
    let host = PluginHost::default();
    let (mut shown, reply) = asked();
    reply.send(QuickViewed::NotReady).unwrap();
    assert_eq!(shown.pump(&host, (10, 5), NO_PIXELS), Pumped::Same);
    assert!(shown.answer.is_none());
    assert_eq!(shown.plugins, vec![0]);
    assert_eq!(
        shown.pump(&host, (10, 5), NO_PIXELS),
        Pumped::Passed,
        "asked again: gone"
    );
}

#[test]
fn a_pass_or_a_plugin_gone_gives_way() {
    let host = PluginHost::default();
    let (mut shown, reply) = asked();
    reply.send(QuickViewed::Pass).unwrap();
    assert_eq!(shown.pump(&host, (10, 5), NO_PIXELS), Pumped::Passed);
    assert!(shown.plugins.is_empty());
    let (mut gone, reply) = asked();
    drop(reply);
    assert_eq!(gone.pump(&host, (10, 5), NO_PIXELS), Pumped::Passed);
    assert_eq!(gone.frame, None);
}

#[test]
fn a_frame_drawn_with_more_to_come_is_asked_again_and_kept_meanwhile() {
    let host = PluginHost::default();
    let (mut shown, reply) = asked();
    reply.send(drawn(true)).unwrap();
    assert_eq!(shown.pump(&host, (10, 5), NO_PIXELS), Pumped::Drawn);
    assert_eq!(
        shown.frame,
        Some(frame()),
        "\"Decoding...\" shown meanwhile"
    );
    assert_eq!(
        shown.pump(&host, (10, 5), NO_PIXELS),
        Pumped::Passed,
        "asked again at once though the area is the same (the host has no plugin 0: gone)"
    );
    assert_eq!(shown.picture, None);
}
