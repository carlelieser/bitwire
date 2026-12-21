use std::cell::Cell;
use std::collections::VecDeque;
use std::io::{self, ErrorKind, Read};

use bitwire_desktop::clipboard::changes::{Changes, Pending, drain, pending_of};
use bitwire_desktop::clipboard::guard::{Copied, MAX_BYTES, Skip};

fn formats(names: &[&str]) -> Vec<String> {
    names.iter().map(|&name| name.to_owned()).collect()
}

#[test]
fn each_change_moves_the_count_and_only_the_latest_content_waits() {
    let changes = Changes::default();

    changes.record(Pending::Waiting("first"));
    changes.record(Pending::Waiting("second"));

    assert_eq!(changes.count(), Ok(2));
    assert!(matches!(changes.take(), Some(Pending::Waiting("second"))));
    assert!(changes.take().is_none());
}

#[test]
fn a_change_whose_content_is_asked_for_later_leaves_nothing_waiting() {
    let changes = Changes::default();
    changes.record(Pending::Waiting(()));

    changes.moved();

    assert_eq!(changes.count(), Ok(2));
    assert!(changes.take().is_none());
}

#[test]
fn once_the_system_stops_sending_changes_the_count_fails_with_why() {
    let changes = Changes::default();
    changes.record(Pending::Waiting(()));

    changes.fail("The compositor went away.".to_owned());

    assert_eq!(changes.count(), Err("The compositor went away.".to_owned()));
    assert!(changes.take().is_none());
}

#[test]
fn content_marked_private_is_never_asked_for() {
    let asked = Cell::new(false);

    let pending = pending_of(&formats(&["text/plain", "x-kde-passwordManagerHint"]), |_| {
        asked.set(true);
        Some(())
    });

    assert!(matches!(pending, Pending::Skipped(Skip::Private)));
    assert!(!asked.get());
}

#[test]
fn text_is_asked_for_in_utf8_first() {
    let pending = pending_of(&formats(&["STRING", "text/plain", "UTF8_STRING"]), |mime| {
        Some(mime.to_owned())
    });

    assert!(matches!(pending, Pending::Waiting(mime) if mime == "UTF8_STRING"));
}

#[test]
fn content_with_no_text_or_whose_text_cannot_be_received_is_nothing() {
    let asked = Cell::new(false);
    let none = pending_of(&formats(&["image/png"]), |_| {
        asked.set(true);
        Some(())
    });
    let refused = pending_of::<()>(&formats(&["text/plain"]), |_| None);

    assert!(matches!(none, Pending::Skipped(Skip::NoText)));
    assert!(matches!(refused, Pending::Skipped(Skip::NoText)));
    assert!(!asked.get());
}

/// A pipe that gives these reads in turn, then the end; counts the bytes it gave.
struct Pipe {
    reads: VecDeque<io::Result<Vec<u8>>>,
    given: usize,
}

impl Pipe {
    fn new(reads: Vec<io::Result<Vec<u8>>>) -> Self {
        Self {
            reads: reads.into(),
            given: 0,
        }
    }
}

impl Read for Pipe {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let Some(next) = self.reads.pop_front() else {
            return Ok(0);
        };
        let mut bytes = next?;
        let count = bytes.len().min(buffer.len());
        buffer[..count].copy_from_slice(&bytes[..count]);
        if count < bytes.len() {
            self.reads.push_front(Ok(bytes.split_off(count)));
        }
        self.given += count;
        Ok(count)
    }
}

fn would_block() -> io::Result<Vec<u8>> {
    Err(ErrorKind::WouldBlock.into())
}

#[test]
fn text_still_being_written_waits_and_is_whole_once_the_writer_ends() {
    let mut pipe = Pipe::new(vec![
        Ok(b"https://a.example/".to_vec()),
        would_block(),
        Ok(b"a.iso".to_vec()),
    ]);
    let mut read = Vec::new();

    let first = drain(&mut pipe, &mut read).expect("a read");
    let second = drain(&mut pipe, &mut read).expect("a read");

    assert_eq!(first, None);
    assert_eq!(second, Some(Copied::Text("https://a.example/a.iso".to_owned())));
}

#[test]
fn a_text_longer_than_the_limit_is_read_no_further_than_one_byte_past_it() {
    let mut pipe = Pipe::new(vec![Ok(vec![b'a'; MAX_BYTES * 2])]);
    let mut read = Vec::new();

    let drained = drain(&mut pipe, &mut read).expect("a read");

    assert_eq!(drained, Some(Copied::Skipped(Skip::TooLong)));
    assert_eq!((pipe.given, read.len()), (MAX_BYTES + 1, 0));
}

#[test]
fn a_text_of_the_limit_is_let_out() {
    let mut pipe = Pipe::new(vec![Ok(vec![b'a'; MAX_BYTES])]);

    let drained = drain(&mut pipe, &mut Vec::new()).expect("a read");

    assert_eq!(drained, Some(Copied::Text("a".repeat(MAX_BYTES))));
}

#[test]
fn a_broken_pipe_is_a_failure() {
    let mut pipe = Pipe::new(vec![Err(ErrorKind::BrokenPipe.into())]);

    assert!(drain(&mut pipe, &mut Vec::new()).is_err());
}
