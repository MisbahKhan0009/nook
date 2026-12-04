//! nook-core: everything behind the screens (hooks, ingest, config, GitHub, installer, PTY,
//! background processes and so on), with no UI toolkit in it.

pub mod bg;
pub mod capture;
pub mod config;
pub mod folders;
pub mod github;
pub mod ingest;
pub mod install;
pub mod music;
pub mod notify;
pub mod palette;
pub mod paths;
pub mod pty;
pub mod recent;
pub mod review;
pub mod setup;
pub mod sysstats;
pub mod timelog;
