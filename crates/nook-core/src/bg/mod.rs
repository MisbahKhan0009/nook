//! Background processes started by Claude Code (`run_in_background`): the `nook run`
//! wrapper, the files it writes under `~/.nook/bg`, and the reader the app uses.

#![allow(dead_code)]

pub mod job;
pub mod run;
pub mod store;
