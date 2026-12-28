//! How the feet go.
//!
//! A mouse walks when it is slow, trots when it is in a hurry and gallops or
//! bounds when it flees. The numbers are from mice on a treadmill and a runway:
//! Lemieux et al. 2016 (doi:10.3389/fnins.2016.00042) and Bellardita and Kiehn
//! 2015 (PMC4469368). They are in centimetres, as measured there; the pet is
//! compared to a real mouse by the length of the trunk.

use super::{ease, gallop};
use std::f32::consts::{PI, TAU};

/// The trunk of a real mouse, in centimetres.
pub(super) const TRUNK_CM: f32 = 5.9;
/// Real mice take no more strides than this per second, and more would only
/// alias into a flicker on a display of 60 Hz. The feet slide beyond it.
const MOST_STRIDES: f32 = 10.5;
/// How high a foot is lifted. In a bound it is twice that.
const LIFT: f32 = 0.6;

#[derive(Clone, Copy, Debug)]
struct Manner {
    /// In centimetres per second.
    speed: f32,
    /// How far the body gets from one landing of a foot to the next.
    stride: f32,
    /// The share of that time in which the foot is on the ground.
    grounded: f32,
    /// When a forefoot lands after the hind foot on the same side, as a share of
    /// the stride.
    fore: f32,
    /// 0 when the left and the right foot take turns, 1 when they go together.
    together: f32,
}

const fn manner(speed: f32, stride: f32, grounded: f32, fore: f32, together: f32) -> Manner {
    Manner {
        speed,
        stride,
        grounded,
        fore,
        together,
    }
}

const MANNERS: [Manner; 6] = [
    // A walk: one foot after the other, with three on the ground.
    manner(7.0, 3.4, 0.75, 0.25, 0.0),
    // A trot: a forefoot goes with the hind foot on the other side.
    manner(18.0, 4.2, 0.62, 0.5, 0.0),
    manner(55.0, 7.0, 0.5, 0.5, 0.0),
    // A gallop: the hind feet land one shortly after the other, then the
    // forefeet.
    manner(85.0, 9.1, 0.42, 0.5, 0.6),
    // A bound: both hind feet, then both forefeet.
    manner(110.0, 10.8, 0.36, 0.5, 0.95),
    manner(125.0, 11.5, 0.35, 0.5, 0.95),
];

impl Manner {
    fn at(speed: f32) -> Self {
        let i = MANNERS.partition_point(|m| m.speed <= speed);
        let (Some(from), Some(to)) = (i.checked_sub(1).map(|i| MANNERS[i]), MANNERS.get(i)) else {
            return MANNERS[i.min(MANNERS.len() - 1)];
        };
        let t = (speed - from.speed) / (to.speed - from.speed);
        let mix = |a: f32, b: f32| a + (b - a) * t;
        manner(
            speed,
            mix(from.stride, to.stride),
            mix(from.grounded, to.grounded),
            mix(from.fore, to.fore),
            mix(from.together, to.together),
        )
    }
}

/// Where a foot is compared to where it is when the mouse stands still.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Step {
    pub ahead: f32,
    pub up: f32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Gait {
    /// Pixels at size 1.0 per centimetre.
    scale: f32,
    /// In centimetres per second.
    speed: f32,
    /// How much of the current stride is done, from 0 to 1. It begins when the
    /// left hind foot lands.
    pub done: f32,
    /// 0 when the feet are still, 1 when they are running.
    pub going: f32,
}

impl Gait {
    /// `trunk` is in pixels at size 1.0, as are all other lengths.
    pub fn new(trunk: f32) -> Self {
        Self {
            scale: trunk / TRUNK_CM,
            speed: 0.0,
            done: 0.0,
            going: 0.0,
        }
    }

    /// `gallop` is how much it gallops instead, from 0 to 1. That has its own number of
    /// strides, but the same beginning and end of each.
    pub fn update(&mut self, travelled: f32, gallop: f32, dt: f32) {
        if dt == 0.0 {
            return;
        }
        let travelled = travelled / self.scale;
        self.speed += (travelled / dt - self.speed) * ease(12.0, dt);
        // It has no faster gait than the last. A cursor that has jumped must not keep
        // the legs going for long.
        self.speed = self.speed.min(MANNERS[MANNERS.len() - 1].speed);
        let strides = (travelled / Manner::at(self.speed).stride).min(MOST_STRIDES * dt);
        let strides = strides + (gallop::STRIDES_PER_SECOND * dt - strides) * gallop;
        self.done = (self.done + strides).fract();
        self.going += (f32::from(self.speed > 2.0) - self.going) * ease(16.0, dt);
    }

    pub fn hind_foot(&self, left: bool) -> Step {
        self.step(0.0, left)
    }

    pub fn forefoot(&self, left: bool) -> Step {
        self.step(Manner::at(self.speed).fore, left)
    }

    /// `lands` is when the left one of the two feet lands.
    fn step(&self, lands: f32, left: bool) -> Step {
        let manner = Manner::at(self.speed);
        let later = if left {
            0.0
        } else {
            0.5 * (1.0 - manner.together)
        };
        let t = (self.done - lands - later).rem_euclid(1.0);
        // The body passes over a foot that is on the ground.
        let reach = manner.stride * manner.grounded * self.scale * self.going;
        if t < manner.grounded {
            Step {
                ahead: reach * (0.5 - t / manner.grounded),
                up: 0.0,
            }
        } else {
            let t = (t - manner.grounded) / (1.0 - manner.grounded);
            let lift = LIFT * (1.0 + manner.together) * self.scale * self.going;
            // It is highest soon after it has left the ground and then reaches ahead
            // low.
            Step {
                ahead: reach * -0.5 * (t * PI).cos(),
                up: lift * (t.sqrt() * PI).sin().max(0.0),
            }
        }
    }

    /// How far the middle of the back is raised.
    pub fn arch(&self) -> f32 {
        let together = Manner::at(self.speed).together;
        // It sinks a little whenever a hind foot carries it.
        let bob = 0.5 * (self.done * 2.0 * TAU).cos();
        // In a bound it is bent when the hind feet reach ahead to land, and
        // stretched when they have pushed the body off.
        let bend = 1.6 * (self.done * TAU).cos();
        (bob + (bend - bob) * together) * self.going
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 0.001;

    /// A mouse whose pixels are centimetres and that has run long enough to do so
    /// evenly.
    fn running(speed: f32) -> Gait {
        let mut gait = Gait::new(TRUNK_CM);
        for _ in 0..2000 {
            gait.update(speed * DT, 0.0, DT);
        }
        gait
    }

    /// Left and right hind foot, left and right forefoot.
    fn feet(gait: &Gait) -> [Step; 4] {
        [
            gait.hind_foot(true),
            gait.hind_foot(false),
            gait.forefoot(true),
            gait.forefoot(false),
        ]
    }

    /// The feet that are on the ground during one second.
    fn footprints(speed: f32) -> Vec<[bool; 4]> {
        let mut gait = running(speed);
        (0..1000)
            .map(|_| {
                gait.update(speed * DT, 0.0, DT);
                feet(&gait).map(|foot| foot.up == 0.0)
            })
            .collect()
    }

    fn share(prints: &[[bool; 4]], what: impl Fn(&[bool; 4]) -> bool) -> f32 {
        prints.iter().filter(|p| what(p)).count() as f32 / prints.len() as f32
    }

    #[test]
    fn a_foot_on_the_ground_stays_where_it_is() {
        for speed in [3.0, 10.0, 25.0, 60.0, 90.0, 115.0] {
            let mut gait = running(speed);
            for _ in 0..1000 {
                let before = feet(&gait);
                gait.update(speed * DT, 0.0, DT);
                for (before, after) in before.iter().zip(feet(&gait)) {
                    if before.up == 0.0 && after.up == 0.0 && after.ahead < before.ahead {
                        let slid = after.ahead - before.ahead + speed * DT;
                        assert!(slid.abs() < 0.02 * speed * DT, "{slid} at {speed} cm/s");
                    }
                }
            }
        }
    }

    #[test]
    fn it_walks_then_trots_then_bounds() {
        let walk = footprints(7.0);
        assert!(share(&walk, |p| p.iter().filter(|on| **on).count() >= 3) > 0.9);

        let trot = footprints(50.0);
        assert!(share(&trot, |p| p[0] == p[3] && p[1] == p[2]) > 0.95);

        let bound = footprints(120.0);
        assert!(share(&bound, |p| p[0] == p[1] && p[2] == p[3]) > 0.85);
        assert!(share(&bound, |p| p[0] && p[2]) < 0.05);
    }
}
