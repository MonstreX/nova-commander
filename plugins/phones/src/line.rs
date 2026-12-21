//! The line to one phone (ADR-0043 §3): a thread of its own has the connection and does one request at a
//! time. Who asks waits for the answer and looks whether the user stopped it; a request stopped ends by
//! itself behind (Windows' driver may hold a call for minutes), the next ones after it.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

use crate::phone::{Fault, Phone, Stop};

/// How often the one who waits looks at Esc.
const LOOK: Duration = Duration::from_millis(50);

type Opener = Box<dyn FnMut() -> Result<Box<dyn Phone>, Fault> + Send>;
/// A request: what it does with the phone or with the fault that came instead of one. True when the
/// connection is of no use after it.
type Request = Box<dyn FnOnce(Result<&mut dyn Phone, Fault>) -> bool + Send>;

pub struct Line {
    requests: Sender<Request>,
}

/// The phone's thread: the connection is made at the first request and again after one that lost it.
fn serve(mut open: Opener, requests: &Receiver<Request>) {
    let mut phone: Option<Box<dyn Phone>> = None;
    while let Ok(request) = requests.recv() {
        let mut opened = phone.take().map_or_else(&mut open, Ok);
        let ours: Result<&mut dyn Phone, Fault> = match &mut opened {
            Ok(phone) => Ok(&mut **phone),
            Err(fault) => Err(fault.clone()),
        };
        // A request that breaks takes the connection with it, never the thread: the next one opens anew.
        let ended = catch_unwind(AssertUnwindSafe(|| request(ours))).unwrap_or(true);
        if !ended {
            phone = opened.ok();
        }
    }
}

impl Line {
    /// A line whose thread reaches the phone by `open`, at the first request.
    pub fn new(open: impl FnMut() -> Result<Box<dyn Phone>, Fault> + Send + 'static) -> Self {
        let (requests, received) = channel();
        let open: Opener = Box::new(open);
        // With no thread the receiver is gone, and every request says the phone is.
        let _ = std::thread::Builder::new()
            .name("nc-phone".to_string())
            .spawn(move || serve(open, &received));
        Self { requests }
    }

    /// `call` done by the phone's thread, its answer waited for until `stopped` says no more.
    pub fn ask<T: Send + 'static>(
        &self,
        stopped: &dyn Fn() -> bool,
        call: impl FnOnce(&mut dyn Phone, &Stop) -> Result<T, Fault> + Send + 'static,
    ) -> Result<T, Fault> {
        let stop = Stop::default();
        let answer = self.request(stopped, &stop, call);
        if matches!(answer, Err(Fault::Cancelled)) {
            stop.set();
        }
        answer
    }

    /// `call` done by the phone's thread whenever it comes to it, its answer waited for until `enough`.
    pub fn leave<T: Send + 'static>(
        &self,
        enough: &dyn Fn() -> bool,
        call: impl FnOnce(&mut dyn Phone, &Stop) -> Result<T, Fault> + Send + 'static,
    ) -> Result<T, Fault> {
        self.request(enough, &Stop::default(), call)
    }

    fn request<T: Send + 'static>(
        &self,
        stopped: &dyn Fn() -> bool,
        stop: &Stop,
        call: impl FnOnce(&mut dyn Phone, &Stop) -> Result<T, Fault> + Send + 'static,
    ) -> Result<T, Fault> {
        let (answer, answered) = channel();
        let theirs = stop.clone();
        let request: Request = Box::new(move |phone| {
            let result = match (theirs.check(), phone) {
                (Err(fault), _) | (Ok(()), Err(fault)) => Err(fault),
                (Ok(()), Ok(phone)) => call(phone, &theirs),
            };
            let ended = matches!(&result, Err(fault) if fault.ends_connection());
            // Nobody waits any more: stopped.
            let _ = answer.send(result);
            ended
        });
        self.requests.send(request).map_err(|_| Fault::Gone)?;
        loop {
            match answered.recv_timeout(LOOK) {
                Ok(result) => return result,
                // The call broke on the phone's thread.
                Err(RecvTimeoutError::Disconnected) => return Err(Fault::Gone),
                Err(RecvTimeoutError::Timeout) if stopped() => return Err(Fault::Cancelled),
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }
}

#[cfg(test)]
#[path = "line_tests.rs"]
mod tests;
