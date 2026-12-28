//! The icon next to the clock, which is the only thing about the program that one can
//! click on.

use super::{NAME, check, wide};
use anyhow::Result;
use cheese_pointer::pet::{Pet, Settings};
use cheese_pointer::render::{self, Look};
use glam::Vec2;
use std::ptr::{null, null_mut};
use std::time::Duration;
use tiny_skia::Pixmap;
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIcon, CreatePopupMenu, DestroyMenu, GetCursorPos, GetSystemMetrics, HICON,
    MF_STRING, PostMessageW, SM_CXSMICON, SetForegroundWindow, TPM_NONOTIFY, TPM_RETURNCMD,
    TrackPopupMenu, WM_APP, WM_NULL,
};

/// What Windows sends to the window when something happens to the icon.
pub const TOUCHED: u32 = WM_APP;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Pause,
    Quit,
}

pub struct Tray {
    window: HWND,
    icon: HICON,
}

impl Tray {
    /// `window` will be told when the icon is clicked on.
    pub fn new(window: HWND, look: &Look) -> Result<Self> {
        Ok(Self {
            window,
            icon: icon(look)?,
        })
    }

    /// To be called again whenever there is a new taskbar. There may be none yet when
    /// the program is started along with Windows, so failing is not an error.
    pub fn show(&self) {
        let mut data = identity(self.window);
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        data.uCallbackMessage = TOUCHED;
        data.hIcon = self.icon;
        for (to, from) in data.szTip.iter_mut().zip(wide(NAME)) {
            *to = from;
        }
        unsafe { Shell_NotifyIconW(NIM_ADD, &data) };
    }

    /// Lets the user choose from the menu, and returns when they have done so.
    pub fn ask(&self, paused: bool) -> Option<Choice> {
        let pause = wide(if paused { "Resume" } else { "Pause" });
        let quit = wide("Quit");
        let mut at = POINT::default();
        let chosen = unsafe {
            let menu = CreatePopupMenu();
            AppendMenuW(menu, MF_STRING, 1, pause.as_ptr());
            AppendMenuW(menu, MF_STRING, 2, quit.as_ptr());
            GetCursorPos(&mut at);
            // Without this and the message afterwards, the menu would stay when the
            // user clicks somewhere else, as the documentation of the function says.
            SetForegroundWindow(self.window);
            let flags = TPM_RETURNCMD | TPM_NONOTIFY;
            let chosen = TrackPopupMenu(menu, flags, at.x, at.y, 0, self.window, null());
            PostMessageW(self.window, WM_NULL, 0, 0);
            DestroyMenu(menu);
            chosen
        };
        match chosen {
            1 => Some(Choice::Pause),
            2 => Some(Choice::Quit),
            _ => None,
        }
    }
}

/// Takes the icon away that belongs to `window`. It would stay behind otherwise until
/// the user points at it.
pub fn remove(window: HWND) {
    unsafe { Shell_NotifyIconW(NIM_DELETE, &identity(window)) };
}

fn identity(window: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window,
        ..Default::default()
    }
}

/// The mouse as the user has it, but with a big head, seen from the side.
fn icon(look: &Look) -> Result<HICON> {
    /// How much of the pet is in the picture, in its logical pixels, and where the
    /// picture begins as seen from the tip of the nose.
    const EXTENT: f32 = 46.0;
    const CORNER: Vec2 = Vec2::new(-4.0, -34.0);

    let settings = Settings {
        head: 0.45,
        plumpness: 1.0,
        ..Settings::default()
    };
    let mut pet = Pet::new(settings, Vec2::ZERO);
    for i in 0..36 {
        let way = Vec2::new(-5.0, 10.0 / 3.0) * i.min(12) as f32;
        pet.update(Duration::from_micros(16_667), way, &[]);
    }

    let side = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16);
    let mut picture = Pixmap::new(side as u32, side as u32).expect("it is small");
    let origin = pet.tip() + CORNER;
    let scale = side as f32 / EXTENT;
    render::draw(&pet, look, &mut picture.as_mut(), origin, scale);
    // Unlike the picture in a window, that of an icon is not premultiplied.
    let pixels: Vec<u8> = (picture.pixels().iter().map(|p| p.demultiply()))
        .flat_map(|p| [p.blue(), p.green(), p.red(), p.alpha()])
        .collect();
    // It has one bit per pixel in lines of whole 16-bit words. Windows ignores it as
    // the picture has an alpha channel, but wants to have it.
    let mask = vec![0; (side as usize).div_ceil(16) * 2 * side as usize];
    let icon = unsafe {
        CreateIcon(
            null_mut(),
            side,
            side,
            1,
            32,
            mask.as_ptr(),
            pixels.as_ptr(),
        )
    };
    check(!icon.is_null(), "cannot create the icon for the taskbar")?;
    Ok(icon)
}
