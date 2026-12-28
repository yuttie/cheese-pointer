//! How it lies down to sleep.
//!
//! The movements are from the videos that come with Pilorz et al. 2016
//! (doi:10.1371/journal.pbio.1002482), which show mice from above that go to sleep. The
//! rump of a mouse stays where it is, and the head goes round to the flank within half a
//! second, followed by the neck and the chest. In the next seconds, it curls up a little
//! more. The tail lies on the side of the face.
//!
//! That takes the nose away from the cursor. When it wakes up, only the head goes back, so
//! the nose gets back there as well.

use super::spine::LINKS;
use super::{CURLED_BEND, smooth};
use glam::Vec2;

/// How long all of it takes, in seconds.
pub const TIME: f32 = 3.2;
/// When the head begins to turn, and how much later each part behind it does.
const TUCK: f32 = 0.25;
const LATER: f32 = 0.15;
/// How far each joint of the back is turned to the side when it sleeps, in radians. The
/// first is the one closest to the rump, and the last is the neck.
const CURLED: [f32; LINKS] = [0.3, 0.42, 0.48, CURLED_BEND];

/// The line of its back: where the rump is, where the part above the hind legs points, and
/// how far each joint is turned against the one behind it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Chain {
    pub rump: Vec2,
    pub forward: Vec2,
    pub bends: [f32; LINKS],
}

impl Chain {
    /// From the `joints`, which go from the rump to the neck and on to the nose.
    pub fn new(joints: [Vec2; LINKS + 2]) -> Self {
        let link = |i: usize| (joints[i + 1] - joints[i]).normalize_or(Vec2::NEG_Y);
        Self {
            rump: joints[0],
            forward: link(0),
            bends: std::array::from_fn(|i| link(i).angle_to(link(i + 1))),
        }
    }

    /// The reverse. The trunk consists of links of the same length.
    pub fn joints(&self, link: f32, head: f32) -> [Vec2; LINKS + 2] {
        let mut joints = [self.rump; LINKS + 2];
        let mut forward = self.forward;
        for i in 0..=LINKS {
            let length = if i < LINKS { link } else { head };
            joints[i + 1] = joints[i] + forward * length;
            if let Some(bend) = self.bends.get(i) {
                forward = Vec2::from_angle(*bend).rotate(forward);
            }
        }
        joints
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Nap {
    /// How far each joint was turned when it stood.
    pub stood: [f32; LINKS],
    /// The side to which it curls up, as a factor.
    pub side: f32,
    pub time: f32,
    /// How much of the way back to the cursor is left for the head when it gets up. The
    /// cursor takes the whole body along if it moves.
    pub left: f32,
}

impl Nap {
    pub fn new(stood: [f32; LINKS], side: f32) -> Self {
        Self {
            stood,
            side,
            time: 0.0,
            left: 1.0,
        }
    }

    /// How far it has lain down, from 0 to 1.
    pub fn curl(&self) -> f32 {
        smooth(self.time / 1.2)
    }

    /// How far each joint is turned.
    pub fn bends(&self) -> [f32; LINKS] {
        std::array::from_fn(|i| {
            let since = self.time - TUCK - LATER * (LINKS - 1 - i) as f32;
            // Most of it at once and the rest little by little.
            let tucked = 0.75 * smooth(since / 0.6) + 0.25 * smooth(since / 2.4);
            self.stood[i] + (self.side * CURLED[i] - self.stood[i]) * tucked
        })
    }
}
