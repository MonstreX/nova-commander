use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use super::*;
use crate::phone::{Facts, Item};

struct Played;

impl Phone for Played {
    fn facts(&self) -> Facts {
        Facts::default()
    }
    fn list(&mut self, _path: &str, _stop: &Stop) -> Result<Vec<Item>, Fault> {
        Ok(vec![Item::folder("DCIM")])
    }
    fn stat(&mut self, _path: &str, _stop: &Stop) -> Result<Item, Fault> {
        Err(Fault::Gone)
    }
    fn read(&mut self, _: &str, _: u64, _: usize, _: &Stop) -> Result<Vec<u8>, Fault> {
        Err(Fault::Busy)
    }
    crate::phone::read_only!();
}

/// A line and how many times it has been opened.
fn line() -> (Line, Arc<AtomicUsize>) {
    let opened = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&opened);
    let line = Line::new(move || {
        count.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(Played))
    });
    (line, opened)
}

fn never() -> bool {
    false
}

#[test]
fn the_connection_is_made_at_the_first_request_and_again_once_lost() {
    let (line, opened) = line();
    let list = |line: &Line| line.ask(&never, |phone, stop| phone.list("/", stop));
    assert_eq!(opened.load(Ordering::SeqCst), 0);
    assert_eq!(list(&line), Ok(vec![Item::folder("DCIM")]));
    // A fault that is the file's alone keeps it.
    let busy = line.ask(&never, |phone, stop| phone.read("/a", 0, 1, stop));
    assert_eq!(busy, Err(Fault::Busy));
    assert!(list(&line).is_ok());
    assert_eq!(opened.load(Ordering::SeqCst), 1);
    let lost = line.ask(&never, |phone, stop| phone.stat("/a", stop));
    assert_eq!(lost, Err(Fault::Gone));
    assert!(list(&line).is_ok());
    assert_eq!(opened.load(Ordering::SeqCst), 2);
}

#[test]
fn a_phone_not_opened_says_why_and_is_tried_again() {
    let mut tries = 0;
    let line = Line::new(move || {
        tries += 1;
        match tries {
            1 => Err(Fault::Held),
            _ => Ok(Box::new(Played) as Box<dyn Phone>),
        }
    });
    let list = || line.ask(&never, |phone, stop| phone.list("/", stop));
    assert_eq!(list(), Err(Fault::Held));
    assert!(list().is_ok());
}

/// Esc leaves a call the phone holds at once; one still waiting for its turn is never begun.
#[test]
fn a_call_held_is_left_at_esc() {
    let (line, _) = line();
    let (go, held) = channel::<()>();
    let (told, seen) = channel();
    let began = Instant::now();
    let stuck = line.ask(&|| true, move |_, stop| {
        let _ = held.recv_timeout(Duration::from_secs(30));
        let _ = told.send(stop.check());
        Ok(())
    });
    assert_eq!(stuck, Err(Fault::Cancelled));
    let begun = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&begun);
    let queued = line.ask(&|| true, move |_, _| {
        count.fetch_add(1, Ordering::SeqCst);
        Ok(())
    });
    assert_eq!(queued, Err(Fault::Cancelled));
    assert!(began.elapsed() < Duration::from_secs(20));
    go.send(()).unwrap();
    assert_eq!(
        seen.recv_timeout(Duration::from_secs(30)),
        Ok(Err(Fault::Cancelled)),
        "the phone's thread hears of it"
    );
    assert!(line.ask(&never, |_, _| Ok(())).is_ok());
    assert_eq!(begun.load(Ordering::SeqCst), 0);
}

/// A call left to the phone is done once its turn comes, though nobody waits for its answer any more: a
/// file given up is let go of even by a phone that held another call too long.
#[test]
fn a_call_left_is_done_once_its_turn_comes() {
    let (line, _) = line();
    let (go, held) = channel::<()>();
    let stuck = line.ask(&|| true, move |_, _| {
        let _ = held.recv_timeout(Duration::from_secs(30));
        Ok(())
    });
    assert_eq!(stuck, Err(Fault::Cancelled));
    let (told, seen) = channel();
    let left = line.leave(&|| true, move |_, stop| {
        let _ = told.send(stop.check());
        Ok(())
    });
    assert_eq!(left, Err(Fault::Cancelled), "not waited for");
    go.send(()).unwrap();
    assert_eq!(
        seen.recv_timeout(Duration::from_secs(30)),
        Ok(Ok(())),
        "done, and not as stopped"
    );
    let answered = line.leave(&never, |phone, stop| phone.list("/", stop));
    assert_eq!(answered, Ok(vec![Item::folder("DCIM")]));
}

/// A call that breaks is told of and takes only the connection: the next one opens it anew.
#[test]
fn a_call_that_breaks_is_told_of() {
    let (line, opened) = line();
    let broken = line.ask(&never, |_, _| -> Result<(), Fault> { panic!("played") });
    assert_eq!(broken, Err(Fault::Gone));
    assert!(line.ask(&never, |_, _| Ok(())).is_ok());
    assert_eq!(opened.load(Ordering::SeqCst), 2);
}
