//! GitHub through the `gh` CLI (PLAN.md 8.9): accounts, owners, repos, cache, local-clone
//! markers and create/clone/login arguments. Every `gh` call goes through the [`gh::Gh`]
//! trait so tests never run `gh` or touch the network. nook never stores tokens.
#![allow(dead_code)]

pub mod accounts;
pub mod cache;
pub mod create;
pub mod gh;
pub mod local;
pub mod repos;
