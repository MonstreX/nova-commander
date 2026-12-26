//! The host's functions beyond the panels as a plugin calls them, without a library: what reaches the
//! program and what the plugin reads back; `synchro` from another thread.

use std::path::Path;
use std::sync::mpsc::{Receiver, channel};
use std::thread::JoinHandle;
use std::time::Duration;

use nc_plugin_api::{NcEntry, WHICH_PASSIVE};

use super::*;
use crate::plugin_host::log::PluginLog;
use crate::plugin_host::panel_requests::Which;

fn host_context() -> (super::super::HostContext, Receiver<Event>) {
    let (sender, events) = channel();
    let logs = std::env::current_exe().unwrap().join("Logs");
    let log = PluginLog::new(&logs, "probe");
    let context = super::super::HostContext::new("probe", sender, Path::new(r"C:\p"), log);
    context
        .started
        .store(true, std::sync::atomic::Ordering::Release);
    (context, events)
}

fn raw(context: &super::super::HostContext) -> *mut c_void {
    std::ptr::from_ref(context).cast_mut().cast()
}

/// The program: the next request taken and `answer` sent; the request handed back.
fn program(events: Receiver<Event>, answer: PanelAnswer) -> JoinHandle<PanelRequest> {
    std::thread::spawn(move || {
        let event = events.recv_timeout(Duration::from_secs(10)).unwrap();
        let Event::PanelAsk { request, reply, .. } = event else {
            panic!("a request: {event:?}");
        };
        reply.send(answer).unwrap();
        request
    })
}

/// A confirmation asked by its name: 1 or 0 as the program answers, -1 for a name it does not know.
#[test]
fn a_confirmation_is_answered_by_its_name() {
    for (answer, code) in [(Some(true), 1), (Some(false), 0), (None, -1)] {
        let (context, events) = host_context();
        let asked = program(events, PanelAnswer::Confirms(answer));
        // SAFETY: the context is alive; the text lives through the call.
        let got = unsafe { confirmation(raw(&context), NcStr::new("RemoveConnection")) };
        assert_eq!(got, code);
        assert_eq!(
            asked.join().unwrap(),
            PanelRequest::Confirmation("RemoveConnection".to_string())
        );
    }
}

/// Masks matched by the program: 1 or 0 as it answers, -1 for masks with errors.
#[test]
fn masks_are_matched_by_the_program() {
    for (answer, code) in [(Some(true), 1), (Some(false), 0), (None, -1)] {
        let (context, events) = host_context();
        let asked = program(events, PanelAnswer::Confirms(answer));
        // SAFETY: the context is alive; the texts live through the call.
        let got = unsafe { match_masks(raw(&context), NcStr::new("*.zip"), NcStr::new("a.zip")) };
        assert_eq!(got, code);
        let wanted = PanelRequest::MatchMasks {
            masks: "*.zip".to_string(),
            name: "a.zip".to_string(),
        };
        assert_eq!(asked.join().unwrap(), wanted);
    }
}

/// A name made by a mask: the program's text handed back, a part of 0 none; -1 with no text.
#[test]
fn a_name_by_a_mask_is_the_program_s() {
    for (part, wanted_part) in [(0, None), (3, Some(3))] {
        let (context, events) = host_context();
        let asked = program(events, PanelAnswer::Text("a.txt.bak".to_string()));
        let mut made = NcStr::EMPTY;
        // SAFETY: the context is alive; the texts live through the call, `made` is writable.
        let got = unsafe {
            let (name, mask) = (NcStr::new("a.txt"), NcStr::new("*.bak"));
            generate_name(raw(&context), name, mask, part, &raw mut made)
        };
        assert_eq!(got, 0);
        // SAFETY: the context's answer, alive until its next call.
        assert_eq!(unsafe { made.as_str() }, "a.txt.bak");
        let wanted = PanelRequest::GenerateName {
            name: "a.txt".to_string(),
            mask: "*.bak".to_string(),
            part: wanted_part,
        };
        assert_eq!(asked.join().unwrap(), wanted);
    }
    let (context, events) = host_context();
    let asked = program(events, PanelAnswer::Done(false));
    // SAFETY: the context is alive; a null answer place is allowed.
    let got = unsafe {
        let (name, mask) = (NcStr::new("a"), NcStr::new("*"));
        generate_name(raw(&context), name, mask, 0, std::ptr::null_mut())
    };
    assert_eq!(got, -1);
    asked.join().unwrap();
}

#[test]
fn keys_the_clipboard_and_help_reach_the_program_and_its_word_comes_back() {
    let (context, events) = host_context();
    let asked = program(events, PanelAnswer::Done(true));
    // SAFETY: the context is alive; the text lives through the call.
    let code = unsafe { post_keys(raw(&context), NcStr::new("Shift+F6")) };
    assert_eq!(code, 0);
    let wanted = PanelRequest::PostKeys("Shift+F6".to_string());
    assert_eq!(asked.join().unwrap(), wanted);
    let (context, events) = host_context();
    let asked = program(events, PanelAnswer::Done(false));
    // SAFETY: as above.
    let code = unsafe { show_help(raw(&context), NcStr::new("Keys")) };
    assert_eq!(code, -1, "the topic not shown");
    // The topic a link into the plugin's file (FAR's `apiShowHelp`).
    let sep = std::path::MAIN_SEPARATOR;
    let link = |topic: &str| PanelRequest::Help(format!(r"<C:\p{sep}>{topic}"));
    assert_eq!(asked.join().unwrap(), link("Keys"));
    let (context, events) = host_context();
    let asked = program(events, PanelAnswer::Done(true));
    // SAFETY: as above.
    assert_eq!(unsafe { show_help(raw(&context), NcStr::EMPTY) }, 0);
    assert_eq!(
        asked.join().unwrap(),
        link("Contents"),
        "none: the contents"
    );
    let (context, events) = host_context();
    let asked = program(events, PanelAnswer::Done(true));
    // SAFETY: as above.
    let code = unsafe { show_help(raw(&context), NcStr::new(":Viewer")) };
    assert_eq!(code, 0);
    assert_eq!(
        asked.join().unwrap(),
        PanelRequest::Help(":Viewer".to_string()),
        "the program's own"
    );
    let (context, events) = host_context();
    let asked = program(events, PanelAnswer::Done(true));
    // SAFETY: as above.
    assert_eq!(unsafe { clipboard(raw(&context), NcStr::new("x")) }, 0);
    assert_eq!(
        asked.join().unwrap(),
        PanelRequest::Clipboard("x".to_string())
    );
}

/// API 15: the clipboard's text into the plugin's place; a clipboard not read answers -1.
#[test]
fn the_clipboards_text_comes_back_into_the_plugins_place() {
    let (context, events) = host_context();
    let asked = program(events, PanelAnswer::Text("pasted".to_string()));
    let mut out = NcStr::EMPTY;
    // SAFETY: as above; the answer is read before the next call.
    assert_eq!(unsafe { paste(raw(&context), &raw mut out) }, 0);
    assert_eq!(text(out), "pasted");
    assert_eq!(asked.join().unwrap(), PanelRequest::Paste);
    let (context, events) = host_context();
    let asked = program(events, PanelAnswer::Done(false));
    // SAFETY: as above.
    assert_eq!(unsafe { paste(raw(&context), &raw mut out) }, -1);
    assert_eq!(asked.join().unwrap(), PanelRequest::Paste);
}

#[test]
fn the_screen_and_the_filter_are_answered_into_the_plugins_places() {
    let (context, events) = host_context();
    let screen_answer = PanelAnswer::Screen {
        columns: 100,
        rows: 30,
    };
    let asked = program(events, screen_answer);
    let mut screen_out = NcScreen {
        columns: 0,
        rows: 0,
        window: 0,
    };
    // SAFETY: the context is alive; the place lives through the call.
    assert_eq!(unsafe { screen(raw(&context), &raw mut screen_out) }, 0);
    assert_eq!((screen_out.columns, screen_out.rows), (100, 30));
    assert_eq!(asked.join().unwrap(), PanelRequest::Screen);

    let (context, events) = host_context();
    let asked = program(events, PanelAnswer::Matches(vec![false, true]));
    let entries = [
        NcEntry {
            name: NcStr::new("a"),
            attributes: 0x22,
            ..NcEntry::EMPTY
        },
        NcEntry {
            name: NcStr::new("b"),
            ..NcEntry::EMPTY
        },
    ];
    let mut results = [9u8; 2];
    // SAFETY: the entries and the results live through the call.
    let code = unsafe {
        filter(
            raw(&context),
            WHICH_PASSIVE,
            entries.as_ptr(),
            2,
            results.as_mut_ptr(),
        )
    };
    assert_eq!((code, results), (0, [0, 1]));
    let PanelRequest::Filter { which, entries } = asked.join().unwrap() else {
        panic!("a filter's request");
    };
    assert_eq!(which, Which::Passive);
    assert_eq!(entries[0].name, "a");
    assert!(entries[0].attributes.is_hidden(), "its own bits");
}

/// `filter` of `count` entries at `entries` into `results`, the program's answer `matches` (none asked:
/// none sent).
fn filtered(
    entries: *const NcEntry,
    count: usize,
    results: *mut u8,
    matches: Option<Vec<bool>>,
) -> i32 {
    let (context, events) = host_context();
    let program = matches.map(|matches| program(events, PanelAnswer::Matches(matches)));
    // SAFETY: the context is alive; the places are the caller's, checked by the host.
    let code = unsafe { filter(raw(&context), WHICH_PASSIVE, entries, count, results) };
    if let Some(program) = program {
        program.join().unwrap();
    }
    code
}

#[test]
fn a_filter_refuses_missing_places_a_batch_past_the_most_and_an_answer_of_another_length() {
    let mut results = [9u8; 3];
    let null_entries = filtered(std::ptr::null(), 3, results.as_mut_ptr(), None);
    assert_eq!(null_entries, -1, "no entries read from null");
    let entries = [NcEntry::EMPTY; 2];
    let null_results = filtered(entries.as_ptr(), 2, std::ptr::null_mut(), None);
    assert_eq!(null_results, -1);
    let too_many = super::super::calls::MOST_VALUES + 1;
    assert_eq!(
        filtered(entries.as_ptr(), too_many, results.as_mut_ptr(), None),
        -1,
        "past the most read at once: asked in batches"
    );
    let short = filtered(entries.as_ptr(), 2, results.as_mut_ptr(), Some(vec![true]));
    assert_eq!(short, -1, "an answer of another length");
    assert_eq!(results, [9; 3], "nothing written");
    assert_eq!(
        filtered(std::ptr::null(), 0, std::ptr::null_mut(), Some(Vec::new())),
        0
    );
}

#[test]
fn a_synchro_asked_from_another_thread_reaches_the_program() {
    let (context, events) = host_context();
    let address = raw(&context) as usize;
    std::thread::spawn(move || {
        // SAFETY: the context outlives the thread (joined below); `synchro` is any thread's.
        unsafe { synchro(address as *mut c_void, 42) };
    })
    .join()
    .unwrap();
    let event = events.recv_timeout(Duration::from_secs(1)).unwrap();
    assert!(
        matches!(&event, Event::Synchro { plugin, param: 42 } if plugin == "probe"),
        "{event:?}"
    );
}

/// R7 review A5: a transfer with no names but a count is refused, nothing asked of the program; its
/// names otherwise reach it.
#[test]
fn a_transfer_with_null_names_and_a_count_is_refused() {
    let (context, events) = host_context();
    let none = NcStr::new("");
    // SAFETY: the context is alive; a null `names` is what is checked.
    let code = unsafe { transfer(raw(&context), none, none, std::ptr::null(), 3, none, 0) };
    assert_eq!(code, -1);
    assert!(events.try_recv().is_err(), "nothing asked");
    // Review R1v A3: more names than the most read at once is refused, not started empty.
    let too_many = super::super::calls::MOST_VALUES + 1;
    let one = [NcStr::new("a.txt")];
    // SAFETY: the count is refused before `names` is read.
    let code = unsafe { transfer(raw(&context), none, none, one.as_ptr(), too_many, none, 0) };
    assert_eq!(code, -1);
    assert!(events.try_recv().is_err(), "nothing asked");
    let asked = program(events, PanelAnswer::Done(true));
    let names = [NcStr::new("a.txt")];
    // SAFETY: one name, alive through the call.
    let code = unsafe { transfer(raw(&context), none, none, names.as_ptr(), 1, none, 0) };
    assert_eq!(code, 0);
    let PanelRequest::Transfer(request) = asked.join().unwrap() else {
        panic!("a transfer");
    };
    assert_eq!(request.names, ["a.txt"]);
}
