//! Hears of the buttons and the wheel, whatever window they are used in.
//!
//! This is raw input rather than a hook. Every movement of the cursor has to wait
//! for a hook, on the whole system, whereas raw input only gets a copy.

use super::{check, create_window};
use anyhow::{Context, Result};
use cheese_pointer::pet::{Button, Event};
use std::cell::OnceCell;
use std::ptr::null_mut;
use std::sync::mpsc::{Receiver, Sender, channel};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::Input::{
    GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT,
    RIDEV_INPUTSINK, RIM_TYPEMOUSE, RegisterRawInputDevices,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, DispatchMessageW, GetMessageW, GetSystemMetrics, MSG,
    RI_MOUSE_LEFT_BUTTON_DOWN, RI_MOUSE_LEFT_BUTTON_UP, RI_MOUSE_MIDDLE_BUTTON_DOWN,
    RI_MOUSE_MIDDLE_BUTTON_UP, RI_MOUSE_RIGHT_BUTTON_DOWN, RI_MOUSE_RIGHT_BUTTON_UP,
    RI_MOUSE_WHEEL, SM_SWAPBUTTON, WM_INPUT,
};

/// Starts to listen, in a thread of its own.
pub fn listen() -> Result<Receiver<Event>> {
    let (events, received) = channel();
    let (report, ready) = channel();
    std::thread::spawn(move || {
        EVENTS
            .with(|cell| cell.set(events))
            .expect("the thread is new");
        let result = register();
        let failed = result.is_err();
        if report.send(result).is_err() || failed {
            return;
        }
        let mut message = MSG::default();
        while unsafe { GetMessageW(&mut message, null_mut(), 0, 0) } > 0 {
            unsafe { DispatchMessageW(&message) };
        }
    });
    ready.recv().context("cannot listen to the buttons")??;
    Ok(received)
}

thread_local! {
    static EVENTS: OnceCell<Sender<Event>> = const { OnceCell::new() };
}

/// Has Windows send all input of all mice to a window that nobody sees.
fn register() -> Result<()> {
    let window = create_window("cheese-pointer listener", 0, Some(answer))?;
    let mice = RAWINPUTDEVICE {
        // A mouse on the page of generic desktop controls.
        usUsagePage: 1,
        usUsage: 2,
        // Even while another program has the focus.
        dwFlags: RIDEV_INPUTSINK,
        hwndTarget: window,
    };
    let size = size_of::<RAWINPUTDEVICE>() as u32;
    let registered = unsafe { RegisterRawInputDevices(&mice, 1, size) };
    check(registered != 0, "cannot listen to the buttons")
}

unsafe extern "system" fn answer(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_INPUT {
        let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
        if let Some((flags, data)) = raw_buttons(lparam as HRAWINPUT) {
            EVENTS.with(|sender| {
                for event in events(flags, data, swapped) {
                    // Nobody receives it when the program is about to end.
                    let _ = sender.get().map(|sender| sender.send(event));
                }
            });
        }
    }
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// What a mouse says about its buttons and its wheel: what has happened, and how far
/// the wheel was turned.
fn raw_buttons(input: HRAWINPUT) -> Option<(u32, i16)> {
    let mut data = RAWINPUT::default();
    let mut size = size_of::<RAWINPUT>() as u32;
    let header = size_of::<RAWINPUTHEADER>() as u32;
    let read =
        unsafe { GetRawInputData(input, RID_INPUT, (&raw mut data).cast(), &mut size, header) };
    if read == u32::MAX || data.header.dwType != RIM_TYPEMOUSE {
        return None;
    }
    let buttons = unsafe { data.data.mouse.Anonymous.Anonymous };
    Some((
        buttons.usButtonFlags.into(),
        buttons.usButtonData.cast_signed(),
    ))
}

/// `swapped` is whether the user has the left and the right button swapped. Windows
/// does that after raw input.
fn events(flags: u32, turned: i16, swapped: bool) -> impl Iterator<Item = Event> {
    let (left, right) = if swapped {
        (Button::Right, Button::Left)
    } else {
        (Button::Left, Button::Right)
    };
    let buttons = [
        (RI_MOUSE_LEFT_BUTTON_DOWN, Event::Press(left)),
        (RI_MOUSE_LEFT_BUTTON_UP, Event::Release(left)),
        (RI_MOUSE_RIGHT_BUTTON_DOWN, Event::Press(right)),
        (RI_MOUSE_RIGHT_BUTTON_UP, Event::Release(right)),
        (RI_MOUSE_MIDDLE_BUTTON_DOWN, Event::Press(Button::Middle)),
        (RI_MOUSE_MIDDLE_BUTTON_UP, Event::Release(Button::Middle)),
    ];
    // Windows counts away from the user, which is up. Touchpads send many small turns.
    let scroll = Event::Scroll(-i32::from(turned.signum()));
    let scrolled = flags & RI_MOUSE_WHEEL != 0 && turned != 0;
    (buttons.into_iter())
        .filter(move |(flag, _)| flags & flag != 0)
        .map(|(_, event)| event)
        .chain(scrolled.then_some(scroll))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(flags: u32, turned: i16, swapped: bool) -> Vec<Event> {
        events(flags, turned, swapped).collect()
    }

    #[test]
    fn movements_are_no_events() {
        assert_eq!(heard(0, 0, false), []);
        // The data only means something along with the flag of the wheel.
        assert_eq!(heard(0, 120, false), []);
    }

    #[test]
    fn one_report_may_tell_of_several_buttons() {
        let flags = RI_MOUSE_LEFT_BUTTON_UP | RI_MOUSE_MIDDLE_BUTTON_DOWN;
        let both = [Event::Release(Button::Left), Event::Press(Button::Middle)];
        assert_eq!(heard(flags, 0, false), both);
    }

    #[test]
    fn swapped_buttons_are_what_the_user_takes_them_for() {
        let pressed = [Event::Press(Button::Right)];
        assert_eq!(heard(RI_MOUSE_LEFT_BUTTON_DOWN, 0, true), pressed);
        assert_eq!(heard(RI_MOUSE_RIGHT_BUTTON_DOWN, 0, false), pressed);
    }

    #[test]
    fn turning_the_wheel_away_scrolls_up() {
        assert_eq!(heard(RI_MOUSE_WHEEL, 120, false), [Event::Scroll(-1)]);
        assert_eq!(heard(RI_MOUSE_WHEEL, -7, false), [Event::Scroll(1)]);
    }
}
