//! How the mouse hops up and lands on its bottom.
//!
//! It crouches and pushes itself off, first with the forelegs and then with the
//! hind legs. In the air, it leans back, and its hind legs and its tail swing ahead
//! below it. So it comes down on its bottom, right where its nose has pointed, with
//! the tail between its legs. Then it raises its upper body, rocks forward over its
//! feet and kicks itself back to where it came from. The tail swings back below it
//! in the air, and it lands on all fours.
//!
//! Lengths are in logical pixels for a [`girth`](super::Build::girth) of 1.0, and
//! places are ahead and up. Both are compared to the mouse at rest where it says so.

use super::smooth;
use glam::Vec2;

/// How long all of it takes, in seconds.
pub const TIME: f32 = 1.20;
/// It lands on its bottom when this much of it is over.
pub const LANDED: f32 = FORTH.down / TIME;
/// It sits still when this much of it is over.
pub const SEATED: f32 = 0.55 / TIME;

/// In pixels per second squared. The trunk of a real mouse is 5.9 cm long, so there
/// are 4.4 pixels to its centimetre.
const GRAVITY: f32 = 981.0 * 4.4;

/// Onto its bottom, and back onto its feet.
const FORTH: Leap = Leap {
    off: 0.14,
    down: 0.31,
    duck: -1.1,
    push: 6.5,
    land: 0.0,
};
const BACK: Leap = Leap {
    off: 0.90,
    down: 1.03,
    // The bottom is below the hips as long as the trunk is raised.
    duck: 1.8,
    push: 5.5,
    land: 2.0,
};

struct Leap {
    /// When it leaves the ground and when it lands, in seconds.
    off: f32,
    down: f32,
    /// How far the hips are above their usual height when the legs begin to push,
    /// when the feet leave the ground and when it lands.
    duck: f32,
    push: f32,
    land: f32,
}

impl Leap {
    /// How fast it leaves the ground, so as to be in the air for so long.
    const fn speed(&self) -> f32 {
        let flight = self.down - self.off;
        GRAVITY * flight / 2.0 + (self.land - self.push) / flight
    }

    /// When the legs begin to push. They do so evenly until it has that speed.
    const fn start(&self) -> f32 {
        self.off - 2.0 * (self.push - self.duck) / self.speed()
    }

    /// How high the hips are from then on until it lands.
    fn lift(&self, t: f32) -> f32 {
        let start = self.start();
        if t < self.off {
            let pushed = (t - start) / (self.off - start);
            return self.duck + (self.push - self.duck) * pushed * pushed;
        }
        let t = t - self.off;
        self.push + self.speed() * t - GRAVITY * t * t / 2.0
    }

    /// How much of the way to where it lands is behind it, from 0 to 1.
    fn covered(&self, t: f32) -> f32 {
        /// It takes so long to get up to speed before it leaves the ground, and to stop
        /// after it has landed. In the air, the speed does not change.
        const RAMP: f32 = 0.05;
        let ramp = |t: f32| match t.max(0.0) {
            t if t < RAMP => t * t / (2.0 * RAMP),
            t => t - RAMP / 2.0,
        };
        let run = ramp(t - self.off + RAMP) - ramp(t - self.down);
        run / (self.down - self.off + RAMP)
    }

    fn middle(&self) -> f32 {
        self.off.midpoint(self.down)
    }
}

/// How the mouse holds itself.
#[derive(Clone, Copy, Debug)]
pub struct Posture {
    /// How far the trunk is raised compared to one at rest: at the pelvis, the loins,
    /// the chest and the neck, in radians.
    pub back: [f32; 4],
    /// The same for the head, which does not follow the trunk.
    pub head: f32,
    /// From 0 to 1, how much of the way to where it falls on its bottom the body is
    /// ahead, and the same for the place of its feet.
    pub gone: f32,
    pub feet_gone: f32,
    /// How far the hips are ahead of their place, apart from that.
    pub shift: f32,
    /// 0 when they are as high as they are at rest, 1 when it sits on the ground, and
    /// how much higher they are than that.
    pub seated: f32,
    pub lift: f32,
    /// From 0 to 1, how much they are raised further if the bottom would get into the
    /// ground otherwise.
    pub clear: f32,
    /// From 0 to 1, how much of the posture of the legs is given by what follows. The
    /// rest is how it stands or runs.
    pub posed: f32,
    pub hind_feet: Foot,
    pub forefeet: Foot,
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

impl Foot {
    pub fn lerp(self, to: Self, t: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Self {
            free: self.free.lerp(to.free, t),
            planted: self.planted.lerp(to.planted, t),
            freed: mix(self.freed, to.freed),
            pitch: mix(self.pitch, to.pitch),
            apart: mix(self.apart, to.apart),
        }
    }
}

pub fn posture(progress: f32) -> Posture {
    let t = progress * TIME;
    let [pelvis, loins, chest, neck, head] = track(
        t,
        &[
            (0.00, [0.0, 0.0, 0.0, 0.0, 0.0]),
            (0.08, [2.0, 0.0, -4.0, -7.0, -3.0]),
            (FORTH.off, [40.0, 44.0, 44.0, 40.0, 22.0]),
            (0.22, [66.0, 64.0, 60.0, 52.0, 16.0]),
            (FORTH.down, [84.0, 78.0, 67.0, 55.0, 4.0]),
            // The upper body goes on for a moment, and the head nods.
            (0.38, [102.0, 100.0, 91.0, 74.0, -11.0]),
            (0.48, [97.0, 95.0, 87.0, 70.0, 5.0]),
            (0.60, [97.0, 95.0, 86.0, 69.0, 7.0]),
            (0.77, [76.0, 66.0, 55.0, 46.0, 14.0]),
            // It rocks over its feet and lets the chest down while it flies back.
            (0.86, [46.0, 38.0, 28.0, 22.0, 12.0]),
            (BACK.off, [38.0, 30.0, 24.0, 20.0, 12.0]),
            (BACK.down, [8.0, 4.0, 1.0, 0.0, 3.0]),
            (1.08, [3.0, -3.0, -7.0, -6.0, 1.0]),
            (TIME, [0.0, 0.0, 0.0, 0.0, 0.0]),
        ],
    )
    .map(f32::to_radians);
    let [shift, seated] = track(
        t,
        &[
            (0.00, [0.0, 0.0]),
            (0.08, [-0.6, 0.0]),
            (FORTH.off, [0.0, 0.0]),
            (FORTH.down, [-9.0, 1.0]),
            (0.38, [-9.6, 1.0]),
            (0.62, [-9.6, 1.0]),
            (0.77, [-7.0, 0.8]),
            (0.86, [-2.5, 0.0]),
            (BACK.off, [-1.8, 0.0]),
            (BACK.down, [0.0, 0.0]),
            (TIME, [0.0, 0.0]),
        ],
    );
    Posture {
        back: [pelvis, loins, chest, neck],
        head,
        gone: FORTH.covered(t) - BACK.covered(t),
        // They move on while they are in the air.
        feet_gone: f32::from((FORTH.middle()..BACK.middle()).contains(&t)),
        shift,
        seated,
        lift: lift(t),
        clear: 0.0,
        posed: smooth(t / 0.04) * (1.0 - smooth((t - 1.12) / (TIME - 1.12))),
        hind_feet: hind_feet(t),
        forefeet: forefeet(t),
    }
}

/// How high the hips are above where they would be without any momentum.
fn lift(t: f32) -> f32 {
    if t < FORTH.start() {
        return FORTH.duck * smooth(t / 0.08);
    }
    for leap in [&FORTH, &BACK] {
        if (leap.start()..leap.down).contains(&t) {
            return leap.lift(t);
        }
    }
    let keys = [
        // The bottom is soft.
        (FORTH.down, [FORTH.land]),
        (0.345, [-1.1]),
        (0.40, [0.4]),
        (0.46, [0.0]),
        (0.78, [0.0]),
        (BACK.start(), [BACK.duck]),
        (BACK.down, [BACK.land]),
        (1.08, [-0.8]),
        (1.16, [0.0]),
    ];
    track(t, &keys)[0]
}

fn hind_feet(t: f32) -> Foot {
    let [ahead, up] = track(
        t,
        &[
            (FORTH.off, [3.6, -12.0]),
            (0.18, [3.4, -10.5]),
            (0.24, [7.2, -7.4]),
            (FORTH.down, [9.6, -4.2]),
            (BACK.off, [9.0, -9.6]),
            (0.96, [6.8, -8.0]),
            (BACK.down, [4.6, -7.4]),
        ],
    );
    let [x, z, freed, pitch, apart] = track(
        t,
        &[
            (0.00, [0.0, 0.0, 0.0, -5.0, 0.0]),
            (0.08, [0.0, 0.0, 0.0, -5.0, 0.0]),
            // On tiptoe.
            (FORTH.off, [0.0, 0.0, 0.0, -68.0, 0.0]),
            (0.18, [0.0, 0.0, 1.0, -52.0, 0.2]),
            (0.24, [-2.0, 2.0, 1.0, 8.0, 0.8]),
            // On the heels, with the soles ahead.
            (FORTH.down, [-4.4, 4.6, 0.0, 62.0, 1.6]),
            (0.36, [-4.6, 6.2, 0.0, 84.0, 2.2]),
            (0.46, [-5.0, 5.0, 0.0, 74.0, 2.0]),
            (0.62, [-5.0, 5.0, 0.0, 74.0, 2.0]),
            (0.77, [0.0, 0.0, 0.0, -5.0, 0.0]),
            (0.86, [0.0, 0.0, 0.0, -5.0, 0.0]),
            (BACK.off, [0.0, 0.0, 0.0, -38.0, 0.0]),
            (0.93, [0.0, 0.0, 1.0, -36.0, 0.0]),
            (0.98, [0.0, 0.0, 1.0, -14.0, 0.0]),
            (BACK.down, [0.0, 0.0, 0.0, -5.0, 0.0]),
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
            (FORTH.down, [5.2, -0.8, 1.0, -5.0, 2.6]),
            (0.38, [5.4, -2.4, 1.0, -45.0, 1.0]),
            // ... and lets them hang before its chest.
            (0.50, [4.8, -3.2, 1.0, -62.0, 0.2]),
            (0.77, [5.0, -3.4, 1.0, -55.0, 0.0]),
            (0.90, [5.4, -3.6, 1.0, -45.0, 0.0]),
            (1.00, [5.0, -4.2, 1.0, -28.0, 0.0]),
            (1.06, [4.0, -4.2, 0.0, -24.0, 0.0]),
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
    let back = smooth((t - 0.88 - 0.08 * along) / 0.10);
    ahead - back
}

/// The values at a time between the `keys`, without a jerk and without overshooting.
pub(super) fn track<const N: usize>(t: f32, keys: &[(f32, [f32; N])]) -> [f32; N] {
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
        for leap in [FORTH, BACK] {
            let mut t = leap.off + STEP;
            while t < leap.down - STEP {
                let pull = (lift(t + STEP) - 2.0 * lift(t) + lift(t - STEP)) / (STEP * STEP);
                assert!((pull / GRAVITY + 1.0).abs() < 0.05, "{pull} after {t} s");
                t += STEP;
            }
            assert!((lift(leap.off) - leap.push).abs() < 0.01);
            assert!((lift(leap.down) - leap.land).abs() < 0.01);
        }
    }

    #[test]
    fn it_leaves_the_ground_without_a_jerk() {
        for leap in [FORTH, BACK] {
            for at in [leap.start(), leap.off, leap.down] {
                let gap = (lift(at + 1e-4) - lift(at - 1e-4)).abs();
                assert!(gap < 0.1, "{gap} after {at} s");
            }
            let speed = |t: f32| (lift(t + 1e-3) - lift(t)) / 1e-3;
            let (before, after) = (speed(leap.off - 2e-3), speed(leap.off + 1e-3));
            assert!((after / before - 1.0).abs() < 0.1, "{before} {after}");
        }
    }

    #[test]
    fn it_goes_all_the_way_and_back_at_an_even_speed() {
        let gone = |t: f32| posture(t / TIME).gone;
        assert_eq!(gone(0.0), 0.0);
        assert!((gone(SEATED * TIME) - 1.0).abs() < 1e-4);
        assert!(gone(TIME).abs() < 1e-4);
        for leap in [FORTH, BACK] {
            let speed = |t: f32| (gone(t + STEP) - gone(t - STEP)) / (2.0 * STEP);
            let usual = speed(leap.middle());
            for t in [leap.off + 2.0 * STEP, leap.down - 2.0 * STEP] {
                assert!((speed(t) / usual - 1.0).abs() < 0.01, "after {t} s");
            }
        }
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
