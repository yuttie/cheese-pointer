//! The window that the mouse is shown in.

use super::{NAME, check, wide};
use anyhow::{Context, Result};
use cheese_pointer::pet::Pet;
use cheese_pointer::render::{self, Look};
use glam::{IVec2, Vec2};
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use tiny_skia::PixmapMut;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, HBITMAP, HDC,
    HGDIOBJ, MONITOR_DEFAULTTONEAREST, MonitorFromPoint, SelectObject,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, HWND_TOPMOST, MSG, PM_REMOVE, PeekMessageW,
    RegisterClassW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SetWindowPos,
    ULW_ALPHA, UpdateLayeredWindow, WM_CLOSE, WM_DPICHANGED, WNDCLASSW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

/// The number of dots per inch that Windows calls a scale of 100 %.
const PLAIN_DPI: f32 = 96.0;

/// How often to get back above other windows that also want to be above all others,
/// such as the taskbar.
const RAISE: Duration = Duration::from_secs(1);

/// How many physical pixels a logical one has on the display at, or closest to, a
/// physical position.
pub fn scale_at(at: Vec2) -> f32 {
    let at = at.floor().as_ivec2();
    let (mut x, mut y) = (0, 0);
    let result = unsafe {
        let monitor = MonitorFromPoint(POINT { x: at.x, y: at.y }, MONITOR_DEFAULTTONEAREST);
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y)
    };
    if result < 0 {
        1.0
    } else {
        x as f32 / PLAIN_DPI
    }
}

/// Handles everything that Windows has sent to the windows of this thread.
pub fn answer_messages() {
    let mut message = MSG::default();
    unsafe {
        while PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) != 0 {
            DispatchMessageW(&message);
        }
    }
}

pub struct Overlay {
    window: HWND,
    canvas: Option<Canvas>,
    /// `None` before it is shown.
    raised: Option<Instant>,
}

impl Overlay {
    pub fn new() -> Result<Self> {
        let name = wide(NAME);
        let window = unsafe {
            let instance = GetModuleHandleW(null());
            let class = WNDCLASSW {
                lpfnWndProc: Some(answer),
                hInstance: instance,
                lpszClassName: name.as_ptr(),
                ..Default::default()
            };
            check(
                RegisterClassW(&class) != 0,
                "cannot register the window class",
            )?;
            CreateWindowExW(
                // Neither clicks nor the keyboard nor the taskbar get to it.
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOOLWINDOW
                    | WS_EX_TOPMOST,
                name.as_ptr(),
                name.as_ptr(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                instance,
                null(),
            )
        };
        check(!window.is_null(), "cannot create the window of the mouse")?;
        Ok(Self {
            window,
            canvas: None,
            raised: None,
        })
    }

    /// Shows the pet wherever it is now. `scale` is that of the display there.
    pub fn draw(&mut self, pet: &Pet, look: &Look, scale: f32) -> Result<()> {
        let Tile { corner, side } = Tile::around(pet.tip() * scale, pet.reach() * scale);
        let canvas = match self.canvas.take() {
            Some(canvas) if canvas.side == side => canvas,
            _ => Canvas::new(side)?,
        };
        let canvas = self.canvas.insert(canvas);
        canvas.paint(|target| {
            render::draw(pet, look, target, corner.as_vec2() / scale, scale);
        })?;

        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        // The new picture and the new position take effect together.
        let updated = unsafe {
            UpdateLayeredWindow(
                self.window,
                null_mut(),
                &POINT {
                    x: corner.x,
                    y: corner.y,
                },
                &SIZE { cx: side, cy: side },
                canvas.context,
                &POINT { x: 0, y: 0 },
                0,
                &blend,
                ULW_ALPHA,
            )
        };
        check(updated != 0, "cannot show the mouse")?;
        if self.raised.is_none_or(|raised| raised.elapsed() >= RAISE) {
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
            unsafe { SetWindowPos(self.window, HWND_TOPMOST, 0, 0, 0, 0, flags) };
            self.raised = Some(Instant::now());
        }
        Ok(())
    }
}

unsafe extern "system" fn answer(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        // We choose the size ourselves, and it is not for others to close.
        WM_DPICHANGED | WM_CLOSE => 0,
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

/// The square that the picture covers, in physical pixels.
#[derive(Debug, PartialEq)]
struct Tile {
    corner: IVec2,
    side: i32,
}

impl Tile {
    /// The surroundings of the nose. The side only depends on `reach`.
    fn around(nose: Vec2, reach: f32) -> Self {
        Self {
            corner: (nose - reach).floor().as_ivec2(),
            side: (2.0 * reach).ceil() as i32 + 1,
        }
    }
}

/// A picture in memory that Windows can put into a window.
struct Canvas {
    side: i32,
    context: HDC,
    bitmap: HBITMAP,
    /// What the context has held before, which it must get back in the end.
    before: HGDIOBJ,
    /// They belong to the bitmap.
    pixels: *mut u8,
}

impl Canvas {
    fn new(side: i32) -> Result<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: side,
                // Negative means from top to bottom.
                biHeight: -side,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels: *mut c_void = null_mut();
        unsafe {
            let context = CreateCompatibleDC(null_mut());
            check(!context.is_null(), "cannot draw")?;
            let bitmap =
                CreateDIBSection(context, &info, DIB_RGB_COLORS, &mut pixels, null_mut(), 0);
            if let Err(e) = check(!bitmap.is_null(), "cannot get memory for the picture") {
                DeleteDC(context);
                return Err(e);
            }
            Ok(Self {
                side,
                context,
                bitmap,
                before: SelectObject(context, bitmap),
                pixels: pixels.cast(),
            })
        }
    }

    fn paint(&mut self, paint: impl FnOnce(&mut PixmapMut)) -> Result<()> {
        let side = self.side as usize;
        // Windows only reads them, and only while we have it show the picture.
        let pixels = unsafe { std::slice::from_raw_parts_mut(self.pixels, side * side * 4) };
        let mut pixmap = PixmapMut::from_bytes(pixels, side as u32, side as u32)
            .context("the picture has no size")?;
        paint(&mut pixmap);
        // tiny-skia writes RGBA, while Windows takes BGRA.
        (pixels.as_chunks_mut::<4>().0.iter_mut()).for_each(|p| p.swap(0, 2));
        Ok(())
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.context, self.before);
            DeleteObject(self.bitmap);
            DeleteDC(self.context);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_cover_the_reach_and_keep_their_size() {
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
            let reach = 97.3 * scale;
            let side = Tile::around(Vec2::ZERO, reach).side;
            for x in -300..300 {
                let nose = Vec2::new(x as f32 * 0.7, 700.0 - x as f32 * 0.3);
                let tile = Tile::around(nose, reach);
                let low = tile.corner.as_vec2();
                assert!((nose - reach).cmpge(low).all());
                assert!((nose + reach).cmple(low + side as f32).all());
                assert_eq!(tile.side, side);
            }
        }
    }
}
