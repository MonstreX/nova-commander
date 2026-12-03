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
    assert_eq!(shown.pump(&host, (10, 5)), Pumped::Passed);
    assert!(shown.plugins.is_empty());
    let mut none = PluginShown::new(PathBuf::from("a.png"), Vec::new());
    assert_eq!(none.pump(&host, (10, 5)), Pumped::Passed);
}

#[test]
fn a_frame_drawn_is_kept_until_the_area_changes() {
    let host = PluginHost::default();
    let (mut shown, reply) = asked();
    assert_eq!(shown.pump(&host, (10, 5)), Pumped::Same, "no answer yet");
    reply.send(QuickViewed::Drawn(frame())).unwrap();
    assert_eq!(shown.pump(&host, (10, 5)), Pumped::Drawn);
    assert_eq!(shown.frame, Some(frame()));
    assert_eq!(shown.plugin, None, "the host has no plugin 0");
    assert_eq!(shown.pump(&host, (10, 5)), Pumped::Same);
    assert_eq!(
        shown.pump(&host, (12, 5)),
        Pumped::Passed,
        "asked again: gone"
    );
}

#[test]
fn not_ready_is_asked_again() {
    let host = PluginHost::default();
    let (mut shown, reply) = asked();
    reply.send(QuickViewed::NotReady).unwrap();
    assert_eq!(shown.pump(&host, (10, 5)), Pumped::Same);
    assert!(shown.answer.is_none());
    assert_eq!(shown.plugins, vec![0]);
    assert_eq!(
        shown.pump(&host, (10, 5)),
        Pumped::Passed,
        "asked again: gone"
    );
}

#[test]
fn a_pass_or_a_plugin_gone_gives_way() {
    let host = PluginHost::default();
    let (mut shown, reply) = asked();
    reply.send(QuickViewed::Pass).unwrap();
    assert_eq!(shown.pump(&host, (10, 5)), Pumped::Passed);
    assert!(shown.plugins.is_empty());
    let (mut gone, reply) = asked();
    drop(reply);
    assert_eq!(gone.pump(&host, (10, 5)), Pumped::Passed);
    assert_eq!(gone.frame, None);
}
