//! How it lies down to sleep.
//!
//! The movements are from the videos that come with Pilorz et al. 2016
//! (doi:10.1371/journal.pbio.1002482), which show mice from above that go to sleep. A
//! mouse takes a few steps until it likes the place. Then its rump stays where it is, and
//! the head goes round to the flank within half a second, followed by the neck and the
//! chest. In the next seconds, it curls up a little more. The tail lies on the side of the
//! face.
//!
//! Its nose has to be at the cursor in the end. That is what the steps are for: they take
//! it just as far ahead as the head comes back.

use super::spine::LINKS;
use super::{CURLED_BEND, smooth};
use glam::Vec2;

/// How long all of it takes, in seconds.
pub const TIME: f32 = 4.0;
/// How long it walks.
pub const WALK: f32 = 1.2;
/// When the head begins to turn, and how much later each part behind it does.
const TUCK: f32 = 1.1;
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

/// Places are seen from where its nose was when it stood.
#[derive(Clone, Copy, Debug)]
pub(super) struct Nap {
    from: Chain,
    to: Chain,
    /// The side to which it curls up, as a factor.
    pub side: f32,
    pub time: f32,
}

impl Nap {
    /// If it `walks`, the nose comes back to where it is. Otherwise, the rump stays there.
    pub fn new(from: Chain, side: f32, walks: bool, link: f32, head: f32) -> Self {
        let mut to = Chain {
            bends: CURLED.map(|bend| side * bend),
            ..from
        };
        if walks {
            // It turns while it walks, by as much as lets it go straight ahead all the way
            // and never sideways.
            for _ in 0..8 {
                let nose = to.joints(link, head)[LINKS + 1];
                to.rump -= nose;
                let turn = 2.0 * from.forward.angle_to(to.rump - from.rump);
                to.forward = Vec2::from_angle(turn.clamp(-1.2, 1.2)).rotate(from.forward);
            }
            to.rump -= to.joints(link, head)[LINKS + 1];
        }
        Self {
            from,
            to,
            side,
            time: 0.0,
        }
    }

    /// How far it has lain down, from 0 to 1.
    pub fn curl(&self) -> f32 {
        smooth((self.time - 0.8 * TUCK) / 1.2)
    }

    pub fn chain(&self) -> Chain {
        let (from, to) = (&self.from, &self.to);
        let walked = smooth(self.time / WALK);
        // A curve that begins and ends in the directions of the two.
        let way = to.rump - from.rump;
        let (start, end) = (from.forward * way.length(), to.forward * way.length());
        let t = walked;
        let rump = from.rump + way * t * t * (3.0 - 2.0 * t) + start * t * (1.0 - t).powi(2)
            - end * t * t * (1.0 - t);
        let ahead = way * 6.0 * t * (1.0 - t)
            + start * (1.0 - t) * (1.0 - 3.0 * t)
            + end * t * (3.0 * t - 2.0);
        Chain {
            rump,
            forward: ahead.normalize_or(from.forward),
            bends: std::array::from_fn(|i| {
                let since = self.time - TUCK - LATER * (LINKS - 1 - i) as f32;
                // Most of it at once and the rest little by little.
                let tucked = 0.75 * smooth(since / 0.6) + 0.25 * smooth(since / 2.4);
                from.bends[i] * (1.0 - walked) + to.bends[i] * tucked
            }),
        }
    }
}
