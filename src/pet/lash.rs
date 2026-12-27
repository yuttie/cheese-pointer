//! How the mouse throws its tail at the point that was clicked.
//!
//! As with a whip, the movement starts in the body: the hips draw back to the
//! other side, are thrown around with a hop of the hind legs, and stop. The tail
//! follows late and strikes. The nose and the forefeet stay where they are all
//! the time, and the hind feet only move while they are in the air.

use glam::Vec2;
use std::f32::consts::PI;

/// How long all of it takes, in seconds.
pub const TIME: f32 = 0.75;
/// The tip of the tail strikes when this much of it is over.
pub const STRIKE: f32 = 0.36;

/// How the body stands when the tail strikes, as in [`throw`].
const THROWN: Vec2 = Vec2::new(0.25, 1.0);

/// How far the body is turned around the nose, and how far the trunk is bent
/// against the head, both in radians and towards the side that the tail comes from.
pub fn throw(progress: f32) -> Vec2 {
    /// Only so far that the feet can stay on the ground.
    const BACK: Vec2 = Vec2::new(-0.08, -0.16);
    match progress {
        t @ ..0.14 => BACK * smooth(t / 0.14),
        t @ ..STRIKE => BACK.lerp(THROWN, smooth((t - 0.14) / (STRIKE - 0.14))),
        t => THROWN * (1.0 - smooth((t - 0.46) / 0.5)),
    }
}

/// How high the hips are off their usual height, 1.0 being the most. They duck
/// before they leap.
pub fn hop(progress: f32) -> f32 {
    match progress {
        t @ ..0.12 => -0.35 * smooth(t / 0.12),
        t @ ..0.24 => -0.35 + 1.35 * smooth((t - 0.12) / 0.12),
        t => 1.0 - smooth((t - 0.24) / (STRIKE - 0.24)),
    }
}

/// Where a hind foot is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Footing {
    /// It stands as if the body were thrown this far.
    pub thrown: Vec2,
    /// How high it is off the ground, 1.0 being the most.
    pub lift: f32,
}

/// `leading` is the foot on the side that the tail comes from.
pub fn hind_foot(progress: f32, leading: bool) -> Footing {
    /// When a step begins and ends, where to, and how high it is. The way back is
    /// too far for a single one.
    type Step = (f32, f32, f32, f32);
    const LEADING: [Step; 3] = [
        (0.13, 0.32, 1.0, 1.0),
        (0.50, 0.61, 0.5, 0.5),
        (0.72, 0.84, 0.0, 0.5),
    ];
    const FOLLOWING: [Step; 3] = [
        (0.15, 0.34, 1.0, 1.0),
        (0.56, 0.67, 0.5, 0.5),
        (0.78, 0.91, 0.0, 0.5),
    ];
    let mut at = 0.0;
    for (begin, end, to, height) in if leading { LEADING } else { FOLLOWING } {
        if progress < begin {
            break;
        }
        if progress < end {
            let t = (progress - begin) / (end - begin);
            return Footing {
                thrown: THROWN * (at + (to - at) * smooth(t)),
                lift: height * (t * PI).sin(),
            };
        }
        at = to;
    }
    Footing {
        thrown: THROWN * at,
        lift: 0.0,
    }
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
