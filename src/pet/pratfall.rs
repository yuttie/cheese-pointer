//! How the mouse hops up and lands on its bottom.
//!
//! It crouches and pushes itself off, first with the forelegs and then with the
//! hind legs. In the air, it leans back, and its hind legs and its tail swing ahead
//! below it. So it comes down on its bottom, behind the place where it stood, with
//! the tail between its legs. Then it raises its upper body and rocks forward over
//! its feet until it stands on all fours again.
//!
//! Lengths are in logical pixels for a [`girth`](super::Build::girth) of 1.0, and
//! places are ahead and up. Both are compared to the mouse at rest where it says so.

use super::smooth;
use glam::Vec2;

/// How long all of it takes, and when it leaves the ground and lands, in seconds.
pub const TIME: f32 = 1.24;
const OFF: f32 = 0.14;
const DOWN: f32 = 0.31;
/// It lands when this much of it is over.
pub const LANDED: f32 = DOWN / TIME;

/// In pixels per second squared. The trunk of a real mouse is 5.9 cm long, so there
/// are 4.4 pixels to its centimetre.
const GRAVITY: f32 = 981.0 * 4.4;
/// How far it ducks to gather momentum, and how far its legs push the hips up from
/// their usual height before the feet leave the ground.
const DUCK: f32 = -1.1;
const PUSH: f32 = 6.5;

/// How the mouse holds itself.
#[derive(Clone, Copy, Debug)]
pub struct Posture {
    /// How far the trunk is raised compared to one at rest: at the pelvis, the loins,
    /// the chest and the neck, in radians.
    pub back: [f32; 4],
    /// The same for the head, which does not follow the trunk.
    pub head: f32,
    /// How far the hips are ahead of their place.
    pub shift: f32,
    /// 0 when they are as high as they are at rest, 1 when it sits on the ground, and
    /// how much higher they are than that.
    pub seated: f32,
    pub lift: f32,
    /// From 0 to 1, how much of the posture of the legs is given by what follows. The
    /// rest is how it stands or runs.
    pub posed: f32,
    pub hind_feet: Foot,
    pub forefeet: Foot,
    /// How high it lifts the feet on one side for the tail, which has to pass them on
    /// its way back: the forefoot and the hind foot.
    pub steps: [f32; 2],
}

/// Where the ball of a foot or the palm of a hand is.
#[derive(Clone, Copy, Debug)]
pub struct Foot {
    /// Compared to the hips, or to the shoulder for a forefoot, when it is free.
    pub free: Vec2,
    /// On the ground, compared to where it is at rest.
    pub planted: Vec2,
    /// From 0, on the ground, to 1, free.
    pub freed: f32,
    /// How far the toes are higher than the heel, or the fingers than the wrist, in
    /// radians.
    pub pitch: f32,
    /// How much farther than at rest it is from the other foot.
    pub apart: f32,
}

pub fn posture(progress: f32) -> Posture {
    let t = progress * TIME;
    let [pelvis, loins, chest, neck, head] = track(
        t,
        &[
            (0.00, [0.0, 0.0, 0.0, 0.0, 0.0]),
            (0.08, [2.0, 0.0, -4.0, -7.0, -3.0]),
            (OFF, [40.0, 44.0, 44.0, 40.0, 22.0]),
            (0.22, [66.0, 64.0, 60.0, 52.0, 16.0]),
            (DOWN, [84.0, 78.0, 67.0, 55.0, 4.0]),
            // The upper body goes on for a moment, and the head nods.
            (0.38, [102.0, 100.0, 91.0, 74.0, -11.0]),
            (0.48, [97.0, 95.0, 87.0, 70.0, 5.0]),
            (0.60, [97.0, 95.0, 86.0, 69.0, 7.0]),
            (0.77, [76.0, 66.0, 55.0, 46.0, 14.0]),
            (0.88, [42.0, 30.0, 18.0, 12.0, 10.0]),
            // It lands on its forepaws and then lowers the hips.
            (0.96, [12.0, -4.0, -11.0, -10.0, 4.0]),
            (1.08, [4.0, -2.0, -6.0, -5.0, 2.0]),
            (TIME, [0.0, 0.0, 0.0, 0.0, 0.0]),
        ],
    )
    .map(f32::to_radians);
    let [shift, seated] = track(
        t,
        &[
            (0.00, [0.0, 0.0]),
            (0.08, [-0.6, 0.0]),
            (OFF, [0.0, 0.0]),
            (DOWN, [-9.0, 1.0]),
            (0.38, [-9.6, 1.0]),
            (0.62, [-9.6, 1.0]),
            (0.77, [-7.0, 0.8]),
            (0.88, [-2.8, 0.25]),
            (0.96, [-0.4, 0.0]),
            (1.08, [0.0, 0.0]),
            (TIME, [0.0, 0.0]),
        ],
    );
    Posture {
        back: [pelvis, loins, chest, neck],
        head,
        shift,
        seated,
        lift: lift(t),
        posed: smooth(t / 0.04) * (1.0 - smooth((t - 1.14) / (TIME - 1.14))),
        hind_feet: hind_feet(t),
        forefeet: forefeet(t),
        steps: track(
            t,
            &[
                (0.88, [0.0, 0.0]),
                (0.93, [2.5, 4.5]),
                (0.97, [2.5, 4.5]),
                (1.00, [0.5, 4.5]),
                (1.03, [0.0, 2.6]),
                (1.08, [0.0, 0.0]),
            ],
        ),
    }
}

/// How high the hips are above where they would be without any momentum.
fn lift(t: f32) -> f32 {
    /// It is in the air for so long.
    const FLIGHT: f32 = DOWN - OFF;
    /// How fast it has to leave the ground for that.
    const SPEED: f32 = GRAVITY * FLIGHT / 2.0 - PUSH / FLIGHT;
    /// The legs push evenly until it has that speed.
    const PUSHING: f32 = 2.0 * (PUSH - DUCK) / SPEED;
    match t {
        t if t < OFF - PUSHING => DUCK * smooth(t / 0.08),
        t if t < OFF => DUCK + (PUSH - DUCK) * ((t - OFF) / PUSHING + 1.0).powi(2),
        t if t < DOWN => {
            let t = t - OFF;
            PUSH + SPEED * t - GRAVITY * t * t / 2.0
        },
        _ => {
            // The bottom is soft. Getting up, it raises the hips to free the tail.
            let keys = [
                (DOWN, [0.0]),
                (0.345, [-1.1]),
                (0.40, [0.4]),
                (0.46, [0.0]),
                (0.78, [0.0]),
                (0.95, [2.0]),
                (1.04, [2.0]),
                (1.18, [0.0]),
            ];
            track(t, &keys)[0]
        },
    }
}

fn hind_feet(t: f32) -> Foot {
    let [ahead, up] = track(
        t,
        &[
            (OFF, [3.6, -12.0]),
            (0.18, [3.4, -10.5]),
            (0.24, [7.2, -7.4]),
            (DOWN, [9.6, -4.2]),
        ],
    );
    let [x, z, freed, pitch, apart] = track(
        t,
        &[
            (0.00, [0.0, 0.0, 0.0, -5.0, 0.0]),
            (0.08, [0.0, 0.0, 0.0, -5.0, 0.0]),
            // On tiptoe.
            (OFF, [0.0, 0.0, 0.0, -68.0, 0.0]),
            (0.18, [0.0, 0.0, 1.0, -52.0, 0.2]),
            (0.24, [-2.0, 2.0, 1.0, 8.0, 0.8]),
            // On the heels, with the soles ahead.
            (DOWN, [-4.4, 4.6, 0.0, 62.0, 1.6]),
            (0.36, [-4.6, 6.2, 0.0, 84.0, 2.2]),
            (0.46, [-5.0, 5.0, 0.0, 74.0, 2.0]),
            (0.62, [-5.0, 5.0, 0.0, 74.0, 2.0]),
            (0.77, [0.0, 0.0, 0.0, -5.0, 0.0]),
        ],
    );
    Foot {
        free: Vec2::new(ahead, up),
        planted: Vec2::new(x, z),
        freed,
        pitch: pitch.to_radians(),
        apart,
    }
}

fn forefeet(t: f32) -> Foot {
    let [ahead, up, freed, pitch, apart] = track(
        t,
        &[
            (0.00, [4.0, -4.2, 0.0, -24.0, 0.0]),
            (0.08, [4.0, -4.2, 0.0, -24.0, 0.0]),
            (0.13, [4.2, -4.0, 1.0, -50.0, 0.0]),
            (0.22, [5.4, -2.0, 1.0, -35.0, 0.6]),
            // It flings them up when it falls ...
            (DOWN, [5.2, -0.8, 1.0, -5.0, 2.6]),
            (0.38, [5.4, -2.4, 1.0, -45.0, 1.0]),
            // ... and lets them hang before its chest.
            (0.50, [4.8, -3.2, 1.0, -62.0, 0.2]),
            (0.77, [5.0, -3.4, 1.0, -55.0, 0.0]),
            (0.88, [5.4, -3.8, 0.9, -20.0, 0.0]),
            (0.96, [4.0, -4.2, 0.0, -24.0, 0.0]),
        ],
    );
    Foot {
        free: Vec2::new(ahead, up),
        planted: Vec2::ZERO,
        freed,
        pitch: pitch.to_radians(),
        apart,
    }
}

/// How far a link of the tail has swung from behind the mouse to ahead of it, from 0
/// to 1. `along` is 0 at the root and 1 at the tip, which moves last.
pub fn tail_swing(progress: f32, along: f32) -> f32 {
    let t = progress * TIME;
    // It is all there when the mouse lands.
    let ahead = smooth((t - 0.13 - 0.08 * along) / 0.10);
    let back = smooth((t - 0.88 - 0.24 * along) / 0.08);
    ahead - back
}

/// The values at a time between the `keys`, without a jerk and without overshooting.
fn track<const N: usize>(t: f32, keys: &[(f32, [f32; N])]) -> [f32; N] {
    let i = keys.partition_point(|key| key.0 <= t);
    if i == 0 || i == keys.len() {
        return keys[i.min(keys.len() - 1)].1;
    }
    let slope = |i: usize, n: usize| {
        let ((from, a), (to, b)) = (keys[i - 1], keys[i]);
        (b[n] - a[n]) / (to - from)
    };
    // It pauses where it turns back.
    let speed = |i: usize, n: usize| {
        if i == 0 || i == keys.len() - 1 {
            return 0.0;
        }
        let (before, after) = (slope(i, n), slope(i + 1, n));
        if before * after <= 0.0 {
            0.0
        } else {
            2.0 * before * after / (before + after)
        }
    };
    let ((from, a), (to, b)) = (keys[i - 1], keys[i]);
    let length = to - from;
    let u = (t - from) / length;
    // A cubic Hermite spline.
    std::array::from_fn(|n| {
        let bent = (1.0 - u) * speed(i - 1, n) - u * speed(i, n);
        let straight = a[n] + (b[n] - a[n]) * smooth(u);
        straight + u * (1.0 - u) * length * bent
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEP: f32 = 0.002;

    #[test]
    fn it_falls_as_fast_as_anything_else() {
        let mut t = OFF + STEP;
        while t < DOWN - STEP {
            let pull = (lift(t + STEP) - 2.0 * lift(t) + lift(t - STEP)) / (STEP * STEP);
            assert!((pull / GRAVITY + 1.0).abs() < 0.05, "{pull} after {t} s");
            t += STEP;
        }
        assert!((lift(OFF) - PUSH).abs() < 0.01);
        assert!(lift(DOWN).abs() < 0.01);
    }

    #[test]
    fn it_leaves_the_ground_without_a_jerk() {
        for at in [OFF, DOWN] {
            let gap = (lift(at + 1e-4) - lift(at - 1e-4)).abs();
            assert!(gap < 0.1, "{gap} after {at} s");
        }
        let speed = |t: f32| (lift(t + 1e-3) - lift(t)) / 1e-3;
        let (before, after) = (speed(OFF - 2e-3), speed(OFF + 1e-3));
        assert!((after / before - 1.0).abs() < 0.1, "{before} {after}");
    }

    #[test]
    fn a_track_passes_through_its_keys_and_never_beyond() {
        let keys = [(0.0, [0.0]), (1.0, [2.0]), (1.5, [5.0]), (3.0, [5.0])];
        for (t, value) in keys {
            assert_eq!(track(t, &keys), value);
        }
        let values = (0..=300).map(|i| track(i as f32 / 100.0, &keys)[0]);
        let values: Vec<f32> = values.collect();
        assert!(values.is_sorted_by(|a, b| *a <= b + 1e-5), "{values:?}");
    }
}
