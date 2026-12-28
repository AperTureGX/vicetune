use super::*;

#[cfg(windows)]
use rust_glass::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
#[cfg(windows)]
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    UI::{
        HiDpi::GetDpiForWindow,
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

#[cfg(windows)]
#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(
        hwnd: isize,
        attr: u32,
        value: *const core::ffi::c_void,
        size: u32,
    ) -> i32;
}

// Native non-client hit tests run before press/move events can be batched
// by the frame limiter. No Rust pointers are retained by the window.
#[cfg(windows)]
pub fn native_frame(w: &Window, enabled: bool) {
    if let Ok(handle) = w.window_handle() {
        if let RawWindowHandle::Win32(raw) = handle.as_raw() {
            let hwnd = HWND(raw.hwnd.get() as _);
            unsafe {
                if enabled {
                    let _ = SetWindowSubclass(hwnd, Some(test_frame), 1, 0);
                    // Windows 11 DWM rounds the borderless window corners.
                    let corner: i32 = 2; // DWMWCP_ROUND
                    let _ = DwmSetWindowAttribute(
                        hwnd.0 as isize,
                        33, // DWMWA_WINDOW_CORNER_PREFERENCE
                        (&corner as *const i32).cast(),
                        std::mem::size_of::<i32>() as u32,
                    );
                } else {
                    let _ = RemoveWindowSubclass(hwnd, Some(test_frame), 1);
                }
            }
        }
    }
}

#[cfg(not(windows))]
pub fn native_frame(_w: &Window, _enabled: bool) {}

#[cfg(windows)]
unsafe extern "system" fn test_frame(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    if msg == WM_NCDESTROY {
        let _ = RemoveWindowSubclass(hwnd, Some(test_frame), id);
    }
    if msg == WM_NCHITTEST && !crate::mini::ACTIVE.load(std::sync::atomic::Ordering::Relaxed) {
        let mut r = RECT::default();
        if GetWindowRect(hwnd, &mut r).is_ok() {
            let scale = GetDpiForWindow(hwnd).max(96) as f32 / 96.;
            let x = (lp.0 as i16 as i32 - r.left) as f32 / scale;
            let y = ((lp.0 >> 16) as i16 as i32 - r.top) as f32 / scale;
            let w = (r.right - r.left) as f32 / scale;
            let h = (r.bottom - r.top) as f32 / scale;
            if !IsZoomed(hwnd).as_bool() {
                let edge = match (x < 7., x > w - 7., y < 7., y > h - 7.) {
                    (true, _, true, _) => Some(HTTOPLEFT),
                    (true, _, _, true) => Some(HTBOTTOMLEFT),
                    (_, true, true, _) => Some(HTTOPRIGHT),
                    (_, true, _, true) => Some(HTBOTTOMRIGHT),
                    (true, _, _, _) => Some(HTLEFT),
                    (_, true, _, _) => Some(HTRIGHT),
                    (_, _, true, _) => Some(HTTOP),
                    (_, _, _, true) => Some(HTBOTTOM),
                    _ => None,
                };
                if let Some(code) = edge {
                    return LRESULT(code as isize);
                }
            }
            if y < 36. && x < w - 168. {
                return LRESULT(HTCAPTION as isize);
            }
        }
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}

#[cfg(windows)]
pub fn controls(ctx: &mut Context, w: &Window) {
    if w.fullscreen().is_some() {
        return;
    }
    let a = ctx.screen;
    let id = Id::new("chrome");
    let layer = ctx.layer(id, Order::Bar);
    let top = sub(a, 6., 6., a.width() - 12., 29.);
    let mut ui = Ui::new(ctx, layer, id, top);
    text(
        &mut ui,
        rect(24., 7., 100., 26.),
        "ViceTune",
        13.,
        Weight::Bold,
        WHITE,
    );
    let mini = rect(a.right() - 134., 7., 26., 26.);
    if icon(&mut ui, "mini-open", mini, Icon::Window, tr("Mini player"), false) {
        crate::mini::request();
    }
    let focus = rect(a.right() - 164., 7., 26., 26.);
    if icon(&mut ui, "focus-open", focus, Icon::Eye, tr("Focus mode"), false) {
        crate::focus::request();
    }
    for (n, (col, label, i)) in [
        (0xffc457, "Minimize window", Icon::Minus),
        (0x58dc8e, "Maximize window", Icon::Expand),
        (0xff6968, "Close window", Icon::Close),
    ]
    .into_iter()
    .enumerate()
    {
        let b = rect(a.right() - 100. + n as f32 * 29., 7., 26., 26.);
        let (r, t) = hit(&mut ui, label, b, label);
        let d = press(&mut ui, &r);
        let mut p = ui.painter();
        p.fill(b.shrink(6.5 - 2. * t + d), Corner::Capsule, Color::hex(col));
        if t > 0.02 {
            p.icon(b.center(), 12., i, INK.fade(t))
        }
        if r.clicked() {
            match n {
                0 => w.set_minimized(true),
                1 => w.set_maximized(!w.is_maximized()),
                _ => ui
                    .ctx
                    .host_commands
                    .push(rust_glass::context::HostCommand::Close),
            }
        }
    }
}

#[cfg(not(windows))]
pub fn controls(_ctx: &mut Context, _w: &Window) {}

/// Rounded five-bar mark matching the native title strip.
pub fn app_icon() -> rust_glass::WindowIcon {
    // ViceTune's logo, decoded from the PNG built into the program.
    let png = include_bytes!("../../../assets/vicetune_icon_64.png");
    match image::load_from_memory(png) {
        Ok(img) => {
            let img = img.to_rgba8();
            rust_glass::WindowIcon {
                width: img.width(),
                height: img.height(),
                rgba: img.into_raw(),
            }
        }
        Err(_) => rust_glass::WindowIcon {
            width: 1,
            height: 1,
            rgba: vec![0, 0, 0, 0],
        },
    }
}
