//! One frame: egui pass, tessellation, CPU raster into a `0RGB` pixel buffer. Also the
//! off-screen timing loop behind `--bench-frames`.

use std::time::Instant;

use egui::{Context, PlatformOutput, Pos2, RawInput, Rect, ViewportId, ViewportInfo, vec2};
use egui_software_backend::{BufferMutRef, EguiSoftwareRender};

use crate::app::NookApp;

/// Run `app` for one pass and rasterise it into `buf` (`w * h` pixels, softbuffer's `0RGB`).
pub fn frame(ctx: &Context, sw: &mut EguiSoftwareRender, app: &mut NookApp, raw: RawInput, buf: &mut [u32], w: usize, h: usize) -> PlatformOutput {
    let out = ctx.run_ui(raw, |ui| app.ui(ui));
    let prims = ctx.tessellate(out.shapes, out.pixels_per_point);
    buf.fill(0);
    let mut target = BufferMutRef::new(bytemuck::cast_slice_mut(buf), w, h);
    sw.render(&mut target, &prims, &out.textures_delta, out.pixels_per_point);
    out.platform_output
}

/// `0RGB` pixels to RGBA bytes (opaque).
pub fn to_rgba(buf: &[u32]) -> Vec<u8> {
    buf.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255]).collect()
}

fn raw_input(w: usize, h: usize, ppp: f32, time: f64) -> RawInput {
    let mut raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w as f32 / ppp, h as f32 / ppp))), focused: true, time: Some(time), ..Default::default() };
    raw.viewports.insert(ViewportId::ROOT, ViewportInfo { native_pixels_per_point: Some(ppp), ..Default::default() });
    raw
}

pub fn median(v: &mut [f64]) -> f64 {
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(0.0)
}

/// Median milliseconds per frame (pass + tessellate + raster, no present) at `w` x `h`:
/// `(unchanged screen, full redraw)`. The rasteriser caches primitives, so an unchanged
/// screen is cheap; alternating the width by one pixel clears its cache and forces a full
/// redraw each frame.
pub fn bench(ctx: &Context, sw: &mut EguiSoftwareRender, app: &mut NookApp, ppp: f32, w: usize, h: usize, n: u32) -> (f64, f64) {
    let t0 = Instant::now();
    let mut run = |alternate: bool| {
        let mut bufs = [vec![0u32; w * h], vec![0u32; (w + 1) * h]];
        let mut times = Vec::new();
        for i in 0..n {
            let which = usize::from(alternate && i % 2 == 1);
            let ww = w + which;
            let start = Instant::now();
            frame(ctx, sw, app, raw_input(ww, h, ppp, t0.elapsed().as_secs_f64()), &mut bufs[which], ww, h);
            times.push(start.elapsed().as_secs_f64() * 1000.0);
        }
        median(&mut times)
    };
    (run(false), run(true))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgba_from_0rgb() {
        assert_eq!(to_rgba(&[0x0011_2233, 0x00FF_0000]), vec![0x11, 0x22, 0x33, 255, 0xFF, 0, 0, 255]);
    }

    #[test]
    fn median_picks_the_middle() {
        assert_eq!(median(&mut [5.0, 1.0, 3.0]), 3.0);
        assert_eq!(median(&mut []), 0.0);
    }
}
