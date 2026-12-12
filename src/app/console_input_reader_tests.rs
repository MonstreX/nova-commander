//! The reader's part beside the records (the stage O review): what the terminal told of itself reaches
//! the program once per change, whether keys came with it or not.

use super::{Input, Reader};
use crate::platform::input::TerminalAnswers;

#[test]
fn the_terminals_answers_are_passed_on_once_each_change() {
    let mut reader = Reader::default();
    reader.take_answers(TerminalAnswers::default());
    assert!(reader.queue.is_empty(), "nothing told: nothing passed on");
    let sixel = TerminalAnswers {
        sixel: true,
        cell: None,
    };
    reader.take_answers(sixel);
    reader.take_answers(sixel);
    assert_eq!(reader.queue.pop_front(), Some(Input::Reported(sixel)));
    assert!(reader.queue.is_empty(), "the same answers once");
    let cell = TerminalAnswers {
        sixel: true,
        cell: Some((10, 20)),
    };
    reader.take_answers(cell);
    assert_eq!(
        reader.queue.pop_front(),
        Some(Input::Reported(cell)),
        "the cell told later"
    );
}
