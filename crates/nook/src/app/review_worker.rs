//! Review jobs that run off the UI thread: loading the diff, reverting a hunk, committing, pushing.
//! Each sends its result back as an `AppEvent`.

use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::thread;

use super::AppEvent;
use crate::review::apply::revert_hunk;
use crate::review::commit::{commit, push};
use crate::review::diff::{self, FileDiff, Hunk};

/// What a revert, commit or push job finished with (errors are git's full text).
pub enum ReviewDone {
    Reverted(Result<(), String>),
    Committed {
        /// The short hash.
        result: Result<String, String>,
        /// Set when the commit was asked to push as well.
        pushed: Option<Result<(), String>>,
    },
    Pushed(Result<(), String>),
}

fn text(e: &anyhow::Error) -> String {
    format!("{e:#}")
}

/// Load the diff since the last commit.
pub fn load(tx: &Sender<AppEvent>, root: PathBuf, ignore_ws: bool) {
    let tx = tx.clone();
    thread::spawn(move || {
        let r = diff::load(&root, ignore_ws).map_err(|e| text(&e));
        let _ = tx.send(AppEvent::Review(r));
    });
}

pub fn revert(tx: &Sender<AppEvent>, root: PathBuf, file: FileDiff, hunk: Hunk) {
    let tx = tx.clone();
    thread::spawn(move || {
        let r = revert_hunk(&root, &file, &hunk).map_err(|e| text(&e));
        let _ = tx.send(AppEvent::ReviewDone(ReviewDone::Reverted(r)));
    });
}

/// Commit `paths` with `msg`; with `and_push`, run `git push` after a successful commit.
pub fn commit_job(tx: &Sender<AppEvent>, root: PathBuf, paths: Vec<String>, msg: String, and_push: bool) {
    let tx = tx.clone();
    thread::spawn(move || {
        let result = commit(&root, &paths, &msg).map(|c| c.hash).map_err(|e| text(&e));
        let pushed = (and_push && result.is_ok()).then(|| push(&root).map(|_| ()).map_err(|e| text(&e)));
        let _ = tx.send(AppEvent::ReviewDone(ReviewDone::Committed { result, pushed }));
    });
}

pub fn push_job(tx: &Sender<AppEvent>, root: PathBuf) {
    let tx = tx.clone();
    thread::spawn(move || {
        let r = push(&root).map(|_| ()).map_err(|e| text(&e));
        let _ = tx.send(AppEvent::ReviewDone(ReviewDone::Pushed(r)));
    });
}
