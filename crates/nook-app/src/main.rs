//! nook, the native window. Phase 9 spike: one window that runs Claude Code (or any program)
//! in a terminal widget, drawn on the CPU (egui rasterised by `egui_software_backend`).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod args;
mod dwm;
mod fonts;
mod icon;
mod png;
mod shell;
mod term;
mod theme;

fn main() {
    let args = match args::parse(std::env::args().skip(1)) {
        Ok(a) => a,
        Err(msg) => {
            eprintln!("nook: {msg}\nusage: nook [PATH] [--cmd \"program args\"|none] [--shot PNG --shot-after SECS] [--exit-after SECS]");
            std::process::exit(2);
        }
    };
    if let Err(e) = shell::run(args) {
        eprintln!("nook: {e}");
        std::process::exit(1);
    }
}
