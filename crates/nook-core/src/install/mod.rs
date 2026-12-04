//! The install backend behind `nook setup` and `nook uninstall` (PLAN Phase 7).
//!
//! Every change goes through the [`system::System`] trait. [`fake::FakeSystem`] backs all
//! tests, so nothing here is ever tested against the real registry, profile or PATH.
//! Every change is appended to `~/.nook/installed.json` ([`record`]) and `nook uninstall`
//! reverses that file ([`undo`]).
#![allow(dead_code, unused_imports)]

pub mod cli;
#[cfg(any(test, feature = "test-support"))]
pub mod fake;
pub mod profile;
#[cfg(windows)]
pub mod real;
pub mod record;
pub mod steps;
pub mod system;
pub mod undo;

#[cfg(test)]
mod tests;
