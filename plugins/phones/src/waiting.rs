//! A future waited for on this thread: `mtp-rs` runs without any runtime, and the phone's thread has
//! nothing else to do meanwhile.

use std::pin::pin;
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};
use std::thread::{Thread, current, park};

struct Unpark(Thread);

impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

/// `future`'s answer.
pub fn wait<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    let waker = Waker::from(Arc::new(Unpark(current())));
    let mut context = Context::from_waker(&waker);
    loop {
        match future.as_mut().poll(&mut context) {
            Poll::Ready(answer) => return answer,
            // Woken meanwhile, the thread does not park: an `unpark` is kept.
            Poll::Pending => park(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_from_another_thread_is_waited_for() {
        let (tell, told) = std::sync::mpsc::channel::<Waker>();
        let waking = std::thread::spawn(move || {
            for waker in told {
                std::thread::sleep(std::time::Duration::from_millis(5));
                waker.wake();
            }
        });
        let mut polls = 0;
        let answer = wait(std::future::poll_fn(|context| {
            polls += 1;
            if polls == 3 {
                return Poll::Ready("told");
            }
            tell.send(context.waker().clone()).unwrap();
            Poll::Pending
        }));
        assert_eq!(answer, "told");
        drop(tell);
        waking.join().unwrap();
    }
}
