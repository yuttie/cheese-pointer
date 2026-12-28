//! How the mouse washes its face.
//!
//! It sits down on its bottom, rounds its back and bows its head to its forepaws. Then
//! it follows the pattern that mice share with most rodents, as described by Berridge
//! et al., BMC Biology 3:4 (2005), <https://doi.org/10.1186/1741-7007-3-4>:
//!
//! 1. 5 to 10 quick ellipses of both paws around the nose, which take about a second.
//!    One of the paws makes a larger one, and they take turns at that.
//! 2. A few strokes of a single paw up to the eye, while the other one goes on making
//!    small ellipses.
//! 3. 1 to 5 large strokes of both paws, up the sides of the face to behind the ears and
//!    over them down to the nose, all of the same height, in 1 to 3 seconds.
//!
//! In the end, a real mouse goes on to lick its flank. This one gets up again.
//!
//! Angles are as in [`pratfall`](super::pratfall), and lengths are those of the head as
//! the renderer describes it, which is 14 long: ahead of the neck, to the side and up.

use super::pratfall::{Foot, Posture, track};
use super::smooth;
use glam::{Vec2, Vec3};
use std::f32::consts::{PI, TAU};

/// How long it takes to sit up, to get back on all fours, and to do so when something
/// else comes up, in seconds.
pub const RAISE: f32 = 0.45;
pub const DROP: f32 = 0.4;
pub const HURRY: f32 = 0.2;

/// When it begins with each part of the pattern, and how many strokes it makes, and how
/// long each of them takes.
const ELLIPSES: Strokes = Strokes::new(0.35, 6, 1.0 / 6.0);
const SINGLE: Strokes = Strokes::new(ELLIPSES.end(), 2, 0.26);
const DOUBLE: Strokes = Strokes::new(SINGLE.end(), 3, 0.62);
/// How long all of it takes until it gets up.
pub const LENGTH: f32 = DOUBLE.end();

struct Strokes {
    start: f32,
    count: u8,
    each: f32,
}

impl Strokes {
    const fn new(start: f32, count: u8, each: f32) -> Self {
        Self { start, count, each }
    }

    const fn end(&self) -> f32 {
        self.start + self.count as f32 * self.each
    }

    /// Which stroke it is at, and how much of that is done.
    fn at(&self, time: f32) -> Option<(u8, f32)> {
        let done = (time - self.start) / self.each;
        let within = (0.0..f32::from(self.count)).contains(&done);
        within.then(|| (done as u8, done.fract()))
    }
}

/// Adds to a `held` posture how it sits and washes: how far it is `up`, from 0 to 1, and
/// for how long it has been getting there and washing.
pub fn posture(held: Posture, up: f32, time: f32) -> Posture {
    if up == 0.0 {
        return held;
    }
    let [pelvis, loins, chest, neck, head] = track(
        up,
        &[
            (0.0, [0.0, 0.0, 0.0, 0.0, 0.0]),
            (0.3, [6.0, 11.0, 13.0, 9.0, -2.0]),
            (1.0, [42.0, 66.0, 62.0, 18.0, -48.0]),
        ],
    );
    let posed = smooth(up / 0.12);
    let share = posed / (posed + held.posed);
    let add = |a: f32, b: f32| a + b.to_radians();
    let [a, b, c, d] = held.back;
    let hind = Foot {
        free: Vec2::ZERO,
        planted: Vec2::ZERO,
        freed: 0.0,
        pitch: -0.09,
        apart: 0.3,
    };
    // The renderer takes them to the face from there.
    let fore = Foot { apart: 0.0, ..hind };
    let bow = bow(time) * up;
    Posture {
        back: [
            add(a, pelvis),
            add(b, loins - 0.2 * bow),
            add(c, chest - 0.4 * bow),
            add(d, neck - 0.4 * bow),
        ],
        head: add(held.head, head - bow),
        shift: held.shift + 1.5 * up,
        lift: held.lift - 7.0 * up,
        clear: held.clear.max(posed * (1.0 - held.posed)),
        posed: 1.0 - (1.0 - held.posed) * (1.0 - posed),
        hind_feet: held.hind_feet.lerp(hind, share),
        forefeet: held.forefeet.lerp(fore, share),
        ..held
    }
}

/// How much further it bows its head to where its paws are, in degrees.
fn bow(time: f32) -> f32 {
    if let Some((_, done)) = DOUBLE.at(time) {
        let [bow] = track(done, &[(0.0, [0.0]), (0.45, [18.0]), (1.0, [0.0])]);
        return bow;
    }
    // It nods along with the ellipses.
    let nod = |(_, done): (u8, f32)| 1.5 * (1.0 - (done * TAU).cos());
    ELLIPSES.at(time).map_or(0.0, nod)
}

/// How far it turns its head to the right, in radians: towards the paw that makes
/// a stroke on its own.
pub fn look(up: f32, time: f32) -> f32 {
    let turned = |(i, done): (u8, f32)| {
        let way = if i.is_multiple_of(2) { 1.0 } else { -1.0 };
        way * (done * PI).sin().powi(2)
    };
    SINGLE.at(time).map_or(0.0, turned) * 14.0_f32.to_radians() * up
}

/// Whether its paws are about to pass over its eyes.
pub fn shuts_its_eyes(time: f32) -> bool {
    DOUBLE
        .at(time)
        .is_some_and(|(_, done)| (0.5..0.9).contains(&done))
}

/// How far an ear is folded back, or ahead if that is negative, by a paw that passes
/// over it.
pub fn fold(up: f32, time: f32) -> f32 {
    let pushed = |(_, done): (u8, f32)| {
        let [fold] = track(
            done,
            &[(0.15, [0.0]), (0.42, [0.9]), (0.62, [-0.5]), (0.85, [0.0])],
        );
        fold
    };
    DOUBLE.at(time).map_or(0.0, pushed) * up
}

/// Where a paw is between two strokes: at the side of the mouth.
const MOUTH: [f32; 3] = [11.6, 2.5, -4.0];

/// Where the palm of the forepaw on that `side` is, which is 1 or -1. The place is the
/// same on both sides.
pub fn paw(time: f32, side: f32) -> Vec3 {
    // They take turns.
    let leads = |i: u8| i.is_multiple_of(2) == (side > 0.0);
    let ellipse = |done: f32, size: f32| {
        // Up along the cheek and down in front of the nose.
        let (sin, cos) = (done * TAU).sin_cos();
        let from_mouth = Vec3::new(
            0.2 * (1.0 - cos) - 1.4 * sin,
            0.7 * (1.0 - cos),
            2.0 * (1.0 - cos),
        );
        Vec3::from(MOUTH) + from_mouth * size
    };
    if let Some((_, done)) = DOUBLE.at(time) {
        let keys = [
            (0.00, MOUTH),
            (0.18, [8.6, 5.2, -2.2]),
            (0.34, [3.8, 6.8, 2.6]),
            (0.46, [0.8, 5.4, 6.2]),
            (0.60, [4.2, 4.4, 6.8]),
            (0.78, [9.4, 3.8, 3.2]),
            (0.92, [13.0, 2.6, -1.0]),
            (1.00, MOUTH),
        ];
        return track(done, &keys).into();
    }
    if let Some((i, done)) = SINGLE.at(time) {
        if !leads(i) {
            return ellipse(done, 0.6);
        }
        let keys = [
            (0.00, MOUTH),
            (0.28, [8.6, 5.0, -1.6]),
            (0.52, [7.6, 4.9, 3.0]),
            (0.80, [12.4, 2.8, 0.4]),
            (1.00, MOUTH),
        ];
        return track(done, &keys).into();
    }
    let size = |i: u8| if leads(i) { 1.2 } else { 0.8 };
    ELLIPSES
        .at(time)
        .map_or(MOUTH.into(), |(i, done)| ellipse(done, size(i)))
}
