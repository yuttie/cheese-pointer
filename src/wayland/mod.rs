//! The Wayland backend.
//!
//! Each output gets a layer surface that covers it but is nothing more than one
//! transparent pixel, stretched. The mouse is a small subsurface on top of it, and
//! so is the cheese that it may run after. Moving them thus means moving a
//! subsurface, and no buffer is ever larger than the mouse itself.

mod hyprland;
mod overlay;

use crate::config::Config;
use anyhow::{Context, Result, bail};
use calloop::generic::Generic;
use calloop::signals::{Signal, Signals};
use calloop::timer::{TimeoutAction, Timer};
use calloop::{EventLoop, Interest, Mode, PostAction};
use calloop_wayland_source::WaylandSource;
use cheese_pointer::pet::{Event, Pet, Role};
use cheese_pointer::render::Look;
use hyprland::{Hyprland, Notice};
use overlay::Overlays;
use std::fs::File;
use std::time::{Duration, Instant};
use wayland_client::globals::registry_queue_init;
use wayland_client::{Connection, QueueHandle};

/// Names our layers and our events within Hyprland, and our lock file.
const NAMESPACE: &str = "cheese-pointer";

/// How often to look for the cursor when no frame callback asks for it.
const POLL: Duration = Duration::from_millis(16);

/// A callback this late is not going to come; the display may be off.
const LOST_CALLBACK: Duration = Duration::from_millis(250);

pub fn run(config: Config) -> Result<()> {
    let _lock = lock_instance()?;
    let hyprland = Hyprland::from_env()?;
    let mut notices = hyprland.notices()?;

    let connection = Connection::connect_to_env().context("cannot connect to Wayland")?;
    let (globals, mut queue) = registry_queue_init(&connection)?;
    let handle = queue.handle();
    let pet = Pet::new(config.settings, hyprland.cursor()?);
    let mut app = App {
        overlays: Overlays::new(&globals, &handle)?,
        handle,
        hyprland,
        hide_cursor: config.settings.role != Role::Companion,
        look: config.look,
        pet,
        inputs: Vec::new(),
        updated: Instant::now(),
        drawn: None,
        callback_since: None,
        paused: false,
        installed: false,
        outcome: None,
    };
    // Learn about the outputs, then have their overlays configured.
    queue.roundtrip(&mut app)?;
    queue.roundtrip(&mut app)?;

    let mut event_loop: EventLoop<App> = EventLoop::try_new()?;
    let sources = event_loop.handle();
    WaylandSource::new(connection, queue)
        .insert(sources.clone())
        .map_err(|e| e.error)?;
    sources
        .insert_source(
            Generic::new(notices.socket()?, Interest::READ, Mode::Level),
            move |_, _, app: &mut App| {
                match notices.read() {
                    Ok(notices) => notices.into_iter().for_each(|n| app.notice(n)),
                    Err(e) => app.outcome = Some(Err(e)),
                }
                Ok(PostAction::Continue)
            },
        )
        .map_err(|e| e.error)?;
    let signals = Signals::new(&[
        Signal::SIGINT,
        Signal::SIGTERM,
        Signal::SIGHUP,
        Signal::SIGUSR1,
    ])?;
    sources
        .insert_source(signals, |event, _, app| match event.signal() {
            Signal::SIGUSR1 => app.toggle_pause(),
            _ => app.outcome = Some(Ok(())),
        })
        .map_err(|e| e.error)?;
    sources
        .insert_source(Timer::immediate(), |_, _, app| {
            let since = app.updated.elapsed();
            if since < POLL {
                // Frame callbacks are driving us at the moment.
                return TimeoutAction::ToDuration(POLL - since);
            }
            app.tick();
            TimeoutAction::ToDuration(POLL)
        })
        .map_err(|e| e.error)?;

    while app.outcome.is_none() {
        event_loop.dispatch(None, &mut app)?;
    }
    if app.installed {
        // If this fails, Hyprland undoes it when our layers disappear.
        let _ = app.hyprland.uninstall();
    }
    app.outcome.unwrap_or(Ok(()))
}

/// Two instances would fight over the cursor.
fn lock_instance() -> Result<File> {
    let directory = std::env::var_os("XDG_RUNTIME_DIR").context("XDG_RUNTIME_DIR is not set")?;
    let path = std::path::Path::new(&directory).join(format!("{NAMESPACE}.lock"));
    let file = File::create(&path).with_context(|| format!("cannot create {}", path.display()))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(std::fs::TryLockError::WouldBlock) => bail!("cheese-pointer is already running"),
        Err(std::fs::TryLockError::Error(e)) => Err(e).context("cannot lock the instance file"),
    }
}

pub struct App {
    overlays: Overlays,
    handle: QueueHandle<App>,
    hyprland: Hyprland,
    hide_cursor: bool,
    look: Look,
    pet: Pet,
    inputs: Vec<Event>,
    updated: Instant,
    drawn: Option<Instant>,
    /// When the frame callback we are waiting for was requested.
    callback_since: Option<Instant>,
    paused: bool,
    installed: bool,
    outcome: Option<Result<()>>,
}

impl App {
    /// Moves the mouse on to the present and redraws it if that is due.
    fn tick(&mut self) {
        let now = Instant::now();
        let elapsed = now - self.updated;
        self.updated = now;
        if self.paused {
            return;
        }
        let cursor = match self.hyprland.cursor() {
            Ok(cursor) => cursor,
            Err(e) => {
                self.outcome = Some(Err(e));
                return;
            },
        };
        self.pet.update(elapsed, cursor, &self.inputs);
        self.inputs.clear();

        if self
            .callback_since
            .is_some_and(|since| since.elapsed() < LOST_CALLBACK)
        {
            return;
        }
        let due = match (self.pet.frame_budget(), self.drawn) {
            (Some(budget), Some(drawn)) => drawn.elapsed() >= budget,
            _ => true,
        };
        if due {
            self.draw();
        }
    }

    fn draw(&mut self) {
        match self.overlays.draw(&self.pet, &self.look, &self.handle) {
            Ok(false) => {},
            Ok(true) => {
                let now = Instant::now();
                self.drawn = Some(now);
                self.callback_since = Some(now);
                // Not before now, so that there is never no pointer at all.
                if !self.installed {
                    self.install();
                }
            },
            Err(e) => self.outcome = Some(Err(e)),
        }
    }

    fn install(&mut self) {
        self.installed = true;
        if let Err(e) = self.hyprland.install(self.hide_cursor) {
            eprintln!("The mouse will not react to buttons, and the cursor stays: {e:#}");
        }
    }

    fn notice(&mut self, notice: Notice) {
        match notice {
            Notice::Input(event) if !self.paused => self.inputs.push(event),
            Notice::Input(_) => {},
            Notice::ConfigReloaded if self.installed => self.install(),
            Notice::ConfigReloaded => {},
        }
    }

    fn toggle_pause(&mut self) {
        self.paused = !self.paused;
        if self.paused {
            if self.installed
                && let Err(e) = self.hyprland.uninstall()
            {
                eprintln!("Cannot bring the cursor back: {e:#}");
            }
            self.installed = false;
            self.overlays.clear();
        }
        self.callback_since = None;
        self.drawn = None;
    }

    /// The compositor is ready for the next frame.
    fn frame_done(&mut self) {
        self.callback_since = None;
        if self.pet.frame_budget().is_none() {
            self.tick();
        }
    }

    /// Something other than the pet has changed what must be on screen.
    fn invalidate(&mut self) {
        self.drawn = None;
        self.callback_since = None;
    }
}
