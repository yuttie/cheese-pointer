//! Tells when the display is ready for another picture.
//!
//! A thread that waits for the display can do nothing else meanwhile, so the waiting is
//! left to one of its own.

use super::Notice;
use std::sync::mpsc::{Sender, channel};
use std::time::{Duration, Instant};
use windows_sys::Win32::Graphics::Dwm::DwmFlush;

/// Waiting for the display takes no time if there is none, such as in a remote
/// session that nobody looks at. This keeps the mouse from running flat out then.
const SHORTEST_FRAME: Duration = Duration::from_millis(4);

pub struct Pacer {
    requests: Sender<Instant>,
    /// Whether there is a request that has not been answered.
    asked: bool,
}

impl Pacer {
    pub fn start(notices: Sender<Notice>) -> Self {
        let (requests, received) = channel::<Instant>();
        std::thread::spawn(move || {
            for since in received {
                unsafe { DwmFlush() };
                std::thread::sleep(SHORTEST_FRAME.saturating_sub(since.elapsed()));
                if notices.send(Notice::Frame).is_err() {
                    return;
                }
            }
        });
        Self {
            requests,
            asked: false,
        }
    }

    /// Asks for one [`Notice::Frame`] when it is time to draw again. `since` is when the
    /// last picture was begun.
    pub fn ask(&mut self, since: Instant) {
        if !self.asked {
            self.asked = self.requests.send(since).is_ok();
        }
    }

    /// To be called with every [`Notice::Frame`].
    pub fn answered(&mut self) {
        self.asked = false;
    }
}
