//! How bones move: they turn against each other but keep their lengths.

use crate::pet::TAIL_JOINTS;
use glam::{Vec2, Vec3, Vec3Swizzles};
use std::f32::consts::{PI, TAU};

/// A place along the back.
#[derive(Clone, Copy, Debug)]
pub struct Vertebra {
    /// Where it is at rest, ahead and up.
    pub rest: Vec2,
    /// Where it is now, and how far it is pitched up compared to that, in radians.
    pub at: Vec2,
    pub pitch: f32,
}

/// The trunk as seen from the side. What is around the backbone turns with it.
#[derive(Clone, Copy, Debug)]
pub struct Back<const N: usize>(pub [Vertebra; N]);

impl<const N: usize> Back<N> {
    /// `rest` goes from the neck to the root of the tail, and `pitch` says how far
    /// it is pitched up there.
    pub fn new(rest: [Vec2; N], pitch: [f32; N]) -> Self {
        let mut at = rest;
        for i in 1..N {
            let link = Vec2::from_angle((pitch[i - 1] + pitch[i]) / 2.0);
            at[i] = at[i - 1] + link.rotate(rest[i] - rest[i - 1]);
        }
        Self(std::array::from_fn(|i| Vertebra {
            rest: rest[i],
            at: at[i],
            pitch: pitch[i],
        }))
    }

    pub fn shift(&mut self, by: Vec2) {
        for vertebra in &mut self.0 {
            vertebra.at += by;
        }
    }

    /// Where a point of the trunk is, given where it is at rest.
    pub fn place(&self, point: Vec2) -> Vec2 {
        let joints = &self.0;
        let i = joints
            .partition_point(|v| v.rest.x > point.x)
            .clamp(1, N - 1);
        let (from, to) = (joints[i - 1], joints[i]);
        let t = (from.rest.x - point.x) / (from.rest.x - to.rest.x);
        // Beyond either end, it is as stiff as a board.
        let t = t.clamp(0.0, 1.0);
        let off = point - from.rest.lerp(to.rest, t);
        let pitch = from.pitch + (to.pitch - from.pitch) * t;
        from.at.lerp(to.at, t) + Vec2::from_angle(pitch).rotate(off)
    }
}

/// Where the elbow or the knee between two bones of the given `lengths` is, and the
/// far end of the second one, which gets as close to `target` as it can. The joint
/// bends `towards` that direction.
pub fn reach(from: Vec3, target: Vec3, lengths: (f32, f32), towards: Vec3) -> [Vec3; 2] {
    /// A leg is never quite straight.
    const STRAIGHT: f32 = 0.985;
    let (upper, lower) = lengths;
    let way = (target - from).normalize_or(Vec3::NEG_Z);
    let (least, most) = ((upper - lower).abs() * 1.05, (upper + lower) * STRAIGHT);
    let distance = target.distance(from).clamp(least, most);
    // The law of cosines.
    let along = (upper * upper - lower * lower + distance * distance) / (2.0 * distance);
    let aside = (upper * upper - along * along).max(0.0).sqrt();
    let bend = towards.reject_from_normalized(way).normalize_or_zero();
    [from + way * along + bend * aside, from + way * distance]
}

/// A link of the tail.
#[derive(Clone, Copy, Debug, Default)]
pub struct Link {
    length: f32,
    /// How far it is turned to the side, seen from above, and down, compared to one
    /// that points straight back, in radians.
    aside: f32,
    down: f32,
}

pub type Tail = [Vec3; TAIL_JOINTS];
type Links = [Link; TAIL_JOINTS - 1];

/// The links of a tail that lies on the ground. `back` points away from the mouse, and
/// `hung` is how much higher than there a joint is, which does not make it longer.
pub fn lying(tail: &Tail, back: Vec2, hung: impl Fn(usize) -> f32) -> Links {
    let (mut aside, mut before) = (0.0, back);
    std::array::from_fn(|i| {
        let link = tail[i + 1] - tail[i];
        // Counting on from the one before, as it may be wrapped around the body.
        aside += before.angle_to(link.xy());
        before = link.xy();
        let length = link.length();
        let fall = hung(i) - hung(i + 1) - link.z;
        Link {
            length,
            aside,
            down: (fall / length).clamp(-0.95, 0.95).asin(),
        }
    })
}

/// The links of a tail that is straight behind the mouse, but may point anywhere up
/// or down.
pub fn upright(tail: &Tail, back: Vec2) -> Links {
    let mut down = 0.0_f32;
    std::array::from_fn(|i| {
        let link = tail[i + 1] - tail[i];
        let angle = (-link.z).atan2(link.xy().dot(back));
        down += (angle - down + PI).rem_euclid(TAU) - PI;
        Link {
            length: link.length(),
            aside: 0.0,
            down,
        }
    })
}

/// A tail that swings below the body to a place ahead of it.
#[derive(Clone, Copy)]
pub struct Swing<'a> {
    pub root: Vec3,
    /// Where the tip gets to.
    pub target: Vec3,
    /// To which side it gives way where there is no room below it, as a factor.
    pub side: f32,
    /// From 0 to 1, how much it winds so as not to get beyond the target.
    pub winding: f32,
    /// How far a link has swung, from 0 to 1, given how far along the tail it is.
    pub swung: &'a dyn Fn(f32) -> f32,
    /// How high the ground is there.
    pub ground: &'a dyn Fn(Vec2) -> f32,
}

impl Swing<'_> {
    /// Away from the mouse, seen from the target.
    pub fn back(&self) -> Vec2 {
        (self.root - self.target).xy().normalize_or(Vec2::Y)
    }

    pub fn tail(&self, links: &Links) -> Tail {
        let back = self.back();
        // It is longer than the way, so once it is past the feet, it lies there in the
        // shape of an S. The mean of cos(a sin x) is close to (1 - a² / 8)².
        const PAST_FEET: f32 = 0.2;
        let length: f32 = links.iter().map(|link| link.length).sum();
        let spare = 1.0 - self.root.xy().distance(self.target.xy()) / length;
        let straight = 1.0 - (spare / (1.0 - PAST_FEET)).clamp(0.0, 1.0);
        let wave = (8.0 * (1.0 - straight.sqrt())).sqrt() * self.side * self.winding;

        let mut tail = [self.root; TAIL_JOINTS];
        for (i, link) in links.iter().enumerate() {
            let along = (i as f32 + 0.5) / links.len() as f32;
            let swung = (self.swung)(along);
            let mix = |from: f32, to: f32| from + (to - from) * swung;
            let from = tail[i];
            // Ahead of the mouse, it sinks to the ground, and only the tip may rise.
            let ground = (self.ground)(from.xy());
            let above = (self.target.z - (self.ground)(self.target.xy())).max(0.0);
            let height = from.z - ground - above * (2.0 * along - 1.0).max(0.0);
            let sinking = (0.5 * height / link.length).clamp(-0.8, 0.8).asin();
            let down = mix(link.down, PI - sinking);
            let bow = ((along - PAST_FEET) / (1.0 - PAST_FEET)).max(0.0);
            let aside = mix(link.aside, wave * (bow * TAU).sin());

            let way = Vec2::from_angle(aside).rotate(back);
            let mut flat = way * down.cos() * link.length;
            let mut fall = down.sin() * link.length;
            // Where the ground is in the way, it goes past the mouse on it instead. The
            // ground gives way a little, or the tail would turn aside with a jerk.
            const SOFT: f32 = 0.8;
            let room = (from.z - (self.ground)(from.xy() + flat)).max(0.0);
            let deep = (fall - room).max(0.0);
            if deep > 0.0 {
                let held = fall - deep * deep / (deep + SOFT);
                let aside = (fall * fall - held * held).max(0.0).sqrt() * self.side;
                (flat, fall) = (flat + way.perp() * aside, held);
            }
            tail[i + 1] = from + flat.extend(-fall);
        }
        tail
    }
}
