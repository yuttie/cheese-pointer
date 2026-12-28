//! The Windows backend.
//!
//! The mouse is in a small window of its own that lies above all others and lets
//! clicks through. It is no larger than the mouse and moves along with it. So is the
//! cheese that it may run after.
//!
//! Windows has no logical space that spans all displays, so positions are physical
//! pixels here. The pet gets them divided by the scale of the display that it is on.

mod concealer;
mod listener;
mod overlay;
mod pacer;
mod tray;

use crate::config::{Args, Config};
use anyhow::{Context, Result, bail};
use cheese_pointer::pet::{Event, Pet, Role};
use cheese_pointer::render::Look;
use clap::Parser;
use concealer::Concealer;
use glam::Vec2;
use listener::Listener;
use overlay::Overlay;
use pacer::Pacer;
use std::process::ExitCode;
use std::ptr::{null, null_mut};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HWND, POINT};
use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole, FreeConsole};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, GetCursorPos, MB_ICONERROR, MB_ICONINFORMATION, MESSAGEBOX_STYLE, MessageBoxW,
    RegisterClassW, WINDOW_EX_STYLE, WNDCLASSW, WNDPROC, WS_POPUP,
};

const NAME: &str = "cheese-pointer";

/// How often to look for the cursor while nothing moves.
const POLL: Duration = Duration::from_millis(16);

/// How long to wait for the display while something moves. It may be switched off.
const LONGEST_FRAME: Duration = Duration::from_millis(100);

/// What other threads have to tell the one that has the mouse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Notice {
    Input(Event),
    /// Another window may be in front now.
    Reordered,
    /// The display is ready for the next picture.
    Frame,
    Pause(bool),
    Quit,
}

pub fn main() -> ExitCode {
    // Before there is any window. It fails if the user has overridden it in the
    // properties of the program, and then that is what they want.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    std::panic::set_hook(Box::new(|panic| {
        // The user needs it to close the message.
        concealer::show();
        show(&format!("This is a bug. {panic}"), MB_ICONERROR);
    }));

    // There is one if we were started from it rather than with a double click.
    let console = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } != 0;
    let args = match Args::try_parse() {
        Ok(args) => args,
        Err(e) => {
            if !console || e.print().is_err() {
                let failed = e.use_stderr();
                let icon = if failed {
                    MB_ICONERROR
                } else {
                    MB_ICONINFORMATION
                };
                show(&e.to_string(), icon);
            }
            return ExitCode::from(e.exit_code() as u8);
        },
    };
    let config = Config::load(args);
    if console {
        // It would take us with it when it is closed.
        unsafe { FreeConsole() };
    }
    match config.and_then(run) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            show(&format!("{e:#}"), MB_ICONERROR);
            ExitCode::FAILURE
        },
    }
}

fn show(text: &str, icon: MESSAGEBOX_STYLE) {
    let (text, title) = (wide(text), wide(NAME));
    unsafe { MessageBoxW(null_mut(), text.as_ptr(), title.as_ptr(), icon) };
}

/// Text as Windows takes it.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Most functions of Windows only tell whether they have failed; the reason is to be
/// asked for right afterwards.
fn check(succeeded: bool, failure: &'static str) -> Result<()> {
    if succeeded {
        return Ok(());
    }
    Err(std::io::Error::last_os_error()).context(failure)
}

/// Creates a window that is not shown yet, of a new kind that `answer` handles the
/// messages for.
fn create_window(name: &str, style: WINDOW_EX_STYLE, answer: WNDPROC) -> Result<HWND> {
    let name = wide(name);
    let window = unsafe {
        let instance = GetModuleHandleW(null());
        let class = WNDCLASSW {
            lpfnWndProc: answer,
            hInstance: instance,
            lpszClassName: name.as_ptr(),
            ..Default::default()
        };
        check(
            RegisterClassW(&class) != 0,
            "cannot register a window class",
        )?;
        CreateWindowExW(
            style,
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
    check(!window.is_null(), "cannot create a window")?;
    Ok(window)
}

fn run(config: Config) -> Result<()> {
    claim_instance()?;
    let role = config.settings.role;
    let cursor = cursor().unwrap_or_default();
    let scale = overlay::scale_at(cursor);
    let (sender, notices) = channel();
    let mut app = App {
        overlay: Overlay::new(role == Role::CheeseHunter)?,
        pet: Pet::new(config.settings, cursor / scale),
        look: config.look,
        cursor,
        scale,
        updated: Instant::now(),
        drawn: None,
        shown: false,
        notices,
        pacer: Pacer::start(sender.clone()),
        listener: Listener::start(sender, config.look)?,
        // Last, so that nothing keeps the user waiting without a cursor.
        concealer: (role != Role::Companion).then(Concealer::new).transpose()?,
        inputs: Vec::new(),
        paused: false,
        ended: false,
    };
    while !app.ended {
        overlay::answer_messages();
        app.tick()?;
        app.wait();
    }
    Ok(())
}

/// Two mice would chase the same cursor.
fn claim_instance() -> Result<()> {
    let name = wide(&format!("Local\\{NAME}"));
    // Windows closes it when the process ends, and not before.
    let mutex = unsafe { CreateMutexW(null(), 0, name.as_ptr()) };
    let existed = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    check(
        !mutex.is_null(),
        "cannot tell whether there is another instance",
    )?;
    if existed {
        bail!("cheese-pointer is already running.");
    }
    Ok(())
}

/// Where the cursor is, in physical pixels. `None` while Windows does not tell, such as
/// when the screen is locked.
fn cursor() -> Option<Vec2> {
    let mut at = POINT::default();
    let known = unsafe { GetCursorPos(&mut at) } != 0;
    known.then_some(Vec2::new(at.x as f32, at.y as f32))
}

struct App {
    overlay: Overlay,
    pet: Pet,
    look: Look,
    /// In physical pixels.
    cursor: Vec2,
    /// Physical pixels per logical one of the pet.
    scale: f32,
    updated: Instant,
    drawn: Option<Instant>,
    /// Whether the last picture has made it to the screen.
    shown: bool,
    notices: Receiver<Notice>,
    pacer: Pacer,
    listener: Listener,
    /// `None` if the cursor is to stay.
    concealer: Option<Concealer>,
    /// What the pet does not know of yet.
    inputs: Vec<Event>,
    paused: bool,
    ended: bool,
}

impl App {
    /// Moves the mouse on to the present and redraws it if that is due.
    fn tick(&mut self) -> Result<()> {
        let now = Instant::now();
        let elapsed = now - self.updated;
        self.updated = now;
        self.listener.check()?;
        while let Ok(notice) = self.notices.try_recv() {
            self.notice(notice);
        }
        if self.paused {
            self.conceal(false);
            return Ok(());
        }
        let cursor = cursor();
        self.cursor = cursor.unwrap_or(self.cursor);
        self.adapt_scale();
        self.pet
            .update(elapsed, self.cursor / self.scale, &self.inputs);
        self.inputs.clear();

        let due = match (self.pet.frame_budget(), self.drawn) {
            (Some(budget), Some(drawn)) => drawn.elapsed() >= budget,
            _ => true,
        };
        if due {
            let result = self.overlay.draw(&self.pet, &self.look, self.scale);
            self.shown = result.is_ok();
            // What has worked before will work again, once the display is back.
            if self.drawn.is_none() {
                result?;
            }
            self.drawn = Some(now);
        } else {
            self.overlay.stay_in_front();
        }
        // Wherever the pet cannot be seen, the user needs the cursor.
        self.conceal(self.shown && cursor.is_some_and(|at| !self.overlay.is_covered(at)));
        Ok(())
    }

    fn conceal(&mut self, hidden: bool) {
        match &mut self.concealer {
            Some(concealer) if hidden => concealer.hide(),
            Some(concealer) => concealer.show(),
            None => {},
        }
    }

    /// Keeps the mouse where it is when the scale there is another than before.
    fn adapt_scale(&mut self) {
        let tip = self.pet.tip();
        let scale = overlay::scale_at(tip * self.scale);
        if scale != self.scale {
            self.pet.shift(tip * (self.scale / scale) - tip);
            self.scale = scale;
        }
    }

    fn notice(&mut self, notice: Notice) {
        match notice {
            Notice::Input(event) if !self.paused => self.inputs.push(event),
            Notice::Input(_) => {},
            Notice::Reordered => self.overlay.stay_in_front(),
            Notice::Frame => self.pacer.answered(),
            Notice::Pause(paused) => {
                self.paused = paused;
                self.inputs.clear();
                if paused {
                    self.overlay.hide();
                    self.shown = false;
                }
            },
            Notice::Quit => self.ended = true,
        }
    }

    /// Returns when it is time for the next tick.
    fn wait(&mut self) {
        let moving = !self.paused && self.pet.frame_budget().is_none();
        if moving {
            self.pacer.ask(self.updated);
        }
        let limit = if moving { LONGEST_FRAME } else { POLL };
        while let Ok(notice) = self.notices.recv_timeout(limit) {
            self.notice(notice);
            if !moving || notice == Notice::Frame || self.paused || self.ended {
                return;
            }
        }
    }
}
