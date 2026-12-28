//! The windows that the pet is shown in.

use super::{NAME, check, create_window, wide};
use anyhow::{Context, Result};
use cheese_pointer::pet::Pet;
use cheese_pointer::render::{self, Look};
use glam::{IVec2, Vec2};
use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::LazyLock;
use std::time::{Duration, Instant};
use tiny_skia::PixmapMut;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, HBITMAP, HDC,
    HGDIOBJ, MONITOR_DEFAULTTONEAREST, MonitorFromPoint, SelectObject,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, DispatchMessageW, GA_ROOT, GW_HWNDPREV, GetAncestor, GetWindow, HWND_TOPMOST,
    IsWindowVisible, MSG, PM_REMOVE, PeekMessageW, SW_HIDE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_SHOWWINDOW, SetWindowPos, ShowWindow, ULW_ALPHA, UpdateLayeredWindow, WM_CLOSE,
    WM_DPICHANGED, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WindowFromPoint,
};

/// The number of dots per inch that Windows calls a scale of 100 %.
const PLAIN_DPI: f32 = 96.0;

/// How often to get back above other windows that also want to be above all others,
/// should they have got there without being noticed.
const RAISE: Duration = Duration::from_secs(1);

/// How long to put up with a window that has got in front of ours right after we were.
/// If it wants to be there as much as we do, the two must not keep the computer busy.
const TRUCE: Duration = Duration::from_millis(5);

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

/// The layer of the windows of ordinary programs, no matter how they are ordered there.
const LOWEST_LAYER: u32 = 1;

/// Windows has several layers of windows, and those in the higher ones, such as the start
/// menu, are always in front of those in the lower ones. The taskbar changes between them.
///
/// The function that tells the layer has always been there since Windows 8, but Microsoft
/// does not document it. Should it ever go away, all windows count as ordinary ones.
fn layer(window: HWND) -> u32 {
    type GetWindowBand = unsafe extern "system" fn(HWND, *mut u32) -> i32;
    static LAYER_OF: LazyLock<Option<GetWindowBand>> = LazyLock::new(|| unsafe {
        let library = GetModuleHandleW(wide("user32.dll").as_ptr());
        let function = GetProcAddress(library, c"GetWindowBand".as_ptr().cast())?;
        Some(std::mem::transmute::<
            unsafe extern "system" fn() -> isize,
            GetWindowBand,
        >(function))
    });
    let mut layer = LOWEST_LAYER;
    if let Some(layer_of) = *LAYER_OF {
        unsafe { layer_of(window, &mut layer) };
    }
    layer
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

/// Shows the pet above all other windows.
pub struct Overlay {
    mouse: Sprite,
    /// Above the mouse, if there is any.
    cheese: Option<Sprite>,
    /// When the pet was last brought to the front. `None` while it is hidden.
    raised: Option<Instant>,
}

impl Overlay {
    pub fn new(with_cheese: bool) -> Result<Self> {
        Ok(Self {
            mouse: Sprite::new(NAME)?,
            cheese: with_cheese
                .then(|| Sprite::new("cheese-pointer cheese"))
                .transpose()?,
            raised: None,
        })
    }

    /// Shows the pet wherever it is now. `scale` is that of the display there.
    pub fn draw(&mut self, pet: &Pet, look: &Look, scale: f32) -> Result<()> {
        let tile = Tile::around(pet.tip() * scale, pet.reach() * scale);
        let origin = tile.corner.as_vec2() / scale;
        self.mouse.show(&tile, |target| {
            render::draw(pet, look, target, origin, scale);
        })?;
        if let (Some(sprite), Some(at)) = (&mut self.cheese, pet.cheese()) {
            let tile = Tile::around(at * scale, render::cheese_reach(pet) * scale);
            let origin = tile.corner.as_vec2() / scale;
            sprite.show(&tile, |target| {
                render::draw_cheese(pet, at, target, origin, scale);
            })?;
        }

        self.come_to_front();
        Ok(())
    }

    /// To be called whenever another window, such as a menu, may have got in front of
    /// the pet.
    pub fn stay_in_front(&mut self) {
        if self.raised.is_some() {
            self.come_to_front();
        }
    }

    fn come_to_front(&mut self) {
        // There is no point in remembering what could not be passed before. The taskbar can
        // be in a higher layer for a while when it is used, and stays in front of us when it
        // is back, without any change in the order that we could notice.
        let due = match self.raised {
            Some(at) if at.elapsed() < TRUCE => false,
            Some(at) if at.elapsed() < RAISE => self.is_behind(),
            _ => true,
        };
        if due {
            self.put_in_front();
            self.raised = Some(Instant::now());
        }
    }

    /// Whether there is a window in front of ours that does not have to be there.
    fn is_behind(&self) -> bool {
        self.in_front()
            .any(|w| unsafe { IsWindowVisible(w) } != 0 && layer(w) <= LOWEST_LAYER)
    }

    /// Whether another window is in front of ours at a physical position, now that ours
    /// are as far in front as they get.
    pub fn is_covered(&self, at: Vec2) -> bool {
        let at = at.floor().as_ivec2();
        // It looks through our own windows, as clicks do.
        let window = unsafe { GetAncestor(WindowFromPoint(POINT { x: at.x, y: at.y }), GA_ROOT) };
        !window.is_null() && (layer(window) > LOWEST_LAYER || self.in_front().any(|w| w == window))
    }

    /// The windows of others that are in front of any of ours, visible or not.
    fn in_front(&self) -> impl Iterator<Item = HWND> {
        /// More than there are. The order may change while we go through it, which must
        /// not keep us going around in circles.
        const LIMIT: usize = 1000;
        let next = |window: &HWND| Some(unsafe { GetWindow(*window, GW_HWNDPREV) });
        std::iter::successors(Some(self.mouse.window), next)
            .take(LIMIT)
            .take_while(|w| !w.is_null())
            .filter(|&w| self.sprites().all(|s| s.window != w))
    }

    fn put_in_front(&self) {
        // One below the other, as their order must not be wrong even for a moment.
        let mut place = HWND_TOPMOST;
        for sprite in self.sprites() {
            sprite.put_below(place);
            place = sprite.window;
        }
    }

    /// From the top to the bottom.
    fn sprites(&self) -> impl Iterator<Item = &Sprite> {
        self.cheese.iter().chain([&self.mouse])
    }

    /// Hides the pet until it is drawn again.
    pub fn hide(&mut self) {
        self.sprites().for_each(Sprite::hide);
        self.raised = None;
    }
}

/// A window with a picture that lets everything through that the user does.
struct Sprite {
    window: HWND,
    canvas: Option<Canvas>,
}

impl Sprite {
    fn new(name: &str) -> Result<Self> {
        // Neither clicks nor the keyboard nor the taskbar get to it.
        let style =
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
        Ok(Self {
            window: create_window(name, style, Some(answer))?,
            canvas: None,
        })
    }

    /// Has `paint` fill the tile. It is not seen before the window gets its place
    /// among the others.
    fn show(&mut self, tile: &Tile, paint: impl FnOnce(&mut PixmapMut)) -> Result<()> {
        let &Tile { corner, side } = tile;
        let canvas = match self.canvas.take() {
            Some(canvas) if canvas.side == side => canvas,
            _ => Canvas::new(side)?,
        };
        let canvas = self.canvas.insert(canvas);
        canvas.paint(paint)?;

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
        check(updated != 0, "cannot show a picture")
    }

    /// Puts it directly below another window, or in front of all with `HWND_TOPMOST`,
    /// and makes it visible if it is not yet.
    fn put_below(&self, place: HWND) {
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
        unsafe { SetWindowPos(self.window, place, 0, 0, 0, 0, flags) };
    }

    fn hide(&self) {
        unsafe { ShowWindow(self.window, SW_HIDE) };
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
    /// The surroundings of a place, such as the tip of the nose. The side only depends on `reach`.
    fn around(at: Vec2, reach: f32) -> Self {
        Self {
            corner: (at - reach).floor().as_ivec2(),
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
