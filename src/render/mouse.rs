//! The animal itself.
//!
//! It is built from the inside out: a spine from the skull to the root of the
//! tail, limbs with the joints of a real mouse, and flesh around them.
//! The trunk is as long as that of a grown mouse, whose head is about a third of
//! the length without the tail.
//! Lengths are in logical pixels at size 1.0.

use super::bones::{Back, Swing, Tail, lying, reach};
use super::canvas::{Canvas, disc, finish};
use super::sculpt::{Ball, Corner, Flesh, Rgb, Sculpt, Tint, mix};
use super::{CHEESE, CHEESE_EDGE, Coat, EYE, Facing, INK, fade, rgb};
use crate::camera::{TO_VIEWER, project, seen_at};
use crate::pet::pratfall::{self, LANDED, Posture, SEATED, tail_swing};
use crate::pet::{
    Build, HIPS, POKE, POKED, Pet, Pose, Spine, TAIL_JOINTS, gallop, rear, smooth, wash,
};
use glam::{Vec2, Vec3, Vec3Swizzles};
use std::f32::consts::PI;
use tiny_skia::{Color, PathBuilder};

/// How long the head is in the description of its parts below. That of the trunk
/// and the legs is for a [`girth`](Build::girth) of 1.0.
const HEAD_LENGTH: f32 = 14.0;

/// Where the spine lies and how thick the trunk is around it: the distance
/// from the skull as a share of the body, the height and the radius. The back
/// is arched, highest above the loins, and the chest is narrower than the hips.
const TRUNK: [(f32, f32, f32); 7] = [
    (0.0, 6.6, 5.0),
    (0.16, 6.4, 5.4),
    (0.36, 7.0, 6.1),
    (0.58, 7.7, 6.9),
    (0.78, 7.2, 6.6),
    (0.93, 5.2, 4.5),
    (1.0, 3.6, 2.0),
];

/// How high the hip joints are.
const HIP_HEIGHT: f32 = 6.6;

/// How long the bones of a foreleg and of a hind leg are: from the shoulder to the
/// elbow, the wrist and the palm, and from the hip to the knee, the heel and the sole.
pub const FORELEG: [f32; 3] = [2.47, 3.18, 1.75];
pub const HIND_LEG: [f32; 3] = [4.77, 5.23, 4.9];

/// Where the skull sits on the spine.
const NECK_HEIGHT: f32 = 7.6;
/// The tip of the nose as seen from there: ahead, to the side and up.
const NOSE: Vec3 = Vec3::new(HEAD_LENGTH, 0.0, -1.1);
/// The skull from the neck to the muzzle, with radii. It is a blunt wedge that
/// is about as deep as it is wide, and the forehead does not bulge.
const SKULL: [(Vec3, f32); 5] = [
    (Vec3::new(0.0, 0.0, -0.2), 4.7),
    (Vec3::new(4.1, 0.0, 0.7), 4.9),
    (Vec3::new(7.9, 0.0, -0.3), 3.9),
    (Vec3::new(10.7, 0.0, -1.2), 2.7),
    (Vec3::new(12.0, 0.0, -2.0), 1.8),
];
/// The jaw, from its angle to the pad that the whiskers grow from. The same on
/// both sides, as is all that follows.
const JAW: [(Vec3, f32); 2] = [
    (Vec3::new(4.6, 2.0, -1.8), 3.3),
    (Vec3::new(11.0, 1.2, -2.5), 1.75),
];
/// The cheese that it carries, as seen from above: ahead and to the side.
const CARRIED: [(f32, f32); 4] = [(8.8, -5.9), (8.8, 5.6), (14.0, 4.2), (14.0, -2.6)];
const EYE_AT: Vec3 = Vec3::new(8.3, 3.2, 1.2);
const EYE_RADIUS: f32 = 1.7;
const EAR_ROOT: Vec3 = Vec3::new(2.8, 3.8, 4.1);
/// Found by comparing the mouse to photographs taken from the same angle, without
/// counting the outline.
const EAR_LENGTH: f32 = 5.2;
/// Of its skin when laid flat.
const EAR_HALF_WIDTH: f32 = 2.95;

/// How far a shadow is from what casts it for every pixel of height: to the lower
/// right on the screen, as the light comes from the upper left.
const SLANT: Vec2 = Vec2::new(0.4, 0.28);

/// What melts into what.
const FUR: u8 = 0;
const SKIN: u8 = 1;
const EAR: u8 = 2;
const EYEBALL: u8 = 3;
const FOOD: u8 = 4;

/// How the head moves when the mouse pokes at something with its nose. All of it
/// is zero before and after.
#[derive(Clone, Copy)]
struct Poke {
    /// How far the nose is ahead of the hot spot, and how far above it.
    ahead: f32,
    up: f32,
    /// How far the head is raised around the nose, in radians.
    nod: f32,
}

impl Poke {
    /// `before` is how much of another poke was over when this one began.
    fn at(progress: f32, before: f32) -> Self {
        const REST: Poke = poke(0.0, 0.0, 0.0);
        /// It draws back to gather momentum ...
        const BACK: Poke = poke(-10.0, 2.0, 0.3);
        /// ... and thrusts its nose at the hot spot.
        const HIT: Poke = poke(1.5, -0.5, -0.45);
        let (from, to, t) = match progress {
            t @ ..0.2 if before < 1.0 => (Self::at(before, 1.0), BACK, smooth(t / 0.2)),
            t @ ..0.2 => (REST, BACK, smooth(t / 0.2)),
            // It gets faster and faster until it hits.
            t @ ..POKED => (BACK, HIT, ((t - 0.2) / (POKED - 0.2)).powi(2)),
            t @ ..0.5 => (HIT, HIT, t),
            t => (HIT, REST, smooth(((t - 0.5) / 0.5).min(1.0))),
        };
        from.lerp(to, t)
    }

    fn lerp(self, to: Self, t: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * t;
        poke(
            mix(self.ahead, to.ahead),
            mix(self.up, to.up),
            mix(self.nod, to.nod),
        )
    }
}

const fn poke(ahead: f32, up: f32, nod: f32) -> Poke {
    Poke { ahead, up, nod }
}

/// The height and the thickness of a part of the [`TRUNK`].
fn flesh_out(build: &Build, (along, up, r): (f32, f32, f32)) -> (f32, f32) {
    // Fat gathers around the belly and the hips. It rounds the back and lets the
    // belly sag.
    let fat = r * build.fat * (along.powf(1.3) * PI).sin().max(0.0).powf(0.8);
    ((up + 0.6 * fat) * build.girth, (r + fat) * build.girth)
}

/// The back of a mouse that holds itself like that.
/// Running, it is as far as it will be when `later` strides more are done.
fn bend(build: &Build, posture: &Posture, pose: &Pose, later: f32) -> Back<{ TRUNK.len() }> {
    // The backbone, which keeps its length, is above the middle of the trunk.
    let rest = TRUNK.map(|part| {
        let (up, r) = flesh_out(build, part);
        Vec2::new(-part.0 * build.trunk, up + 0.4 * r)
    });
    let bent = |[pelvis, loins, chest, neck]: [f32; 4]| {
        Back::new(
            rest,
            [
                neck,
                neck.midpoint(chest),
                chest,
                loins,
                pelvis,
                pelvis,
                pelvis,
            ],
        )
    };
    let hip = Vec2::new(-HIPS * build.trunk, HIP_HEIGHT * build.girth);
    // Running, the neck stays where it is and the hips move.
    let runs = pose.gallop * (1.0 - posture.posed);
    let run = gallop::back(pose.gait.done + later, pose.effort).map(|angle| angle * runs);
    let moved = bent(run).place(hip) - hip;
    let mut back = bent(std::array::from_fn(|i| posture.back[i] + run[i]));
    let from = back.place(hip);
    // How high the hips have to be for nothing to be below the ground.
    let sitting = from.y - seat(build, &back).y;
    let height = hip.y + (sitting - hip.y) * posture.seated + posture.lift * build.girth;
    let height = height + (sitting - height).max(0.0) * posture.clear;
    back.shift(Vec2::new(hip.x + posture.shift * build.girth, height) + moved - from);
    back
}

/// The point of its bottom that touches the ground when it sits down, or the lowest one
/// before that.
fn seat(build: &Build, back: &Back<{ TRUNK.len() }>) -> Vec2 {
    /// Its bottom is soft and gives way when it sits on it.
    const FIRM: f32 = 0.88;
    (TRUNK[3..].iter())
        .map(|part| {
            let (up, r) = flesh_out(build, *part);
            back.place(Vec2::new(-part.0 * build.trunk, up)) - Vec2::Y * FIRM * r
        })
        .min_by(|a, b| a.y.total_cmp(&b.y))
        .expect("the trunk has parts")
}

pub struct Model {
    /// The hot spot: the tip of the nose, except while it pokes at something or turns
    /// round.
    pub nose: Vec3,
    build: Build,
    /// The size of the head compared to its description.
    head_scale: f32,
    head: Facing,
    spine: Spine,
    tail: Tail,
    /// How much the trunk is flattened by lying down.
    squat: f32,
    /// How far the head is raised, in radians.
    pitch: f32,
    /// Biting makes the head swell. It must not move the nose, though.
    swell: f32,
    /// How its nose twitches, from -1 to 1.
    sniff: f32,
    poke: Poke,
    /// How far a poke has moved the neck.
    lean: Vec3,
    /// How it holds itself when it falls on its bottom.
    posture: Posture,
    back: Back<{ TRUNK.len() }>,
    /// How far that moves the neck.
    raised: Vec3,
    /// How far the body is from its place, and the place of the feet from there.
    gone: Vec2,
    feet_gone: Vec2,
    /// How far the ground is below its usual place. Raising the mouse would move the
    /// nose off the cursor.
    hop: f32,
}

/// How the toes of a foot are held: which way they point and which way the back of the
/// foot looks, and how far it is off the ground, from 0 to 1.
pub struct Toes {
    ahead: Vec3,
    back: Vec3,
    pub lifted: f32,
}

/// The colours of the coat as the sculpture needs them.
struct Palette {
    fur: Rgb,
    belly: Rgb,
    skin: Rgb,
    flesh: Rgb,
    outline: Rgb,
}

impl Palette {
    fn new(coat: &Coat) -> Self {
        let skin = plain(coat.skin);
        Self {
            fur: plain(coat.fur),
            belly: plain(coat.belly),
            skin,
            flesh: mix(skin, Vec3::new(0.85, 0.36, 0.42), 0.35),
            outline: plain(coat.outline),
        }
    }

    fn fur_flesh(&self, blend: f32) -> Flesh {
        Flesh {
            id: FUR,
            blend,
            contour: Some(self.outline),
        }
    }

    fn skin_flesh(&self) -> Flesh {
        Flesh {
            id: SKIN,
            blend: 0.0,
            contour: Some(mix(self.outline, self.flesh, 0.25)),
        }
    }
}

fn plain(color: Color) -> Rgb {
    Vec3::new(color.red(), color.green(), color.blue())
}

/// The joints of a leg of a mouse that runs with its whole body, and where its toes
/// point. The leg starts `from` the hip or the shoulder, which face that way, and its
/// foot is `up` when it stands. `bend` is where the knee or the elbow points when the
/// foot is close to the hip or the shoulder: ahead and up. The ankle stays below and
/// `aside` of there, however the body turns above the foot.
fn running_leg(
    from: Vec3,
    foot: &gallop::Foot,
    up: f32,
    facing: Facing,
    [upper, lower, last]: [f32; 3],
    bend: Vec2,
    aside: f32,
) -> ([Vec3; 4], Vec3) {
    let (side, level) = (aside.signum(), foot.pitch.cos());
    let toes = (facing.direction(level, 0.15 * side * level)).extend(foot.pitch.sin());
    let toes = toes.normalize();
    let ankle = foot.at.extend(up + foot.up) - toes * last;
    let out = facing.seen((ankle - from).xy()).y * side;
    // The greater of the two, with a soft transition.
    let past = (-2.0 * (out - aside.abs()).abs()).exp().ln_1p() / 2.0;
    let out = out.max(aside.abs()) + past - out;
    let ankle = ankle + facing.direction(0.0, out * side).extend(0.0);
    let ankle = ankle.with_z(ankle.z.min(from.z - 1.0));
    let way = ankle - from;
    // Farther away, it points at right angles to the way from there to the foot, and
    // not to the side.
    let along = facing.seen(way.xy()).x;
    let across = Vec2::new(-way.z, along) * bend.x.signum();
    let towards = across + bend * (-across.length_squared() / 4.0).exp();
    let towards = facing.direction(towards.x, 0.0).extend(towards.y);
    let [middle, ankle] = reach(from, ankle, (upper, lower), towards);
    ([from, middle, ankle, ankle + toes * last], toes)
}

fn ball(at: Vec3, r: f32, color: Rgb) -> Ball {
    Ball { at, r, color }
}

impl Model {
    pub fn new(pet: &Pet, pose: &Pose) -> Self {
        let size = pet.settings().size;
        let place = |p: Vec2| (p - pet.nose) / size;
        let build = *pet.build();
        let forward = (pet.nose - pet.neck).normalize_or(Vec2::NEG_Y);
        let head = Facing {
            at: Vec2::ZERO,
            forward,
        };
        // How far it looks up the screen.
        let away = (-head.forward.y).max(0.0);
        let fall = pratfall::posture(pose.pratfall);
        let stands = rear::posture(fall, pose.stand, pose.stood_for);
        let posture = wash::posture(stands, pose.groom, pose.groomed_for);
        let mut model = Self {
            nose: Vec3::ZERO,
            build,
            head_scale: build.head / HEAD_LENGTH,
            head,
            spine: pet.spine(),
            tail: [Vec3::ZERO; TAIL_JOINTS],
            poke: poke(0.0, 0.0, 0.0),
            lean: Vec3::ZERO,
            back: bend(&build, &posture, pose, 0.0),
            posture: pratfall::posture(0.0),
            raised: Vec3::ZERO,
            gone: Vec2::ZERO,
            feet_gone: Vec2::ZERO,
            hop: gallop::hop(pose.gait.done, pose.effort) * pose.gallop * (1.0 - posture.posed),
            squat: 1.0 - 0.14 * pose.curl,
            // It looks straight ahead, but when it runs away, it raises its head
            // just enough to keep the nose in sight.
            pitch: 0.14 * (1.0 - pose.curl * (1.0 - away)) + 0.25 * away,
            swell: 1.0 + 0.1 * pose.chomp + 0.06 * pose.jolt,
            sniff: rear::sniff(pose.stand, pose.stood_for),
        };
        model.nose = model.on_head(NOSE) - pose.aside.extend(0.0);
        model.posture = posture;
        // Its head turns around the neck.
        let length = NOSE.x * model.head_scale;
        let look =
            rear::look(pose.stand, pose.stood_for) + wash::look(pose.groom, pose.groomed_for);
        let turned = Vec2::from_angle(look).rotate(forward);
        model.head = Facing {
            at: (turned - forward) * length,
            forward: turned,
        };
        let neck = model.on_head(Vec3::ZERO);
        model.poke = Poke::at(pose.poke, pose.poke_before);
        // Lowering the head would hide the nose behind it then.
        if model.poke.nod < 0.0 {
            model.poke.nod *= 1.0 - away;
        }
        model.pitch += model.poke.nod;
        model.lean = model.on_head(Vec3::ZERO) - neck;

        let up = NECK_HEIGHT * build.girth;
        model.raised = model.at(build.head, 0.0, up) - model.stand(build.head, 0.0, up);
        model.tail = model.swing_tail(pose, pet.tail.map(place));
        if posture.gone != 0.0 || posture.feet_gone != 0.0 {
            let way = model.way_to_seat(pose);
            model.gone = way * posture.gone;
            model.feet_gone = way * (posture.feet_gone - posture.gone);
            for joint in &mut model.tail {
                *joint += model.gone.extend(0.0);
            }
        }
        model
    }

    /// How far it has to go to sit down where the user sees the hot spot.
    fn way_to_seat(&self, pose: &Pose) -> Vec2 {
        let back = bend(&self.build, &pratfall::posture(SEATED), pose, 0.0);
        let seat = seat(&self.build, &back);
        let seat = self.stand(self.build.head - seat.x, 0.0, 0.0);
        (seen_at(self.nose, 0.0) - seat).xy()
    }

    /// The joints of the tail, which lies on the ground at the given places while
    /// nothing else moves it.
    fn swing_tail(&self, pose: &Pose, places: [Vec2; TAIL_JOINTS]) -> Tail {
        /// Half of its thickness.
        const LYING: f32 = 0.9;
        let root = |place: &dyn Fn(f32, f32, f32) -> Vec3| {
            place(self.build.head + self.build.trunk + 2.0, 0.0, LYING + 2.5)
        };
        let moved = root(&|behind, side, up| self.at(behind, side, up))
            - root(&|behind, side, up| self.stand(behind, side, up));
        let near = |i: usize, links: f32| (1.0 - i as f32 / links).max(0.0).powi(2);
        let rest: Tail = std::array::from_fn(|i| {
            // A tail is never quite straight, but it keeps its shape.
            let along = places[i.max(1)] - places[i.max(1) - 1];
            let bow = 1.5 * (i as f32 / TAIL_JOINTS as f32 * 1.6 * PI).sin();
            let lying = places[i] + along.normalize_or_zero().perp() * bow;
            lying.extend(LYING + 2.5 * near(i, 4.0))
        });
        // Thrown up and down by the rump, it waves behind a mouse that runs.
        let waving = || {
            let root = Vec2::new(-self.build.trunk - 2.0, LYING + 2.5);
            let ahead = self.facing(1.0).forward;
            // It keeps its length, so all of it goes along with the rump at once.
            let now = bend(&self.build, &pratfall::posture(1.0), pose, 0.0);
            let pulled = now.place(root).x - root.x;
            std::array::from_fn(|i| {
                let along = i as f32 / (TAIL_JOINTS - 1) as f32;
                let back = bend(&self.build, &pratfall::posture(1.0), pose, -0.45 * along);
                let moved = (back.place(root).y - root.y) * (1.0 - 0.6 * along);
                let held = 3.0 * pose.gallop * (along * PI).sin();
                let at = rest[i] + (ahead * pulled).extend(moved + held);
                at.with_z(at.z.max(LYING) - self.hop)
            })
        };
        if pose.pratfall >= 1.0 && pose.stand + pose.groom == 0.0 {
            return if pose.gallop > 0.0 { waving() } else { rest };
        }
        let swung = |along: f32| tail_swing(pose.pratfall, along);
        let swing = Swing {
            root: rest[0] + moved,
            // Where the nose is when the mouse stands there.
            target: self.nose.xy(),
            side: pose.tail_side,
            winding: self.posture.seated,
            swung: &swung,
            ground: LYING,
        };
        // The higher its root, the more of it hangs in the air.
        let hanging = (4.0 + 0.4 * moved.z).clamp(4.0, 10.0);
        let hung = |i: usize| moved.z * near(i, hanging);
        let mut tail = swing.tail(&lying(&rest, swing.back(), hung));
        if pose.gallop > 0.0 && self.posture.posed < 1.0 {
            for (joint, waving) in tail.iter_mut().zip::<Tail>(waving()) {
                *joint = waving.lerp(*joint, self.posture.posed);
            }
        }
        tail
    }

    /// A point of the body, `behind` the tip of the nose along the spine.
    fn at(&self, behind: f32, side: f32, up: f32) -> Vec3 {
        let at = self.back.place(Vec2::new(self.build.head - behind, up));
        self.stand(self.build.head - at.x, side, at.y)
    }

    /// The same for something that does not move along with the back.
    fn stand(&self, behind: f32, side: f32, up: f32) -> Vec3 {
        self.spine
            .point(behind - self.build.head, side)
            .extend(up * self.squat)
            + self.gone.extend(0.0)
    }

    /// Where the trunk is `along` the way from the neck to the rump, and where it points.
    fn facing(&self, along: f32) -> Facing {
        let (at, forward) = self.spine.at(along * self.build.trunk);
        Facing { at, forward }
    }

    /// How far a poke moves the trunk, from 0 at the neck to 1 at the root of the
    /// tail. The feet stay where they are.
    fn leaning(&self, along: f32) -> Vec3 {
        let ahead = 1.0 - 0.65 * along;
        self.lean * Vec3::new(ahead, ahead, (1.0 - along).powi(2))
    }

    /// A point given as seen from where the skull sits on the spine: ahead, to
    /// the side and up.
    fn on_head(&self, point: Vec3) -> Vec3 {
        let point = (NOSE + (point - NOSE) * self.swell) * self.head_scale;
        let turn = Vec2::from_angle(self.pitch);
        let nod = |p: Vec3| turn.rotate(Vec2::new(p.x, p.z));
        let (point, side, nose) = (nod(point), point.y, nod(NOSE * self.head_scale));
        let neck = nod((NOSE - NOSE * self.swell) * self.head_scale);
        // The neck carries the head, but a poke turns it around the nose.
        let rest = Vec2::from_angle(self.pitch - self.poke.nod)
            .rotate(Vec2::new(NOSE.x, NOSE.z) * self.head_scale);
        let up = NECK_HEIGHT * self.build.girth + rest.y - nose.y + self.poke.up;
        // Sitting, it turns around the neck instead.
        let point = Vec2::from_angle(self.posture.head).rotate(point - neck) + neck;
        let ahead = point.x - nose.x + self.poke.ahead;
        let place = self.head.point(ahead, side, up + point.y);
        place + self.raised + self.gone.extend(0.0)
    }

    /// How high the lowest part of its trunk is above the ground.
    #[cfg(test)]
    pub fn bottom(&self) -> f32 {
        let low = TRUNK.map(|part| {
            let (up, r) = flesh_out(&self.build, part);
            self.at(self.build.head + part.0 * self.build.trunk, 0.0, up)
                .z
                - r
        });
        low.into_iter().fold(f32::MAX, f32::min)
    }

    /// Where it touches the ground when it sits.
    #[cfg(test)]
    pub fn seat(&self) -> Vec3 {
        let seat = seat(&self.build, &self.back);
        self.stand(self.build.head - seat.x, 0.0, 0.0)
    }

    #[cfg(test)]
    pub fn tail(&self) -> &Tail {
        &self.tail
    }

    /// Points all over the body, as seen from the hot spot.
    #[cfg(test)]
    pub fn landmarks(&self, pose: &Pose) -> Vec<(&'static str, Vec3)> {
        let mut marks = vec![
            ("nose", self.on_head(NOSE)),
            ("forehead", self.on_head(Vec3::new(4.0, 0.0, 5.0))),
            ("ear", self.on_head(EAR_ROOT)),
        ];
        for behind in [0.1, 0.5, 0.9] {
            let at = self.build.head + behind * self.build.trunk;
            marks.push(("back", self.at(at, 0.0, 12.0) + self.leaning(behind)));
        }
        for side in [-1.0, 1.0] {
            let (foreleg, _) = self.front_leg_at(pose, side);
            marks.extend(foreleg.map(|at| ("foreleg", at)));
            let (hind_leg, _) = self.hind_leg_at(pose, side);
            marks.extend(hind_leg.map(|at| ("hind leg", at)));
        }
        marks.extend(self.tail.map(|at| ("tail", at)));
        for (ahead, side) in CARRIED {
            let corner = Vec3::new(ahead, side, -7.2);
            marks.push(("cheese", self.on_cheese(corner, pose.bite)));
        }
        for (_, at) in &mut marks {
            *at -= self.nose;
        }
        marks
    }

    /// The same for a direction.
    fn head_direction(&self, direction: Vec3) -> Vec3 {
        let turn = Vec2::from_angle(self.pitch + self.posture.head);
        let turned = turn.rotate(Vec2::new(direction.x, direction.z));
        self.head.direction(turned.x, direction.y).extend(turned.y)
    }

    pub fn draw(&self, canvas: &mut Canvas, coat: &Coat, pose: &Pose) {
        let palette = Palette::new(coat);
        let mut sculpt = Sculpt::default();
        self.trunk(&mut sculpt, &palette, pose);
        self.face(&mut sculpt, &palette, pose);
        self.draw_tail(&mut sculpt, &palette);
        for side in [-1.0, 1.0] {
            self.ear(&mut sculpt, &palette, pose, side);
            self.front_leg(&mut sculpt, &palette, pose, side);
            self.hind_leg(&mut sculpt, &palette, pose, side);
        }
        if pose.bite > 0.0 {
            self.cheese(&mut sculpt, pose.bite);
        }

        self.shadow(canvas, &sculpt, pose);
        self.hit(canvas, pose);
        self.whiskers(canvas, coat, pose, false);
        canvas.sculpt(&sculpt);

        self.whiskers(canvas, coat, pose, true);
        if pose.squeaking {
            self.squeak(canvas, pose);
        }
        if pose.startle > 0.0 {
            self.startle(canvas, pose);
        }
    }

    fn shadow(&self, canvas: &mut Canvas, sculpt: &Sculpt, pose: &Pose) {
        // Jumping would move the nose off the cursor, so the ground drops.
        let ground = -9.0 * (pose.startle * PI).sin().max(0.0) - self.hop;
        // Ears are drawn closer to the viewer than they are, which would show.
        let casts = |id: u8| [FUR, SKIN, FOOD].contains(&id);
        for (grow, strength) in [(1.6, 0.11), (0.7, 0.15), (-0.2, 0.19)] {
            if let Some(shadow) = sculpt.shadow(casts, SLANT, ground, grow) {
                canvas.fill(&shadow, fade(Color::BLACK, strength));
            }
        }
    }

    fn trunk(&self, sculpt: &mut Sculpt, palette: &Palette, pose: &Pose) {
        let breath = 0.025 * (pose.clock * 2.4).sin() * (1.0 + pose.curl);
        // The back is bent when the mouse draws back.
        let bounce = pose.gait.arch() * (1.0 - pose.gallop) - 0.25 * self.poke.ahead;
        let spine = TRUNK.map(|part| {
            let along = part.0;
            // Neither the neck nor the root of the tail moves by itself.
            let free = (along * PI).sin();
            let (up, r) = flesh_out(&self.build, part);
            let at = self.at(
                self.build.head + along * self.build.trunk,
                0.0,
                up + bounce * free,
            ) + self.leaning(along);
            ball(at, r * (1.0 + breath * free), palette.fur)
        });
        sculpt.smooth_limb(&spine, palette.fur_flesh(2.0));
        let below = |along: f32| {
            let at = self.at(self.build.head + along * self.build.trunk, 0.0, 0.5);
            ball(at, 4.0 * self.build.girth, palette.belly)
        };
        sculpt.tint(Tint {
            from: below(0.0),
            to: below(0.8),
            soft: 1.6,
            strength: 0.9,
            on: FUR,
        });
    }

    fn face(&self, sculpt: &mut Sculpt, palette: &Palette, pose: &Pose) {
        let part = |(at, r): (Vec3, f32), color| {
            ball(self.on_head(at), r * self.swell * self.head_scale, color)
        };
        // Its muzzle twitches, and its nose even more so.
        let twitch = |ahead: f32| Vec3::Z * 0.7 * self.sniff * smooth((ahead - 8.0) / 5.0);
        let skull = SKULL.map(|(at, r)| part((at + twitch(at.x), r), palette.fur));
        sculpt.smooth_limb(&skull, palette.fur_flesh(1.5));
        let mirror = |p: Vec3, side: f32| Vec3::new(p.x, p.y * side, p.z);
        let chubby = 1.0 + 0.3 * self.build.fat;
        for side in [-1.0, 1.0] {
            let jaw =
                JAW.map(|(at, r)| part((mirror(at, side) + twitch(at.x), r * chubby), palette.fur));
            sculpt.limb(&jaw, palette.fur_flesh(1.5));
            let pad = part((mirror(JAW[1].0, side), JAW[1].1 + 0.9), palette.belly);
            sculpt.tint(Tint {
                from: pad,
                to: pad,
                soft: 0.8,
                strength: 0.8,
                on: FUR,
            });
            self.eye(sculpt, palette, pose, mirror(EYE_AT, side));
            let blush = part((Vec3::new(8.2, 3.9 * side, -1.6), 0.9), palette.flesh);
            sculpt.tint(Tint {
                from: blush,
                to: blush,
                soft: 1.3,
                strength: 0.5,
                on: FUR,
            });
            // From below the nose down and up again to the cheek.
            let lip = [
                (13.2, 0.0, -2.9),
                (12.4, 0.3, -3.9),
                (11.4, 1.7, -4.2),
                (10.2, 2.6, -3.7),
            ];
            let lip = lip.map(|(x, y, z)| part((Vec3::new(x, y * side, z), 0.2), palette.outline));
            for pair in lip.windows(2) {
                sculpt.tint(Tint {
                    from: pair[0],
                    to: pair[1],
                    soft: 0.25,
                    strength: 0.55,
                    on: FUR,
                });
            }
        }
        let at = NOSE - Vec3::X * 1.0 + 1.5 * twitch(NOSE.x);
        let nose = part((at, 1.3 + 0.12 * self.sniff), palette.flesh);
        let bare = Flesh {
            contour: None,
            ..palette.skin_flesh()
        };
        sculpt.limb(&[nose], bare);
    }

    fn eye(&self, sculpt: &mut Sculpt, palette: &Palette, pose: &Pose, at: Vec3) {
        let bare = Flesh {
            id: EYEBALL,
            blend: 0.0,
            contour: None,
        };
        let center = self.on_head(at);
        let r = EYE_RADIUS * self.head_scale * (1.0 + 0.25 * pose.jolt);
        let socket = ball(center, r + 0.3, palette.outline);
        if pose.eyes_shut {
            let outward = self.head_direction(Vec3::new(0.0, at.y.signum(), 0.35).normalize());
            let along = self.head_direction(Vec3::X);
            let up = self.head_direction(Vec3::Z);
            let lid = [-1.0, -0.5, 0.0, 0.5, 1.0].map(|x: f32| {
                let down = 0.55 * (1.0 - x * x);
                let at = center + (along * x * 1.35 - up * down) * r + outward * r * 0.85;
                ball(at, 0.36, palette.outline)
            });
            sculpt.limb(&lid, bare);
            return;
        }
        sculpt.tint(Tint {
            from: socket,
            to: socket,
            soft: 0.25,
            strength: 0.7,
            on: FUR,
        });
        sculpt.limb(&[ball(center, r, plain(EYE))], bare);
        // The light is reflected towards the viewer.
        let shine = (TO_VIEWER + Vec3::new(-0.45, -0.35, 0.45)).normalize();
        sculpt.limb(
            &[ball(center + shine * r * 0.72, r * 0.42, Vec3::ONE)],
            bare,
        );
    }

    /// An ear is a skin that is rolled up into a tube where it grows out of the
    /// head, and opens into a round shell further up.
    fn ear(&self, sculpt: &mut Sculpt, palette: &Palette, pose: &Pose, side: f32) {
        const ROWS: usize = 11;
        const COLUMNS: usize = 15;
        /// From where on the end of the skin is round.
        const ROUND: f32 = 0.42;

        let twitch = 0.12 * (pose.clock * 1.3 + side).sin().powi(9);
        // Ears fold back when running fast and when asleep.
        let fold = pose.ears_back.max(0.5 * pose.curl) - 0.3 * pose.jolt + twitch;
        let fold = fold + wash::fold(pose.groom, pose.groomed_for);
        // When its back is turned, it lays them along its neck. Otherwise the
        // viewer would look right down the nearer one, as into an open mouth.
        let away = (-2.0 * self.head.forward.y).clamp(0.0, 1.0);
        let fold = fold + 0.35 * away * (1.0 - fold).clamp(0.0, 1.0);
        let up = Vec3::new(
            -0.3 - 0.2 * away - 0.7 * fold,
            side * (0.72 + 0.1 * away),
            0.72 - 0.2 * away - 0.35 * fold,
        );
        let up = self.head_direction(up.normalize());
        // The hollow looks ahead and to the side.
        let open = Vec3::new(0.7 - 0.1 * away, side * 0.7, 0.1 + 0.2 * away);
        let open = self.head_direction(open);
        let open = (open - up * open.dot(up)).normalize();
        // Cheat like a cartoon: the ear turns past the angles from which it
        // would be seen edge-on.
        let seen = open.dot(TO_VIEWER);
        let shown = seen + 0.15 * (1.0 - seen.abs()) * seen / (seen * seen + 0.004).sqrt();
        let aside = (open - TO_VIEWER * seen).normalize_or(Vec3::X);
        let open = aside * (1.0 - shown * shown).sqrt() + TO_VIEWER * shown;
        let up = (up - open * up.dot(open)).normalize();
        let outward = up.cross(open) * side;
        let root = self.on_head(Vec3::new(
            EAR_ROOT.x,
            (EAR_ROOT.y + 0.7 * away) * side,
            EAR_ROOT.z,
        ));

        // `t` goes from the root to the tip and `v` across the skin, from -1 at
        // the edge towards the top of the head to 1 at the outer one.
        let skin = |t: f32, v: f32| {
            // The skin is a strip with a round end ...
            let round = ((t - ROUND) / (1.0 - ROUND)).max(0.0);
            let width = EAR_HALF_WIDTH * (1.0 - round * round).max(0.0).sqrt();
            // ... that is bent less and less.
            let bend = 0.75 + 1.95 * (1.0 - t).powi(2);
            let r = width / bend;
            let (sin, cos) = (v * bend).sin_cos();
            let back = EAR_HALF_WIDTH / 2.7 + 0.9 * (t * 2.6).sin();
            outward * r * sin + open * (r * (1.0 - cos) - back) + up * EAR_LENGTH * t
        };
        // The body is soft and makes room for an ear on the viewer's side, on
        // the side that it bends to, or folded back over it. As the projection
        // is parallel, moving the ear towards the viewer only changes what is in
        // front of what.
        let sideways = self.head.direction(0.0, side);
        let bent = (-sideways.dot(self.facing(0.5).forward)).max(0.0);
        let over = (4.0 * self.head.forward.y - 2.6).clamp(0.0, 1.0) * fold.clamp(0.0, 1.0);
        let room = 5.0 * (2.0 * sideways.y + away).clamp(over, 1.0).max(2.0 * bent);
        let deep = palette.flesh * Vec3::new(0.92, 0.75, 0.78);
        let corner = |t: f32, v: f32| {
            const D: f32 = 0.01;
            let along = skin(t + D, v) - skin(t - D, v);
            let across = skin(t, v + D) - skin(t, v - D);
            let normal = across.cross(along).normalize_or(open) * side;
            Corner {
                at: root
                    + (skin(t, v) + TO_VIEWER * room * (10.0 * t).clamp(0.0, 1.0))
                        * self.head_scale,
                normal,
                // It is darker down in the hollow.
                front: mix(deep, palette.skin, (t * 1.9 + 0.1).clamp(0.0, 1.0)),
                back: mix(palette.fur, palette.skin, 0.18 * t),
            }
        };
        let flesh = Flesh {
            id: EAR,
            blend: 0.0,
            contour: Some(palette.outline),
        };
        // Evenly spaced along the edge.
        let row = |i: usize| match i as f32 / (ROWS - 1) as f32 * 3.0 - 1.0 {
            // This starts inside the head.
            straight @ ..0.0 => ROUND + 1.3 * ROUND * straight,
            round => ROUND + (1.0 - ROUND) * (0.73 * round).sin(),
        };
        let rows: [[Corner; COLUMNS]; ROWS] = std::array::from_fn(|i| {
            std::array::from_fn(|j| corner(row(i), 2.0 * j as f32 / (COLUMNS - 1) as f32 - 1.0))
        });
        sculpt.curved_sheet(&rows, flesh);
        // The bottom of the tube narrows into the ear canal, where no light gets.
        let dark = palette.flesh * Vec3::new(0.86, 0.6, 0.64);
        let canal = Corner {
            at: root + (skin(0.0, 0.0) * 0.3 + up * 0.5) * self.head_scale,
            normal: Vec3::Y,
            front: dark,
            back: dark,
        };
        let bottom: [Corner; COLUMNS + 1] = std::array::from_fn(|j| {
            let v = 2.0 * (j % COLUMNS) as f32 / (COLUMNS - 1) as f32 - 1.0;
            let wall = corner(0.15 * (1.0 - v * v), v);
            // A little into the wall, to leave no gap.
            Corner {
                at: wall.at - wall.normal * 0.15,
                ..wall
            }
        });
        let hidden = Flesh {
            contour: None,
            ..flesh
        };
        sculpt.curved_sheet(&[bottom, [canal; COLUMNS + 1]], hidden);
        let edge = mix(palette.fur, palette.skin, 0.25);
        let rim: Vec<Ball> = (rows.iter().map(|row| row[0]))
            .chain(rows.iter().rev().map(|row| row[COLUMNS - 1]))
            .map(|corner| ball(corner.at, 0.36, edge))
            .collect();
        sculpt.smooth_limb(&rim, flesh);
    }

    /// Where the shoulder, the elbow, the wrist and the palm of a foreleg are, and how
    /// its toes are held.
    pub fn front_leg_at(&self, pose: &Pose, side: f32) -> ([Vec3; 4], Toes) {
        let girth = self.build.girth;
        // Fat spreads the legs.
        let apart = side * girth * (1.0 + 0.55 * self.build.fat);
        let step = pose.gait.forefoot(side > 0.0);
        let (swing, lift) = (step.ahead, step.up);
        let chest = self.build.head;
        let shoulder = self.at(chest + 2.6 * girth, 3.4 * apart, 5.4 * girth) + self.leaning(0.1);
        // It rests ahead of the shoulder but swings below it.
        let paw = chest + (3.2 * pose.gait.going - 1.4) * girth - swing;
        let elbow = self.at(
            chest + 3.0 * girth - 0.4 * swing,
            4.8 * apart,
            3.4 * girth + 0.3 * lift,
        ) + self.leaning(0.1) * 0.5;
        let wrist = self.stand(paw + 1.6 * girth, 4.7 * apart, 1.9 * girth + lift);
        let palm = self.stand(paw, 4.8 * apart, 1.2 * girth + lift);
        // Asleep, it lies on its paws.
        let under = |at: Vec3, back: f32, side: f32| {
            at.lerp(
                self.stand(chest + back * girth, side * apart, at.z),
                pose.curl,
            )
        };
        let elbow = under(elbow, 5.0, 3.6);
        let (wrist, palm) = (under(wrist, 3.6, 2.6), under(palm, 1.8, 2.0));
        let level = self.head.direction(1.0, side * 0.12).extend(0.0);
        let posed = self.posture.posed;
        let mut joints = [shoulder, elbow, wrist, palm];
        let (mut ahead, mut off_face) = (level, Vec3::Z);
        if pose.gallop > 0.0 {
            let foot = &pose.feet[if side > 0.0 { 2 } else { 3 }];
            let facing = self.facing(2.6 * girth / self.build.trunk);
            // The shoulder blade glides over the ribs.
            let reach = facing.seen(foot.at - shoulder.xy()).x;
            let glide = facing.direction((0.45 * reach).clamp(-4.5, 4.5) * girth, 0.0);
            let from = shoulder + glide.extend(0.0) * pose.gallop;
            let (bones, up) = (FORELEG.map(|l| l * girth), 1.2 * girth - self.hop);
            let (elbow, aside) = (Vec2::new(-5.0, 0.0) * girth, 1.3 * side * girth);
            let (leg, toes) = running_leg(from, foot, up, facing, bones, elbow, aside);
            for (joint, to) in joints.iter_mut().zip(leg) {
                *joint = joint.lerp(to, pose.gallop);
            }
            ahead = ahead.lerp(toes, pose.gallop);
        }
        if posed > 0.0 {
            let foot = &self.posture.forefeet;
            // All of these are ahead of the nose, to the side and up.
            let from = self.trunk_joint(chest + 2.6 * girth, 3.4 * apart, 5.4 * girth);
            let spread = side * foot.apart;
            let planted = Vec3::new(-chest + 1.4 * girth, 4.8 * apart, 1.2 * girth);
            let free = from + Vec3::new(foot.free.x, side * 1.4 + spread, foot.free.y) * girth;
            let planted = planted + self.head.seen(self.feet_gone).extend(0.0);
            let palm = planted.lerp(free, foot.freed);
            let hand = Vec3::new(foot.pitch.cos(), 0.0, foot.pitch.sin());
            // Elbows point backwards.
            let [_, elbow, wrist, palm] = self.bent_leg(from, palm, hand, FORELEG, -1.0, side);
            let elbow = elbow + self.leaning(0.1) * 0.5;
            for (joint, to) in joints[1..].iter_mut().zip([elbow, wrist, palm]) {
                *joint = joint.lerp(to, posed);
            }
            let direction = level * hand.x + Vec3::Z * hand.z;
            ahead = ahead.lerp(direction, posed * foot.freed);
        }

        if pose.groom > 0.0 {
            // It washes its face.
            let palm = joints[3].lerp(self.washed(pose, side), pose.groom);
            // The hand goes on where the forearm ends, but lies flat on the face.
            let away = self.away_from_face(pose, side);
            let along =
                (palm - shoulder).normalize_or(ahead) + self.head_direction(Vec3::Y * -0.4 * side);
            let fingers = along.reject_from(away).normalize_or(ahead);
            let hand = (joints[3] - joints[2]).normalize_or(ahead);
            let hand = hand.lerp(fingers, pose.groom).normalize_or(ahead);
            let [upper, lower, last] = FORELEG.map(|length| length * girth);
            let way = palm - hand * last - shoulder;
            // The shoulder blade glides over the ribs, as far as the size of the head
            // calls for.
            let glide = way.length() - 0.97 * (upper + lower);
            let glide = glide.clamp(0.0, 0.55 * self.build.head);
            let from = shoulder + way.normalize_or(Vec3::Z) * glide;
            // The elbow points down and outwards.
            let below = self.head.direction(-0.4, side).extend(-1.0);
            let usual = joints[1] - shoulder.midpoint(joints[2]);
            let bend = usual.lerp(below, pose.groom);
            let [elbow, wrist] = reach(from, palm - hand * last, (upper, lower), bend);
            let washes = smooth(pose.groom / 0.15);
            let leg = [from, elbow, wrist, wrist + hand * last];
            for (joint, to) in joints.iter_mut().zip(leg) {
                *joint = joint.lerp(to, washes);
            }
            ahead = ahead.lerp(fingers, pose.groom);
            off_face = away;
        }
        let ahead = ahead.normalize_or(level);
        let back = ahead.cross(self.head.direction(0.0, 1.0).extend(0.0));
        let back = back.lerp(off_face, pose.groom);
        let lifted = self.lifted(joints[3], 1.2).max(pose.curl);
        (
            joints,
            Toes {
                ahead,
                back,
                lifted,
            },
        )
    }

    /// From 0 to 1, how far a foot is off the ground, where it would be `up`.
    fn lifted(&self, foot: Vec3, up: f32) -> f32 {
        let girth = self.build.girth;
        smooth((foot.z + self.hop - up * girth) / (1.5 * girth))
    }

    /// Which way the face looks where the palm is that washes it.
    fn away_from_face(&self, pose: &Pose, side: f32) -> Vec3 {
        let at = wash::paw(pose.groomed_for, side);
        // The middle of the skull goes from the neck down to the muzzle.
        let ahead = at.x.clamp(0.0, 12.0);
        let away = Vec3::new(0.0, at.y * side, at.z + ahead / 6.0);
        self.head_direction(away.normalize_or(Vec3::Z))
    }

    /// Where the palm is that washes the face.
    pub fn washed(&self, pose: &Pose, side: f32) -> Vec3 {
        let at = wash::paw(pose.groomed_for, side);
        self.on_head(Vec3::new(at.x, at.y * side, at.z))
    }

    fn front_leg(&self, sculpt: &mut Sculpt, palette: &Palette, pose: &Pose, side: f32) {
        let girth = self.build.girth;
        // Fat thickens the legs where they join the trunk.
        let thick = girth * (1.0 + 0.6 * self.build.fat);
        let ([shoulder, elbow, wrist, palm], toes) = self.front_leg_at(pose, side);
        let arm = [
            ball(shoulder, 3.0 * thick, palette.fur),
            ball(elbow, 2.1 * thick, palette.fur),
            ball(wrist, 1.4 * girth, mix(palette.fur, palette.skin, 0.3)),
        ];
        sculpt.limb(&arm, palette.fur_flesh(1.6));
        sculpt.limb(
            &[
                ball(wrist, 0.95 * girth, palette.skin),
                ball(palm, 1.1 * girth, palette.skin),
            ],
            palette.skin_flesh(),
        );
        self.toes(sculpt, palette, palm, &toes, &[1.6, 1.95, 1.9, 1.5]);
    }

    /// Where a point of the trunk is ahead of the nose, to the side and up, as if
    /// the mouse was straight and on level ground.
    fn trunk_joint(&self, behind: f32, side: f32, up: f32) -> Vec3 {
        let at = self.back.place(Vec2::new(self.build.head - behind, up));
        Vec3::new(at.x - self.build.head, side, at.y)
    }

    /// The joints of a leg whose bones have the given lengths. All that is given is
    /// like a [`trunk_joint`](Self::trunk_joint): where the leg starts, which way its
    /// foot points, and where that ends if the leg is long enough. The joint in the
    /// middle points `ahead` or, if that is negative, back, and a little outwards.
    fn bent_leg(
        &self,
        from: Vec3,
        end: Vec3,
        foot: Vec3,
        bones: [f32; 3],
        ahead: f32,
        side: f32,
    ) -> [Vec3; 4] {
        let girth = self.build.girth;
        let [upper, lower, last] = bones.map(|length| length * girth);
        let ankle = end - foot * last;
        let way = ankle - from;
        let towards = Vec3::new(-way.z * ahead, side * 1.5 * girth, way.x * ahead);
        let [middle, ankle] = reach(from, ankle, (upper, lower), towards);
        [from, middle, ankle, ankle + foot * last].map(|at| self.stand(-at.x, at.y, at.z))
    }

    /// Where the hip, the knee, the heel and the sole of a hind leg are, and how its toes
    /// are held.
    pub fn hind_leg_at(&self, pose: &Pose, side: f32) -> ([Vec3; 4], Toes) {
        let girth = self.build.girth;
        let apart = side * girth * (1.0 + 0.55 * self.build.fat);
        let step = pose.gait.hind_foot(side > 0.0);
        let (swing, lift) = (step.ahead, step.up);
        let hips = self.build.head + HIPS * self.build.trunk;
        let hip = self.at(hips, 3.0 * apart, HIP_HEIGHT * girth) + self.leaning(HIPS);
        let knee = self.stand(
            hips - 3.6 * girth - 0.5 * swing,
            5.4 * apart,
            4.6 * girth + 0.4 * lift,
        ) + self.leaning(HIPS) * 0.5;
        let heel = self.stand(
            hips + 0.6 * girth - swing,
            5.8 * apart,
            1.5 * girth + 0.8 * lift,
        );
        let sole = self.stand(
            hips - 4.2 * girth - swing,
            6.7 * apart,
            1.1 * girth + 0.5 * lift,
        );
        let posed = self.posture.posed;
        let mut joints = [hip, knee, heel, sole];
        let hips_face = self.facing(HIPS);
        let mut ahead = hips_face.direction(1.0, side * 0.15).extend(0.0);
        if pose.gallop > 0.0 {
            let foot = &pose.feet[if side > 0.0 { 0 } else { 1 }];
            let (bones, up) = (HIND_LEG.map(|l| l * girth), 1.1 * girth - self.hop);
            let (knee, aside) = (Vec2::new(5.0, -3.0) * girth, 2.0 * side * girth);
            let (leg, toes) = running_leg(hip, foot, up, hips_face, bones, knee, aside);
            for (joint, to) in joints.iter_mut().zip(leg) {
                *joint = joint.lerp(to, pose.gallop);
            }
            ahead = ahead.lerp(toes, pose.gallop);
        }
        if posed > 0.0 {
            let foot = &self.posture.hind_feet;
            let from = self.trunk_joint(hips, 3.0 * apart, HIP_HEIGHT * girth);
            let planted = Vec2::new(-hips, 0.0) + (Vec2::new(4.2, 1.1) + foot.planted) * girth;
            let free = from.xz() + foot.free * girth;
            let at = planted.lerp(free, foot.freed);
            let sole = Vec3::new(at.x, 6.7 * apart + side * foot.apart * girth, at.y);
            let behind = hips_face.seen(self.feet_gone) * (1.0 - foot.freed);
            let sole = sole + behind.extend(0.0);
            // The toes point a little outwards.
            let out = 0.19 + 0.1 * foot.apart;
            let flat = Vec2::from_angle(side * out);
            let foot = (flat * foot.pitch.cos()).extend(foot.pitch.sin());
            // Knees point ahead.
            let [_, knee, heel, sole] = self.bent_leg(from, sole, foot, HIND_LEG, 1.0, side);
            let knee = knee + self.leaning(HIPS) * 0.5;
            for (joint, to) in joints[1..].iter_mut().zip([knee, heel, sole]) {
                *joint = joint.lerp(to, posed);
            }
            let direction = hips_face.direction(foot.x, foot.y).extend(foot.z);
            ahead = ahead.lerp(direction, posed);
        }
        let ahead = ahead.normalize_or(Vec3::X);
        let back = ahead.cross(hips_face.direction(0.0, 1.0).extend(0.0));
        let lifted = self.lifted(joints[3], 1.1);
        (
            joints,
            Toes {
                ahead,
                back,
                lifted,
            },
        )
    }

    fn hind_leg(&self, sculpt: &mut Sculpt, palette: &Palette, pose: &Pose, side: f32) {
        let girth = self.build.girth;
        let thick = girth * (1.0 + 0.6 * self.build.fat);
        let ([hip, knee, heel, sole], toes) = self.hind_leg_at(pose, side);
        let thigh = [
            ball(hip, 5.0 * thick, palette.fur),
            ball(knee, 3.3 * thick, palette.fur),
        ];
        sculpt.limb(&thigh, palette.fur_flesh(1.6));
        let shank = [
            ball(knee, 2.5 * thick, palette.fur),
            ball(heel, 1.4 * girth, palette.fur),
        ];
        sculpt.limb(&shank, palette.fur_flesh(1.6));
        sculpt.limb(
            &[
                ball(heel, 1.05 * girth, palette.skin),
                ball(sole, 1.25 * girth, palette.skin),
            ],
            palette.skin_flesh(),
        );
        self.toes(sculpt, palette, sole, &toes, &[1.4, 1.9, 2.0, 1.9, 1.3]);
    }

    /// Toes of the given lengths. They lie side by side and spread only a little when the
    /// foot is on the ground. In the air, they close and bend.
    fn toes(
        &self,
        sculpt: &mut Sculpt,
        palette: &Palette,
        ball_of_foot: Vec3,
        foot: &Toes,
        lengths: &[f32],
    ) {
        /// How far apart the middles of two toes are where they begin.
        const APART: f32 = 0.52;
        let girth = self.build.girth;
        let across = foot.back.cross(foot.ahead).normalize_or(Vec3::X);
        let up = foot.ahead.cross(across);
        let on_ground = 1.0 - foot.lifted;
        let (sin, cos) = (0.15 + 0.6 * foot.lifted).sin_cos();
        for (i, length) in lengths.iter().enumerate() {
            let middle = (lengths.len() - 1) as f32 / 2.0;
            let aside = i as f32 - middle;
            let spread = 0.2 * on_ground * aside / middle;
            let way = (foot.ahead + across * spread).normalize();
            let root = ball_of_foot + (across * APART * aside + way * 0.5) * girth;
            let knuckle = root + way * 0.5 * length * girth;
            let tip = knuckle + (way * cos - up * sin) * 0.5 * length * girth;
            sculpt.limb(
                &[
                    ball(root, 0.44 * girth, palette.skin),
                    ball(knuckle, 0.42 * girth, palette.skin),
                    ball(tip, 0.32 * girth, palette.skin),
                ],
                palette.skin_flesh(),
            );
        }
    }

    fn draw_tail(&self, sculpt: &mut Sculpt, palette: &Palette) {
        let girth = self.build.girth;
        // The root is still covered by fur.
        let root = self.at(self.build.head + 0.95 * self.build.trunk, 0.0, 4.0 * girth);
        let joints: Vec<_> = std::iter::once(root)
            .chain(self.tail)
            .enumerate()
            .map(|(i, at)| {
                let t = i as f32 / TAIL_JOINTS as f32;
                let color = mix(palette.fur, palette.skin, (t * 9.0).min(1.0));
                ball(at, (1.15 - 0.8 * t) * girth, color)
            })
            .collect();
        sculpt.smooth_limb(&joints, palette.skin_flesh());
    }

    fn whiskers(&self, canvas: &mut Canvas, coat: &Coat, pose: &Pose, near: bool) {
        let sniff = 0.5 * (pose.clock * 11.0).sin() * (1.0 - pose.curl) + 2.2 * self.sniff;
        for side in [-1.0, 1.0] {
            // They are hidden behind the head at their roots or in front of it.
            let outward = self.head_direction(Vec3::new(0.5, side * 0.8, -0.2));
            if (outward.dot(TO_VIEWER) > 0.0) != near {
                continue;
            }
            let (pad, r) = JAW[1];
            for (ahead, up) in [(1.4, 2.4), (-0.6, 0.6), (-2.6, -1.2)] {
                let root = Vec3::new(
                    pad.x + 0.3 * ahead,
                    side * (pad.y + 0.8 * r),
                    pad.z + 0.4 * up,
                );
                let bow = root + Vec3::new(0.35 * ahead, side * 4.0, 0.5 * up + 0.6);
                let tip = root + Vec3::new(ahead - 2.0 + sniff, side * 8.0, up + sniff);
                let [root, bow, tip] = [root, bow, tip].map(|p| project(self.on_head(p)));
                let mut path = PathBuilder::new();
                path.move_to(root.x, root.y);
                path.quad_to(bow.x, bow.y, tip.x, tip.y);
                canvas.stroke(&finish(path), 0.28, fade(coat.outline, 0.5));
            }
        }
    }

    /// A point of the cheese in its mouth, given like those of the head. It comes
    /// out of the mouth and goes back there, where the head hides it.
    fn on_cheese(&self, point: Vec3, size: f32) -> Vec3 {
        const MOUTH: Vec3 = Vec3::new(11.0, 0.0, -2.8);
        self.on_head(MOUTH.lerp(point, size))
    }

    fn cheese(&self, sculpt: &mut Sculpt, size: f32) {
        let edge = plain(CHEESE_EDGE);
        let flesh = Flesh {
            id: FOOD,
            blend: 0.0,
            contour: Some(edge),
        };
        // Held crosswise in the mouth, below the nose and not ahead of it. The
        // nose is what the user points with, so it has to stay in sight.
        let outline = CARRIED;
        let place =
            |(ahead, side): (f32, f32), up: f32| self.on_cheese(Vec3::new(ahead, side, up), size);
        let (low, high) = (-7.2, -3.4);
        let mut face = |corners: [Vec3; 4], light: f32| {
            let color = mix(edge, plain(CHEESE), light);
            let [a, b, c, d] = corners.map(|at| Corner {
                at,
                normal: TO_VIEWER,
                front: color,
                back: color,
            });
            sculpt.sheet([a, b, c], flesh);
            sculpt.sheet([a, c, d], flesh);
        };
        face(outline.map(|c| place(c, high)), 1.0);
        for i in 0..outline.len() {
            let (a, b) = (outline[i], outline[(i + 1) % outline.len()]);
            face(
                [place(a, low), place(b, low), place(b, high), place(a, high)],
                0.72,
            );
        }
        for up in [low, high] {
            let corners: [Ball; 5] =
                std::array::from_fn(|i| ball(place(outline[i % 4], up), 0.3 * size, plain(CHEESE)));
            sculpt.limb(&corners, flesh);
        }
        for (ahead, side, up, r) in [
            (12.2, 3.0, high, 1.2),
            (12.8, -1.4, high, 0.8),
            (10.3, -3.9, high, 1.0),
            (14.0, 1.9, -5.1, 1.0),
            (14.0, -1.0, -5.9, 0.7),
            (11.0, 5.1, -5.2, 1.0),
            (11.0, -4.6, -5.2, 1.0),
        ] {
            let hole = ball(place((ahead, side), up), r * size * self.head_scale, edge);
            sculpt.tint(Tint {
                from: hole,
                to: hole,
                soft: 0.15,
                strength: 0.6,
                on: FOOD,
            });
        }
    }

    /// A ring spreads from what has hit the ground or something on it.
    fn hit(&self, canvas: &mut Canvas, pose: &Pose) {
        let fallen = (pose.pratfall - LANDED) * pratfall::TIME;
        // The bottom is wide and would hide a ring that starts below the middle of it.
        let bottom = 9.0 * self.build.girth * (1.0 + self.build.fat);
        for (since, wide) in [
            ((pose.poke_before + pose.poke - POKED) * POKE, 0.0),
            ((pose.poke - POKED) * POKE, 0.0),
            (fallen, bottom),
        ] {
            let t = since / ((1.0 - POKED) * POKE);
            if !(0.0..1.0).contains(&t) {
                continue;
            }
            let r = wide + 4.0 + 12.0 * t.sqrt();
            let ring = disc(self.nose, Vec3::X * r, Vec3::Y * r);
            canvas.stroke(&ring, 3.4, fade(Color::WHITE, 1.0 - t));
            canvas.stroke(&ring, 1.6, fade(INK, 1.0 - t));
        }
    }

    fn squeak(&self, canvas: &mut Canvas, pose: &Pose) {
        let tip = project(self.on_head(NOSE));
        let back = project(self.on_head(NOSE - Vec3::X * 8.0));
        let forward = (tip - back).normalize_or(Vec2::NEG_Y);
        for angle in [-0.7, 0.0, 0.7] {
            let direction = Vec2::from_angle(angle).rotate(forward);
            let ray = [
                tip + direction * (5.0 + 5.0 * pose.squeak),
                tip + direction * (9.0 + 7.0 * pose.squeak),
            ];
            canvas.line(&ray, 3.4, fade(Color::WHITE, 1.0 - pose.squeak));
            canvas.line(&ray, 1.6, fade(INK, 1.0 - pose.squeak));
        }
    }

    fn startle(&self, canvas: &mut Canvas, pose: &Pose) {
        let lift = 5.0 * (1.0 - pose.startle);
        let at = project(self.stand(self.build.head, 0.0, 26.0 + lift) + self.raised);
        let alpha = (pose.startle * 2.0).min(1.0);
        for (width, color) in [(5.0, Color::WHITE), (2.8, rgb(232, 84, 72))] {
            for (from, to) in [(-9.0, -3.0), (1.6, 1.7)] {
                let mark = [at + Vec2::Y * from, at + Vec2::Y * to];
                canvas.line(&mark, width, fade(color, alpha));
            }
        }
    }
}
