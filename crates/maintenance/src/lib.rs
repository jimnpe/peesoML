//! "Pause and flush": while a backup copies the files, nothing changes them.
//!
//! Whoever writes a file that chatting changes takes [`writing`] first. `flush` waits for the
//! writes under way, starts a pause with an end time and brings the files to disk; until
//! `resume`, or that time, [`writing`] is refused with [`Paused`]. See CONTRACT.md.

mod held;
mod state;
mod sync;

use std::cell::Cell;
use std::error::Error;
use std::fmt;
use std::fs::File;
use std::io;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

pub use held::Kind;
pub use state::{Ended, Outcome, Pause, State};

/// The state folder of this process.
static HERE: RwLock<Option<State>> = RwLock::new(None);

/// Why a write was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Paused;

impl fmt::Display for Paused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a backup is being made, so nothing was saved, changed or deleted; try again in a few minutes")
    }
}

impl Error for Paused {}

impl From<Paused> for io::Error {
    fn from(p: Paused) -> Self {
        io::Error::other(p)
    }
}

/// Whether `e` says that writes are paused.
pub fn is_paused(e: &io::Error) -> bool {
    e.get_ref().is_some_and(|e| e.is::<Paused>())
}

thread_local! {
    /// How many leaves this thread holds.
    static HELD: Cell<usize> = const { Cell::new(0) };
}

/// Leave to write, until it is dropped. A second one in the same thread is part of the first.
#[derive(Debug)]
#[must_use = "the leave ends when this is dropped"]
pub struct Writing {
    /// Closing it gives the shared lock back.
    _lock: Option<File>,
    /// The count is this thread's, so the leave stays in it.
    _here: PhantomData<*const ()>,
}

impl Writing {
    fn new(lock: Option<File>) -> Self {
        HELD.set(HELD.get() + 1);
        Self { _lock: lock, _here: PhantomData }
    }
}

impl Drop for Writing {
    fn drop(&mut self) {
        HELD.set(HELD.get() - 1);
    }
}

/// Names the state folder, `None` for none. Called once, before anything is written.
pub fn watch(dir: Option<PathBuf>) {
    *HERE.write().unwrap_or_else(|p| p.into_inner()) = dir.map(State::new);
}

/// The state this process watches.
pub fn here() -> Option<State> {
    HERE.read().unwrap_or_else(|p| p.into_inner()).clone()
}

/// Leave to write, or the error [`Paused`]. Hold it for as long as the files don't fit together.
pub fn writing() -> io::Result<Writing> {
    // Whoever waits for this thread to finish must not be waited for.
    if HELD.get() > 0 {
        return Ok(Writing::new(None));
    }
    here().map_or_else(|| Ok(Writing::new(None)), |s| s.writing())
}

pub fn paused() -> bool {
    here().is_some_and(|s| s.active().is_some())
}

/// Adds a line (without its line break) to the log at `path`, now or when the pause is over.
pub fn append(path: &Path, line: &str) -> io::Result<()> {
    match writing() {
        Ok(_leave) => held::add(path, line),
        Err(e) if is_paused(&e) => hold(Kind::Line, path, line),
        Err(e) => Err(e),
    }
}

/// Keeps a line for the file at `path` until the pause is over.
pub fn hold(kind: Kind, path: &Path, line: &str) -> io::Result<()> {
    here().map_or_else(|| held::add(path, line), |s| s.hold(kind, path, line))
}

/// Puts everything held in its place, unless writes are paused. `missed` adds a question to a list.
pub fn apply_held(missed: &dyn Fn(&Path, &str) -> io::Result<()>) -> io::Result<()> {
    here().map_or(Ok(()), |s| s.apply_held(missed))
}

/// Notes a pause that ran out. To be called now and then, and at the start of a command.
pub fn tick() -> io::Result<()> {
    here().map_or(Ok(()), |s| s.tick())
}

/// Ends a pause for something that must be deleted at once. `resume` then says that the copy may be bad.
pub fn end_early() -> io::Result<()> {
    here().map_or(Ok(()), |s| s.end_early())
}
