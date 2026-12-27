//! How the mouse throws its tail at the point that was clicked.
//!
//! As with a whip, the movement starts in the body: the hips draw back to the
//! other side, are thrown around with a hop of the hind legs, and stop. The tail
//! follows late and strikes. The whole body draws back a little for that, or else
//! the tail would hit the nose. The feet only move while they are in the air, and
//! at least two of them are always on the ground.

use glam::Vec3;
use std::f32::consts::PI;

/// How long all of it takes, in seconds.
pub const TIME: f32 = 0.75;
/// The tip of the tail strikes when this much of it is over.
pub const STRIKE: f32 = 0.36;

/// How the body stands when the tail strikes, as in [`throw`].
const THROWN: Vec3 = Vec3::new(0.25, 1.0, 6.5);

/// How far the body is turned around the nose, and how far the trunk is bent
/// against the head, both in radians and towards the side that the tail comes from.
/// The last one is how far the nose is behind its place, in pixels at size 1.0.
pub fn throw(progress: f32) -> Vec3 {
    /// Only so far that the feet can stay on the ground.
    const BACK: Vec3 = Vec3::new(-0.08, -0.16, 0.0);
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

/// Where a foot is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Footing {
    /// It stands as if the body were thrown this far.
    pub thrown: Vec3,
    /// How high it is off the ground, 1.0 being the most.
    pub lift: f32,
}

/// When a step begins and ends, where to, and how high it is.
type Step = (f32, f32, f32, f32);

/// `leading` is the foot on the side that the tail comes from.
pub fn hind_foot(progress: f32, leading: bool) -> Footing {
    // The way back is too far for a single step.
    let steps = if leading {
        [
            (0.13, 0.32, 1.0, 1.0),
            (0.50, 0.61, 0.5, 0.5),
            (0.72, 0.84, 0.0, 0.5),
        ]
    } else {
        [
            (0.15, 0.34, 1.0, 1.0),
            (0.56, 0.67, 0.5, 0.5),
            (0.78, 0.91, 0.0, 0.5),
        ]
    };
    walk(progress, &steps)
}

/// The leading forefoot stays in its place as the pivot. The other one steps back
/// for the head before the hind legs leap, and returns when they are back.
pub fn forefoot(progress: f32, leading: bool) -> Footing {
    let steps = [(0.03, 0.13, 1.0, 0.4), (0.86, 0.98, 0.0, 0.4)];
    walk(progress, if leading { &[] } else { &steps })
}

fn walk(progress: f32, steps: &[Step]) -> Footing {
    let mut at = 0.0;
    for &(begin, end, to, height) in steps {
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
