//! How the mouse stands up on its hind legs and sniffs at the air.
//!
//! It raises its head first, takes its forepaws off the ground and pushes its body up
//! over its hind feet, which stay where they are. That takes a rat 0.6 s, and 0.3 s to
//! get down again. Up there, its paws hang before its chest while it turns its head to
//! where a smell may come from. A mouse that explores something sniffs up to 12 times a
//! second, and its nose, its whiskers and its head all move along with that.
//!
//! Lengths and angles are as in [`pratfall`](super::pratfall).

use super::pratfall::{Foot, Posture, track};
use super::smooth;
use glam::Vec2;
use std::f32::consts::TAU;

/// How long it takes to stand up, to get down again, and to do so when something else
/// comes up, in seconds.
pub const RAISE: f32 = 0.65;
pub const DROP: f32 = 0.35;
pub const HURRY: f32 = 0.2;
/// How long all of it takes until it gets down.
pub const LENGTH: f32 = 3.4;

/// How often it sniffs per second. It could be more, but would only be a flicker on a
/// display of 60 Hz then.
const SNIFFS: f32 = 7.5;

/// Adds to a `fall` how it stands: how far it is `up`, from 0 to 1, and for how long it
/// has been getting there and standing.
pub fn posture(fall: Posture, up: f32, time: f32) -> Posture {
    if up == 0.0 {
        return fall;
    }
    let [pelvis, loins, chest, neck, head] = track(
        up,
        &[
            (0.00, [0.0, 0.0, 0.0, 0.0, 0.0]),
            (0.18, [2.0, 3.0, 6.0, 12.0, 20.0]),
            (0.45, [30.0, 32.0, 36.0, 40.0, 38.0]),
            (0.80, [64.0, 66.0, 66.0, 62.0, 38.0]),
            (1.00, [74.0, 77.0, 74.0, 64.0, 30.0]),
        ],
    );
    let [shift, lift] = track(
        up,
        &[(0.0, [0.0, 0.0]), (0.3, [0.4, 0.2]), (1.0, [1.2, 3.2])],
    );
    let [ahead, above, freed, pitch] = track(
        up,
        &[
            (0.00, [4.0, -4.2, 0.0, -24.0]),
            (0.22, [4.0, -4.2, 0.0, -24.0]),
            (0.50, [4.4, -4.0, 1.0, -45.0]),
            (1.00, [3.6, -4.4, 1.0, -66.0]),
        ],
    );
    // It sways a little, and looks higher and lower.
    let sway = (time * 1.7).sin() * up;
    let posed = smooth(up / 0.12);
    let share = posed / (posed + fall.posed);
    let add = |a: f32, b: f32| a + b.to_radians();
    let [a, b, c, d] = fall.back;
    let hind = Foot {
        free: Vec2::ZERO,
        planted: Vec2::ZERO,
        freed: 0.0,
        pitch: -0.09,
        apart: 0.3,
    };
    let fore = Foot {
        free: Vec2::new(ahead, above),
        planted: Vec2::ZERO,
        freed,
        pitch: pitch.to_radians(),
        // They hang side by side.
        apart: -2.4 * freed,
    };
    Posture {
        back: [
            add(a, pelvis),
            add(b, loins + 0.8 * sway),
            add(c, chest + 1.6 * sway),
            add(d, neck + 2.4 * sway),
        ],
        head: add(fall.head, head + 5.0 * sway + 3.0 * sniff(up, time)),
        shift: fall.shift + shift,
        lift: fall.lift + lift,
        clear: posed * (1.0 - fall.posed),
        posed: 1.0 - (1.0 - fall.posed) * (1.0 - posed),
        hind_feet: fall.hind_feet.lerp(hind, share),
        forefeet: fall.forefeet.lerp(fore, share),
        ..fall
    }
}

/// How far its head is turned to the side, in radians.
pub fn look(up: f32, time: f32) -> f32 {
    let [side] = track(
        time,
        &[
            (0.7, [0.0]),
            (1.1, [24.0]),
            (1.8, [22.0]),
            (2.3, [-24.0]),
            (3.0, [-20.0]),
            (3.5, [0.0]),
        ],
    );
    side.to_radians() * up
}

/// How it twitches its nose, from -1 to 1. It sniffs a few times and then pauses.
pub fn sniff(up: f32, time: f32) -> f32 {
    let bout = smooth(1.3 + 1.6 * (time * 4.2 + 0.6).sin());
    (time * SNIFFS * TAU).sin() * bout * smooth(3.0 * up - 1.0)
}
