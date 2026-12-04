//! The winit `ApplicationHandler`: window, softbuffer surface, egui input, repaint scheduling.

use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::{Context, ViewportId};
use egui_software_backend::{ColorFieldOrder, EguiSoftwareRender};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, OwnedDisplayHandle};
use winit::window::{Icon, Window, WindowId};

use super::placement::{self, MonitorRect, Placement};
use super::render;
use crate::app::NookApp;
use crate::args::Args;

/// PTY output repaints at most this often.
const MIN_FRAME: Duration = Duration::from_millis(16);

pub enum UserEvent {
    /// egui (or the PTY reader thread) wants a frame at this time.
    Repaint(Instant),
}

struct Running {
    window: Arc<Window>,
    surface: softbuffer::Surface<OwnedDisplayHandle, Arc<Window>>,
    egui: egui_winit::State,
}

pub struct Runner {
    args: Args,
    ctx: Context,
    sw: EguiSoftwareRender,
    soft: softbuffer::Context<OwnedDisplayHandle>,
    run: Option<Running>,
    app: Option<NookApp>,
    due: Option<Instant>,
    last_frame: Instant,
    /// Last position and size while neither maximised nor minimised.
    normal: Option<Placement>,
    failed: Option<String>,
}

fn nz(v: u32) -> NonZeroU32 {
    NonZeroU32::new(v).unwrap_or(NonZeroU32::MIN)
}

impl Runner {
    pub fn new(args: Args, event_loop: &EventLoop<UserEvent>) -> Result<Self, String> {
        let ctx = Context::default();
        let proxy = event_loop.create_proxy();
        ctx.set_request_repaint_callback(move |info| {
            let _ = proxy.send_event(UserEvent::Repaint(Instant::now() + info.delay));
        });
        let soft = softbuffer::Context::new(event_loop.owned_display_handle()).map_err(|e| format!("softbuffer: {e}"))?;
        Ok(Self {
            args,
            ctx,
            sw: EguiSoftwareRender::new(ColorFieldOrder::Bgra),
            soft,
            run: None,
            app: None,
            due: None,
            last_frame: Instant::now() - MIN_FRAME,
            normal: None,
            failed: None,
        })
    }

    fn persists(&self) -> bool {
        self.args.shot.is_none() && self.args.bench_frames.is_none()
    }

    fn create(&mut self, el: &ActiveEventLoop) -> Result<(), String> {
        let monitors: Vec<MonitorRect> = el.available_monitors().map(|m| (m.position().x, m.position().y, m.size().width, m.size().height)).collect();
        let saved = self.persists().then(placement::load).flatten().filter(|p| placement::is_on_screen(p, &monitors));
        let icon = crate::icon::diamond();
        let mut attrs = Window::default_attributes()
            .with_title(format!("{} \u{2014} nook", self.args.folder_name()))
            .with_min_inner_size(LogicalSize::new(800.0, 500.0))
            .with_window_icon(Icon::from_rgba(icon.rgba, icon.width, icon.height).ok())
            .with_visible(false);
        attrs = match saved {
            Some(p) => attrs
                .with_position(PhysicalPosition::new(p.x, p.y))
                .with_inner_size(PhysicalSize::new(p.width, p.height))
                .with_maximized(p.maximized),
            None => attrs.with_inner_size(LogicalSize::new(1440.0, 900.0)),
        };
        let window = Arc::new(el.create_window(attrs).map_err(|e| format!("window: {e}"))?);
        crate::dwm::style_title_bar(&window);
        let surface = softbuffer::Surface::new(&self.soft, window.clone()).map_err(|e| format!("surface: {e}"))?;
        let egui = egui_winit::State::new(self.ctx.clone(), ViewportId::ROOT, &*window, Some(window.scale_factor() as f32), None, None);
        self.normal = saved.or_else(|| snapshot(&window));
        self.app = Some(NookApp::new(&self.ctx, self.args.clone()));
        window.set_visible(true);
        window.request_redraw();
        self.run = Some(Running { window, surface, egui });
        Ok(())
    }

    fn finish(&mut self, el: &ActiveEventLoop) {
        if self.persists() {
            if let Some(run) = &self.run {
                let mut p = self.normal.or_else(|| snapshot(&run.window));
                if let Some(p) = p.as_mut() {
                    p.maximized = run.window.is_maximized();
                    placement::save(p);
                }
            }
        }
        // Drop the pane (and its child) now, not when the process unwinds.
        self.app = None;
        el.exit();
    }

    fn redraw(&mut self, el: &ActiveEventLoop) {
        let (Some(run), Some(app)) = (self.run.as_mut(), self.app.as_mut()) else { return };
        self.due = None;
        let size = run.window.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }
        let started = Instant::now();
        if let Err(e) = run.surface.resize(nz(size.width), nz(size.height)) {
            self.failed = Some(format!("surface resize: {e}"));
            return self.finish(el);
        }
        let raw = run.egui.take_egui_input(&run.window);
        let mut buf = match run.surface.buffer_mut() {
            Ok(b) => b,
            Err(e) => {
                self.failed = Some(format!("surface buffer: {e}"));
                return self.finish(el);
            }
        };
        let platform = render::frame(&self.ctx, &mut self.sw, app, raw, &mut buf, size.width as usize, size.height as usize);
        run.egui.handle_platform_output(&run.window, platform);
        let shot = app.shot_now.then(|| render::to_rgba(&buf));
        let _ = buf.present();
        self.last_frame = Instant::now();
        #[cfg(debug_assertions)]
        eprintln!("nook: frame {:.2} ms ({}x{})", started.elapsed().as_secs_f64() * 1000.0, size.width, size.height);
        let _ = started;

        if let Some(rgba) = shot {
            app.shot_now = false;
            if let Some(path) = self.args.shot.clone() {
                let png = crate::png::encode_rgba(size.width, size.height, &rgba);
                match std::fs::write(&path, png) {
                    Ok(()) => eprintln!("nook: wrote {} ({}x{})", path.display(), size.width, size.height),
                    Err(e) => eprintln!("nook: cannot write {}: {e}", path.display()),
                }
            }
            if let Some(n) = self.args.bench_frames {
                bench(&self.ctx, &mut self.sw, app, run, n);
            }
            app.close = true;
        }
        if app.close {
            self.finish(el);
        }
    }
}

/// Render the current screen `n` times and print median timings to stderr.
fn bench(ctx: &Context, sw: &mut EguiSoftwareRender, app: &mut NookApp, run: &mut Running, n: u32) {
    let ppp = run.window.scale_factor() as f32;
    let size = run.window.inner_size();
    let (w, h) = (size.width as usize, size.height as usize);
    let (steady, full) = render::bench(ctx, sw, app, ppp, w, h, n);
    let mut present = Vec::new();
    for _ in 0..n {
        let t = Instant::now();
        if let Ok(b) = run.surface.buffer_mut() {
            let _ = b.present();
        }
        present.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    eprintln!("nook: bench {w}x{h}: render median {steady:.2} ms unchanged / {full:.2} ms full redraw, present median {:.2} ms ({n} frames)", render::median(&mut present));
    let (steady, full) = render::bench(ctx, sw, app, ppp, 2560, 1440, n);
    eprintln!("nook: bench 2560x1440: render median {steady:.2} ms unchanged / {full:.2} ms full redraw ({n} frames, grid resized to fit)");
}

fn snapshot(window: &Window) -> Option<Placement> {
    if window.is_maximized() || window.is_minimized().unwrap_or(false) {
        return None;
    }
    let pos = window.outer_position().ok()?;
    let size = window.inner_size();
    Some(Placement { x: pos.x, y: pos.y, width: size.width, height: size.height, maximized: false })
}

impl ApplicationHandler<UserEvent> for Runner {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.run.is_none() {
            if let Err(e) = self.create(el) {
                self.failed = Some(e);
                el.exit();
            }
        }
    }

    fn user_event(&mut self, _el: &ActiveEventLoop, event: UserEvent) {
        let UserEvent::Repaint(when) = event;
        self.due = Some(self.due.map_or(when, |d| d.min(when)));
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => return self.finish(el),
            WindowEvent::RedrawRequested => return self.redraw(el),
            _ => {}
        }
        let Some(run) = self.run.as_mut() else { return };
        let layout = matches!(event, WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. });
        if matches!(event, WindowEvent::Moved(_) | WindowEvent::Resized(_)) {
            if let Some(p) = snapshot(&run.window) {
                self.normal = Some(p);
            }
        }
        let response = run.egui.on_window_event(&run.window, &event);
        if response.repaint || layout {
            self.due = Some(Instant::now());
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        let Some(due) = self.due else {
            return el.set_control_flow(ControlFlow::Wait);
        };
        let at = due.max(self.last_frame + MIN_FRAME);
        if Instant::now() >= at {
            self.due = None;
            if let Some(run) = &self.run {
                run.window.request_redraw();
            }
            el.set_control_flow(ControlFlow::Wait);
        } else {
            el.set_control_flow(ControlFlow::WaitUntil(at));
        }
    }
}

impl Drop for Runner {
    fn drop(&mut self) {
        if let Some(e) = &self.failed {
            eprintln!("nook: {e}");
        }
    }
}
