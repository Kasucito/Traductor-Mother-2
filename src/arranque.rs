//! Apertura limpia en Windows.
//!
//! Con `with_maximized(true)`, winit enseña la ventana vacía al crearla, la esconde mientras
//! carga, la vuelve a enseñar pequeña y entonces la agranda. Aquí se crea normal, se tapa con
//! DWM (existe y dibuja, pero no se ve), se maximiza y se destapa ya pintada.

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::ffi::c_void;

const TRANSITIONS_FORCEDISABLED: u32 = 3;
const CLOAK: u32 = 13;

#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(hwnd: isize, attribute: u32, value: *const c_void, size: u32) -> i32;
}

/// Ventana tapada. Al soltarla se destapa, así que nunca puede quedarse invisible.
pub struct Cover(isize);

fn set(hwnd: isize, attribute: u32, on: bool) -> bool {
    let v: i32 = on.into();
    // SAFETY: `hwnd` es la ventana de este proceso y `v` vive durante toda la llamada.
    unsafe { DwmSetWindowAttribute(hwnd, attribute, (&v as *const i32).cast(), 4) >= 0 }
}

impl Cover {
    pub fn new(window: &impl HasWindowHandle) -> Option<Self> {
        let RawWindowHandle::Win32(h) = window.window_handle().ok()?.as_raw() else { return None };
        let c = Cover(h.hwnd.get());
        set(c.0, TRANSITIONS_FORCEDISABLED, true);
        set(c.0, CLOAK, true);
        Some(c)
    }
}

impl Drop for Cover {
    fn drop(&mut self) {
        set(self.0, CLOAK, false);
        set(self.0, TRANSITIONS_FORCEDISABLED, false);
    }
}
