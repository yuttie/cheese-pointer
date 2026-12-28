//! Takes the cursor of Windows off the screen, so that something else can take its
//! place.
//!
//! Replacing the pictures of all cursors by empty ones would do as well, but they would
//! stay that way if we got killed. What is done here ends with the process.

use super::check;
use anyhow::{Context, Result};
use std::time::{Duration, Instant};
use windows_sys::Win32::UI::Magnification::{MagInitialize, MagShowSystemCursor, MagUninitialize};

/// How often to hide it again, as others may show it at any time, such as the magnifier
/// of Windows when it is closed.
const REPEAT: Duration = Duration::from_secs(1);

pub struct Concealer {
    /// When the cursor was hidden last. `None` while it is not.
    hidden: Option<Instant>,
}

impl Concealer {
    /// Hides the cursor right away, which tells whether that is possible at all.
    pub fn new() -> Result<Self> {
        const ADVICE: &str = "The cursor cannot be hidden. The setting `follow` keeps it.";
        check(unsafe { MagInitialize() } != 0, "cannot begin").context(ADVICE)?;
        // From here on, dropping it cleans up.
        let concealer = Self {
            hidden: Some(Instant::now()),
        };
        check(unsafe { MagShowSystemCursor(0) } != 0, "Windows refuses").context(ADVICE)?;
        Ok(concealer)
    }

    pub fn hide(&mut self) {
        if self.hidden.is_none_or(|at| at.elapsed() >= REPEAT) {
            unsafe { MagShowSystemCursor(0) };
            self.hidden = Some(Instant::now());
        }
    }

    pub fn show(&mut self) {
        if self.hidden.is_some() && show() {
            self.hidden = None;
        }
    }
}

impl Drop for Concealer {
    fn drop(&mut self) {
        show();
        unsafe { MagUninitialize() };
    }
}

/// Gives the user the cursor back, whoever has hidden it. Returns whether that worked.
pub fn show() -> bool {
    unsafe { MagShowSystemCursor(1) != 0 }
}
