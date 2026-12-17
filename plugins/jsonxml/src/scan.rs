//! The bytes of a document read one at a time with their place, a buffer at a time, and what a parse
//! fails with. Every megabyte the parse tells how far it got and may be stopped (Esc).

use std::io::{self, Read};

use nc_plugin_sdk::Msg;

/// How often the parse tells how far it got.
const TICK: u64 = 1 << 20;

/// Why a document is not shown.
#[derive(Debug)]
pub enum Failure {
    /// Not well-formed at this byte.
    Bad {
        offset: u64,
        what: Msg,
    },
    /// Not well-formed at this byte, as the XML reader says it.
    Syntax {
        offset: u64,
        text: String,
    },
    /// A JSON document with a single value: nothing to show as a panel.
    NoFolder,
    /// The user stopped it.
    Stopped,
    Io(io::Error),
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

pub struct Scan<'a> {
    reader: Box<dyn Read + 'a>,
    buffer: Vec<u8>,
    at: usize,
    filled: usize,
    /// The place of `buffer[at]` in the document.
    pub pos: u64,
    tick: &'a mut dyn FnMut(u64) -> bool,
    next_tick: u64,
}

impl<'a> Scan<'a> {
    pub fn new(reader: Box<dyn Read + 'a>, tick: &'a mut dyn FnMut(u64) -> bool) -> Self {
        Self {
            reader,
            buffer: vec![0; 1 << 16],
            at: 0,
            filled: 0,
            pos: 0,
            tick,
            next_tick: TICK,
        }
    }

    /// The next byte, not taken; none at the end.
    pub fn peek(&mut self) -> Result<Option<u8>, Failure> {
        if self.at == self.filled {
            if self.pos >= self.next_tick {
                if !(self.tick)(self.pos) {
                    return Err(Failure::Stopped);
                }
                self.next_tick = self.pos + TICK;
            }
            self.filled = loop {
                match self.reader.read(&mut self.buffer) {
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                    read => break read?,
                }
            };
            self.at = 0;
            if self.filled == 0 {
                return Ok(None);
            }
        }
        Ok(Some(self.buffer[self.at]))
    }

    /// The byte peeked at taken.
    pub fn bump(&mut self) {
        self.at += 1;
        self.pos += 1;
    }

    /// The next byte, taken.
    pub fn take(&mut self) -> Result<Option<u8>, Failure> {
        let byte = self.peek()?;
        if byte.is_some() {
            self.bump();
        }
        Ok(byte)
    }

    /// A failure at the place it is at.
    pub fn bad<T>(&self, what: Msg) -> Result<T, Failure> {
        Err(Failure::Bad {
            offset: self.pos,
            what,
        })
    }
}
