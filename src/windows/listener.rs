//! Hears of all that happens around the mouse: of the buttons and the wheel, whatever
//! window they are used in, of other windows that open, and of the icon next to the clock.
//!
//! It has a thread of its own, so that the mouse does not freeze while the menu of the
//! icon is open.
//!
//! The buttons come from raw input rather than from a hook. Every movement of the cursor
//! has to wait for a hook, on the whole system, whereas raw input only gets a copy.

use super::tray::{self, Choice, Tray};
use super::{Notice, check, create_window, wide};
use anyhow::{Context, Result, ensure};
use cheese_pointer::pet::{Button, Event};
use cheese_pointer::render::Look;
use std::cell::{Cell, OnceCell};
use std::ptr::null_mut;
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows_sys::Win32::UI::Input::{
    GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT,
    RIDEV_INPUTSINK, RIM_TYPEMOUSE, RegisterRawInputDevices,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, DispatchMessageW, EVENT_OBJECT_REORDER, EVENT_OBJECT_SHOW, GA_PARENT,
    GetAncestor, GetDesktopWindow, GetMessageW, GetSystemMetrics, MSG, OBJID_WINDOW,
    RI_MOUSE_LEFT_BUTTON_DOWN, RI_MOUSE_LEFT_BUTTON_UP, RI_MOUSE_MIDDLE_BUTTON_DOWN,
    RI_MOUSE_MIDDLE_BUTTON_UP, RI_MOUSE_RIGHT_BUTTON_DOWN, RI_MOUSE_RIGHT_BUTTON_UP,
    RI_MOUSE_WHEEL, RegisterWindowMessageW, SM_SWAPBUTTON, WINEVENT_OUTOFCONTEXT, WM_CLOSE,
    WM_INPUT, WM_LBUTTONUP, WM_RBUTTONUP,
};

pub struct Listener {
    thread: JoinHandle<()>,
    window: HWND,
}

impl Listener {
    pub fn start(notices: Sender<Notice>, look: Look) -> Result<Self> {
        let (report, ready) = channel();
        let thread = std::thread::spawn(move || {
            // A handle may go to another thread, but its type does not tell.
            let result = open(notices, &look).map(|window| window as usize);
            let failed = result.is_err();
            if report.send(result).is_err() || failed {
                return;
            }
            let mut message = MSG::default();
            while unsafe { GetMessageW(&mut message, null_mut(), 0, 0) } > 0 {
                unsafe { DispatchMessageW(&message) };
            }
        });
        let window = ready.recv().context("cannot listen to the buttons")??;
        Ok(Self {
            thread,
            window: window as HWND,
        })
    }

    /// Fails if there will be no notices any more.
    pub fn check(&self) -> Result<()> {
        ensure!(
            !self.thread.is_finished(),
            "Nobody listens to the buttons any more."
        );
        Ok(())
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        tray::remove(self.window);
    }
}

thread_local! {
    static STATE: OnceCell<State> = const { OnceCell::new() };
}

struct State {
    notices: Sender<Notice>,
    tray: Tray,
    paused: Cell<bool>,
    /// The message that says that there is a new taskbar.
    new_taskbar: u32,
}

/// Has Windows send everything to a window that nobody sees.
fn open(notices: Sender<Notice>, look: &Look) -> Result<HWND> {
    let window = create_window("cheese-pointer listener", 0, Some(answer))?;
    let state = State {
        notices,
        tray: Tray::new(window, look)?,
        paused: Cell::new(false),
        new_taskbar: unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) },
    };
    state.tray.show();
    STATE.with(|cell| cell.set(state).ok().expect("the thread is new"));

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
    if let Err(e) = check(registered != 0, "cannot listen to the buttons") {
        tray::remove(window);
        return Err(e);
    }

    // They come through the messages of this thread. Should Windows refuse, the mouse
    // only takes until its next picture to get back in front of a new window.
    let (first, last) = (EVENT_OBJECT_SHOW, EVENT_OBJECT_REORDER);
    unsafe {
        SetWinEventHook(
            first,
            last,
            null_mut(),
            Some(windows_changed),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        )
    };
    Ok(window)
}

/// Whether something about a window may have put another in front of all others.
/// Windows also tells about everything inside of windows.
fn is_new_order(event: u32, window: HWND, object: i32) -> bool {
    let desktop = unsafe { GetDesktopWindow() };
    match event {
        EVENT_OBJECT_SHOW => {
            object == OBJID_WINDOW && unsafe { GetAncestor(window, GA_PARENT) } == desktop
        },
        // This is told about what the reordered windows are in.
        EVENT_OBJECT_REORDER => window == desktop,
        _ => false,
    }
}

unsafe extern "system" fn windows_changed(
    _hook: HWINEVENTHOOK,
    event: u32,
    window: HWND,
    object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    if is_new_order(event, window, object) {
        STATE.with(|state| {
            if let Some(state) = state.get() {
                state.tell(Notice::Reordered);
            }
        });
    }
}

impl State {
    /// Returns whether that was all there is to do about the message.
    fn hear(&self, message: u32, lparam: LPARAM) -> bool {
        match message {
            WM_INPUT => {
                let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
                if let Some((flags, turned)) = raw_buttons(lparam as HRAWINPUT) {
                    events(flags, turned, swapped).for_each(|e| self.tell(Notice::Input(e)));
                }
                // Windows wants to clean up.
                false
            },
            tray::TOUCHED => {
                if matches!(lparam as u32, WM_LBUTTONUP | WM_RBUTTONUP) {
                    self.ask();
                }
                true
            },
            // This is how `taskkill` asks a program to end.
            WM_CLOSE => {
                self.tell(Notice::Quit);
                true
            },
            _ if message == self.new_taskbar => {
                self.tray.show();
                true
            },
            _ => false,
        }
    }

    fn ask(&self) {
        match self.tray.ask(self.paused.get()) {
            Some(Choice::Pause) => {
                self.paused.set(!self.paused.get());
                self.tell(Notice::Pause(self.paused.get()));
            },
            Some(Choice::Quit) => self.tell(Notice::Quit),
            None => {},
        }
    }

    fn tell(&self, notice: Notice) {
        // Nobody receives it when the program is about to end.
        let _ = self.notices.send(notice);
    }
}

unsafe extern "system" fn answer(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // There is no state yet while the window is being created.
    let done = STATE.with(|state| (state.get()).is_some_and(|s| s.hear(message, lparam)));
    if done {
        return 0;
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
