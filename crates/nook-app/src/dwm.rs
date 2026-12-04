//! Dark title bar and caption colour through DWM (Windows 11). Failures are ignored: an older
//! Windows just keeps its normal title bar.

use winit::window::Window;

#[cfg(windows)]
pub fn style_title_bar(window: &Window) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;

    let Ok(handle) = window.window_handle() else { return };
    let RawWindowHandle::Win32(h) = handle.as_raw() else { return };
    let hwnd = h.hwnd.get() as _;
    let (b, g, r) = (nook_core::palette::BG_BAR.2, nook_core::palette::BG_BAR.1, nook_core::palette::BG_BAR.0);
    let set = |attr: u32, value: u32| {
        // SAFETY: `hwnd` is the live window of this process, `value` outlives the call.
        unsafe { DwmSetWindowAttribute(hwnd, attr as _, std::ptr::from_ref(&value).cast(), 4) };
    };
    set(20, 1); // DWMWA_USE_IMMERSIVE_DARK_MODE
    set(35, colorref(r, g, b)); // DWMWA_CAPTION_COLOR
}

#[cfg(not(windows))]
pub fn style_title_bar(_window: &Window) {}

/// COLORREF is `0x00BBGGRR`.
#[cfg_attr(not(windows), allow(dead_code))]
fn colorref(r: u8, g: u8, b: u8) -> u32 {
    u32::from(b) << 16 | u32::from(g) << 8 | u32::from(r)
}

#[cfg(test)]
mod tests {
    #[test]
    fn colorref_is_bgr() {
        assert_eq!(super::colorref(0x14, 0x18, 0x1F), 0x001F_1814);
    }
}
