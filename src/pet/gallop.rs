//! How the mouse runs as fast as it can.
//!
//! It does so with its whole body. The hind feet land together, or almost so, while the
//! back is bent and the pelvis is tucked in. Then the back stretches like a spring
//! and pushes the body off along with the legs. The forefeet catch it, and the back
//! bends again to swing the hind feet ahead, close to where the forefeet were.
//!
//! The numbers are from:
//!
//! - Lemieux et al. 2016 (doi:10.3389/fnins.2016.00042) for the feet of mice.
//! - Schilling and Hackert 2006 (doi:10.1242/jeb.02400) for the back. That is from
//!   other small mammals, among them a rodent. From one stride to the next, the pelvis
//!   turns by 40 to 51 degrees and is almost level when the hind feet leave the ground.
//!   Only the rear of the back bends. It is bent the most just before the hind feet
//!   land, and stretched the most just after they have left the ground.
//! - Walter 2003 (doi:10.1242/jeb.00349) for turning round. A running mouse does not
//!   change how many strides it takes, but its feet are on the ground for longer. It
//!   turns by up to 53 degrees per stride while the back is bent, which is when the
//!   forefeet are about to leave the ground and the hind feet have just landed.
//!   That was in turns by 90 degrees. This mouse has to turn right round and gets to 81.
//!
//! Lengths are in logical pixels at size 1.0.

use super::gait::TRUNK_CM;
use super::spine::Spine;
use super::{Build, smooth, track};
use glam::Vec2;
use std::f32::consts::{PI, TAU};

/// How fast it runs, in lengths of its trunk per second. For a real mouse that is
/// 59 cm/s.
pub(crate) const SPEED: f32 = 10.0;
/// How long a stride is, in lengths of its trunk. For a real mouse that is 11.4 cm; the
/// longest that were measured are 11 to 12 cm. The legs cannot reach much farther.
const STRIDE: f32 = 11.4 / TRUNK_CM;
/// Mice take 8.5 +- 1.1 in a gallop, but on a screen, that looks hectic. This is a gallop
/// in slow motion.
pub(crate) const STRIDES_PER_SECOND: f32 = SPEED / STRIDE;
/// The share of a stride in which a foot is on the ground. That is from 35 % if both
/// feet of a pair land together to 43 % if they do so one after the other.
const GROUNDED: f32 = 0.35;
/// When the first forefoot lands, as a share of a stride. The first hind foot does so
/// when the stride begins.
const FORE: f32 = 0.5;
/// How much later the second of two feet lands.
const LATER: f32 = 0.1;
/// When the back is bent the most.
const BENT: f32 = 0.0;
/// How high it lifts its hind feet and its forefeet. Mice lift theirs by 0.6 cm in a trot
/// and by up to 1.2 cm in a bound, but the hips and shoulders of this one are too low.
const LIFT: f32 = 0.9 / TRUNK_CM;
const FORE_LIFT: f32 = 0.5 / TRUNK_CM;

/// How far the trunk is raised at the pelvis, the loins, the chest and the neck, in
/// radians, when that much of a stride is done. That is 0 for a mouse at rest.
/// `effort` is from 0 to 1.
pub(crate) fn back(done: f32, effort: f32) -> [f32; 4] {
    let bent = bent(done);
    // The pelvis of a mouse at rest is halfway between the two extremes.
    let pelvis = 1.0 + 23.0 * bent;
    // The chest is stiff. It is lowered to make room for the hump behind it, and also
    // when the forelegs carry it.
    let chest = -11.0 * bent - 4.0 * ((done - FORE - GROUNDED / 2.0) * TAU).cos();
    let loins = chest + 0.3 * (pelvis - chest);
    [pelvis, loins, chest, 0.6 * chest].map(|angle| angle.to_radians() * effort)
}

/// How high it is above the ground, compared to a mouse that stands. All feet are in the
/// air twice in a stride: when it is stretched and when it is bent.
pub(crate) fn hop(done: f32, effort: f32) -> f32 {
    /// The middle of the time between the hind feet and the forefeet.
    const STRETCHED: f32 = 0.47;
    effort * (1.4 + 1.0 * ((done - STRETCHED) * 2.0 * TAU).cos())
}

/// From 1, where the back is bent the most, to -1, where it is stretched.
pub(crate) fn bent(done: f32) -> f32 {
    ((done - BENT) * TAU).cos()
}

/// How far a foot has got.
#[derive(Clone, Copy, Debug)]
enum Phase {
    /// How much of the time on the ground is over, from 0 to 1.
    Stands(f32),
    /// The same for the time in the air.
    Swings(f32),
}

fn phase(done: f32, foot: usize) -> Phase {
    let fore = if foot >= 2 { FORE } else { 0.0 };
    let t = (done - fore - LATER * (foot % 2) as f32).rem_euclid(1.0);
    if t < GROUNDED {
        Phase::Stands(t / GROUNDED)
    } else {
        Phase::Swings((t - GROUNDED) / (1.0 - GROUNDED))
    }
}

/// A foot that stays where it is as long as it is on the ground.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Foot {
    /// Where it is, seen from the tip of the nose.
    pub at: Vec2,
    /// How high above the ground.
    pub up: f32,
    /// How far the toes are higher than the heel, in radians.
    pub pitch: f32,
    /// Where it was when it left the ground, ahead of the hip or the shoulder and to
    /// the side.
    from: Vec2,
    swings: bool,
}

/// The left and the right hind foot, then the left and the right forefoot.
pub(crate) type Feet = [Foot; 4];

/// Where the hip or the shoulder of a foot is along the trunk, how far ahead of there
/// the foot is when it stands below the mouse, and how far to the side.
fn socket(build: &Build, foot: usize) -> (f32, Vec2) {
    let side = if foot.is_multiple_of(2) { 1.0 } else { -1.0 };
    let apart = side * build.girth * (1.0 + 0.55 * build.fat);
    if foot < 2 {
        let hips = super::HIPS * build.trunk;
        (hips, Vec2::new(0.5 * build.girth, 6.7 * apart))
    } else {
        (2.6 * build.girth, Vec2::new(0.4 * build.girth, 4.8 * apart))
    }
}

/// The feet of a mouse that stands.
pub(crate) fn rest(build: &Build, spine: &Spine) -> Feet {
    std::array::from_fn(|i| {
        let (back, below) = socket(build, i);
        let ahead = if i < 2 { 4.2 } else { 4.0 } * build.girth;
        let at = spine.point(back - ahead, below.y);
        Foot {
            at,
            ..Foot::default()
        }
    })
}

/// Moves the feet on. The nose has got as far as `travelled` over the ground, and the
/// body moves at `speed`, the shoulders to where `way` points.
pub(crate) fn step(
    feet: &mut Feet,
    build: &Build,
    spine: &Spine,
    done: f32,
    travelled: Vec2,
    speed: f32,
    way: Vec2,
) {
    for (i, foot) in feet.iter_mut().enumerate() {
        let (back, below) = socket(build, i);
        let (at, forward) = spine.at(back);
        let seen = |place: Vec2| {
            let off = place - at;
            Vec2::new(forward.dot(off), forward.perp().dot(off))
        };
        let place = |seen: Vec2| at + forward * seen.x + forward.perp() * seen.y;
        // A leg is only so long.
        let within_reach = |seen: Vec2| below + (seen - below).clamp_length_max(13.0 * build.girth);
        foot.at -= travelled;
        let hind = i < 2;
        // The body passes over the middle of where the foot stands.
        let reach = speed * GROUNDED / STRIDES_PER_SECOND;
        let ahead = if hind {
            Vec2::X
        } else {
            Vec2::new(forward.dot(way), forward.perp().dot(way))
        };
        match phase(done, i) {
            Phase::Stands(t) => {
                if foot.swings {
                    // It has landed since the last frame, and stood still from then on.
                    foot.at = place(below + ahead * reach * (0.5 - t));
                }
                foot.swings = false;
                foot.up = 0.0;
                foot.pitch = standing(t, hind);
                foot.at = place(within_reach(seen(foot.at)));
            },
            Phase::Swings(t) => {
                if !foot.swings {
                    foot.swings = true;
                    foot.from = within_reach(seen(foot.at));
                }
                let to = below + ahead * reach / 2.0;
                // At both ends it moves along with the ground.
                let along = -ahead * reach * (1.0 - GROUNDED) / GROUNDED;
                foot.at =
                    place(foot.from.lerp(to, smooth(t)) + along * t * (1.0 - t) * (1.0 - 2.0 * t));
                let lift = if hind { LIFT } else { FORE_LIFT };
                foot.up = lift * build.trunk * (t * (1.6 - 0.6 * t) * PI).sin().max(0.0);
                foot.pitch = swinging(t, hind);
            },
        }
    }
}

/// How a foot rolls off the ground, first the heel and then the toes.
fn standing(t: f32, hind: bool) -> f32 {
    let keys = if hind {
        [(0.0, [0.0]), (0.45, [-12.0]), (1.0, [-75.0])]
    } else {
        [(0.0, [-8.0]), (0.45, [-20.0]), (1.0, [-75.0])]
    };
    track(t, &keys)[0].to_radians()
}

/// It trails behind with the sole up before it swings ahead.
fn swinging(t: f32, hind: bool) -> f32 {
    let keys = if hind {
        [
            (0.0, [-75.0]),
            (0.2, [-85.0]),
            (0.5, [-45.0]),
            (0.85, [6.0]),
            (1.0, [0.0]),
        ]
    } else {
        [
            (0.0, [-75.0]),
            (0.25, [-115.0]),
            (0.6, [-60.0]),
            (0.88, [2.0]),
            (1.0, [-8.0]),
        ]
    };
    track(t, &keys)[0].to_radians()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stride() -> impl Iterator<Item = f32> {
        (0..200).map(|i| i as f32 / 200.0)
    }

    #[test]
    fn its_back_bends_as_far_as_that_of_a_running_mammal() {
        let pelvis = |done: f32| back(done, 1.0)[0].to_degrees();
        let (least, most) = stride().map(pelvis).fold(
            (f32::INFINITY, f32::NEG_INFINITY),
            |(least, most), angle| (least.min(angle), most.max(angle)),
        );
        assert!((40.0..51.0).contains(&(most - least)), "{least} to {most}");
        // Bent when the hind feet land, stretched after they have pushed off.
        assert!(pelvis(0.0) > most - 1.0);
        assert!(pelvis(GROUNDED + LATER) < least + 2.0);
    }

    #[test]
    fn all_its_feet_are_off_the_ground_when_it_is_bent_and_when_it_is_stretched() {
        let floats = |done: f32| (0..4).all(|i| matches!(phase(done, i), Phase::Swings(_)));
        let begins = |done: &f32| floats(*done) && !floats(done - 0.005);
        let leaps: Vec<_> = stride().filter(begins).collect();
        let [stretched, curled] = leaps[..] else {
            panic!("{leaps:?}");
        };
        assert!(bent(stretched) < -0.9, "{stretched}");
        assert!(bent(curled) > 0.9, "{curled}");
    }
}
