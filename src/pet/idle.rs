//! What the mouse does while it is left alone and awake.
//!
//! Every few seconds, it either stands up or washes its face. Chance decides which of
//! them and when, but it never does the same more than twice in a row. It does not begin
//! what it could not finish before it falls asleep.

use super::particles::Rng;
use super::{rear, wash};
use std::ops::Range;

/// How long it is left alone before it does anything, and how long it is back on all
/// fours before it does something else, in seconds.
pub const FIRST: Range<f32> = 4.0..7.0;
const PAUSE: Range<f32> = 3.0..6.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pastime {
    /// It stands on its hind legs and sniffs at the air.
    Stand,
    /// It sits on its bottom and washes its face.
    Wash,
}

impl Pastime {
    /// How long it does that, and how long it takes to get back on all fours then.
    const fn times(self) -> (f32, f32) {
        match self {
            Self::Stand => (rear::LENGTH, rear::DROP),
            Self::Wash => (wash::LENGTH, wash::DROP),
        }
    }
}

/// All times are in seconds since it was left alone.
#[derive(Default)]
pub struct Idle {
    /// What it does next, and when it begins.
    next: Option<(Pastime, f32)>,
    /// What it is doing, and until when.
    doing: Option<(Pastime, f32)>,
    /// The last two things that it has begun, whether it was left alone since or not.
    done: [Option<Pastime>; 2],
}

impl Idle {
    pub fn update(&mut self, alone_for: f32, sleep_after: f32, rng: &mut Rng) {
        if alone_for == 0.0 {
            (self.next, self.doing) = (None, None);
            return;
        }
        if self.doing.is_some_and(|(_, end)| alone_for >= end) {
            self.doing = None;
        }
        let (pastime, start) = match self.next {
            Some(next) => next,
            None => self.choose(0.0, FIRST, rng),
        };
        self.next = Some((pastime, start));
        let (length, drop) = pastime.times();
        let end = start + length;
        if alone_for >= start && end + drop <= sleep_after {
            self.doing = Some((pastime, end));
            self.done = [self.done[1], Some(pastime)];
            self.next = Some(self.choose(end + drop, PAUSE, rng));
        }
    }

    /// Something to do after a pause that begins at `from`.
    fn choose(&self, from: f32, pause: Range<f32>, rng: &mut Rng) -> (Pastime, f32) {
        let pastime = match self.done {
            [Some(Pastime::Stand), Some(Pastime::Stand)] => Pastime::Wash,
            [Some(Pastime::Wash), Some(Pastime::Wash)] => Pastime::Stand,
            _ if rng.next() < 0.5 => Pastime::Stand,
            _ => Pastime::Wash,
        };
        let start = from + pause.start + (pause.end - pause.start) * rng.next();
        (pastime, start)
    }

    pub fn doing(&self) -> Option<Pastime> {
        self.doing.map(|(pastime, _)| pastime)
    }

    /// Leaves nothing to chance.
    #[cfg(test)]
    pub fn plan(&mut self, pastime: Pastime, start: f32) {
        self.next = Some((pastime, start));
    }
}
