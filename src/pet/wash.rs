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
//!    over them down again, in 1 to 3 seconds.
//!
//! Films of rats show how they do the last part. They bow their heads until it is over
//! and keep their eyes shut. The paws get up behind the ears within 0.1 s, and all of a
//! stroke takes 0.2 to 0.4 s. The first strokes end above the eyes and only the later
//! ones at the nose. Then they lick their paws.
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

/// When it begins with each part of the pattern, how many strokes it makes, and how long
/// each of them takes.
const ELLIPSES: Strokes = Strokes::new(0.35, 6, 1.0 / 6.0);
const SINGLE: Strokes = Strokes::new(ELLIPSES.end(), 2, 0.26);
const LICKS: Strokes = Strokes::new(SINGLE.end() + LARGE_TIME, 2, 0.16);
/// How long all of it takes until it gets up.
pub const LENGTH: f32 = LICKS.end();

/// The large strokes: how long each of them takes, and how far down it goes, from 0
/// behind the ears to 1 at the mouth.
const LARGE: [(f32, f32); 5] = [
    (0.42, 0.45),
    (0.28, 0.50),
    (0.32, 0.72),
    (0.36, 1.00),
    (0.36, 1.00),
];
/// How much of that it takes to get the paws up behind the ears.
const REACH: f32 = 0.12;
const LARGE_TIME: f32 = {
    let (mut sum, mut i) = (0.0, 0);
    while i < LARGE.len() {
        sum += LARGE[i].0;
        i += 1;
    }
    sum
};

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

/// Where the paws are during the large strokes.
enum Large {
    /// On their way up from that far down, and how much of it is done.
    Up(f32, f32),
    /// That far down on the face.
    Down(f32),
}

impl Large {
    fn at(time: f32) -> Option<Self> {
        let mut time = time - SINGLE.end();
        let mut from = 1.0;
        if time < 0.0 {
            return None;
        }
        for (length, down) in LARGE {
            if time < REACH {
                return Some(Self::Up(from, smooth(time / REACH)));
            } else if time < length {
                let done = (time - REACH) / (length - REACH);
                return Some(Self::Down(down * smooth(done)));
            }
            time -= length;
            from = down;
        }
        None
    }
}

/// How much further it bows its head to where its paws are, in degrees.
fn bow(time: f32) -> f32 {
    let keys = [
        (0.0, [0.0]),
        (REACH + 0.05, [18.0]),
        (LARGE_TIME - 0.5, [22.0]),
        (LARGE_TIME, [0.0]),
    ];
    let [bow] = track(time - SINGLE.end(), &keys);
    // It nods along with the ellipses.
    let nod = |(_, done): (u8, f32)| 1.5 * (1.0 - (done * TAU).cos());
    bow + ELLIPSES.at(time).map_or(0.0, nod)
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

/// Whether it shuts its eyes because the paws pass over them.
pub fn shuts_its_eyes(time: f32) -> bool {
    Large::at(time).is_some()
}

/// How far the paws push the ears back, or ahead if that is negative.
pub fn fold(up: f32, time: f32) -> f32 {
    let pushed = |down: f32| {
        let keys = [(0.0, [-0.2]), (0.25, [-0.45]), (0.6, [0.0])];
        let [fold] = track(down, &keys);
        fold
    };
    let fold = match Large::at(time) {
        Some(Large::Up(from, done)) => pushed(from) + (pushed(0.0) - pushed(from)) * done,
        Some(Large::Down(down)) => pushed(down),
        None => 0.0,
    };
    fold * up
}

/// Where a paw is between two strokes: at the side of the mouth.
const MOUTH: [f32; 3] = [11.6, 2.5, -4.0];

/// Where a paw is that far down on the face: from behind the ear, over it and the eye to
/// the nose.
fn face(down: f32) -> Vec3 {
    let keys = [
        (0.00, [0.2, 5.0, 5.9]),
        (0.25, [3.8, 4.5, 6.9]),
        (0.45, [6.8, 4.3, 4.9]),
        (0.65, [9.4, 3.8, 3.0]),
        (0.86, [13.0, 2.6, -1.0]),
        (1.00, MOUTH),
    ];
    track(down, &keys).into()
}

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
    match Large::at(time) {
        // Around the ears and not over them.
        Some(Large::Up(from, done)) => {
            let around = Vec3::Y * 2.6 * (done * PI).sin();
            return face(from).lerp(face(0.0), done) + around;
        },
        Some(Large::Down(down)) => return face(down),
        None => {},
    }
    if let Some((i, done)) = SINGLE.at(time) {
        if !leads(i) {
            return ellipse(done, 0.6);
        }
        let keys = [
            (0.00, MOUTH),
            (0.20, [8.6, 5.0, -1.6]),
            (0.40, [7.6, 4.9, 3.0]),
            (0.75, [12.4, 2.8, 0.4]),
            (1.00, MOUTH),
        ];
        return track(done, &keys).into();
    }
    if let Some((_, done)) = LICKS.at(time) {
        return ellipse(done, 0.35);
    }
    let size = |i: u8| if leads(i) { 1.2 } else { 0.8 };
    ELLIPSES
        .at(time)
        .map_or(MOUTH.into(), |(i, done)| ellipse(done, size(i)))
}
