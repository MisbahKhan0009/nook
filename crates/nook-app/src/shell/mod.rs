//! The window loop: winit + softbuffer + egui rasterised on the CPU. Nothing draws unless egui
//! asks for it (PTY output, input, a timer), so an idle window costs no CPU.

mod placement;
mod render;
mod runner;

use winit::event_loop::EventLoop;

use crate::args::Args;

pub fn run(args: Args) -> Result<(), String> {
    let event_loop = EventLoop::<runner::UserEvent>::with_user_event().build().map_err(|e| format!("event loop: {e}"))?;
    let mut runner = runner::Runner::new(args, &event_loop)?;
    event_loop.run_app(&mut runner).map_err(|e| format!("event loop: {e}"))
}
