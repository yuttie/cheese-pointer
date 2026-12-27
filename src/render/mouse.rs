//! The animal itself.

use super::solid::{Ball, Canvas, OUTLINE, disc, finish, radii};
use super::wheel::Wheel;
use super::{BLUSH, CHEESE, CHEESE_EDGE, Coat, EYE, Facing, INK, fade, mix, rgb};
use crate::camera::{TO_VIEWER, nearness, project};
use crate::pet::{Pet, Pose, TAIL_JOINTS};
use glam::{Vec2, Vec3};
use std::f32::consts::PI;
use tiny_skia::{Color, PathBuilder};

const NECK: f32 = 15.0;

pub struct Model {
    /// The tip of the nose.
    pub nose: Vec3,
    pub wheel: Wheel,
    head: Facing,
    body: Facing,
    tail: [Vec3; TAIL_JOINTS],
    in_wheel: f32,
    /// How much the body is flattened by lying down.
    squat: f32,
}

/// Something to draw, and how close to the viewer it is.
type Part<'a> = (f32, Box<dyn Fn(&mut Canvas) + 'a>);

impl Model {
    pub fn new(pet: &Pet, pose: &Pose) -> Self {
        let size = pet.settings().size;
        let place = |p: Vec2| (p - pet.nose) / size;
        let head = Facing {
            at: Vec2::ZERO,
            forward: (pet.nose - pet.neck).normalize_or(Vec2::NEG_Y),
        };
        let body = Facing {
            at: place(pet.neck),
            forward: (pet.neck - pet.rump).normalize_or(head.forward),
        };
        let wheel = Wheel::new(head, pose.wheel_angle, pose.wheel);
        let tail = std::array::from_fn(|i| {
            let height = 1.6 + 4.4 * (1.0 - i as f32 / 4.0).max(0.0);
            let lying = place(pet.tail[i]).extend(height);
            lying.lerp(wheel.tail_joint(i, pose.clock), pose.wheel)
        });
        let mut model = Self {
            nose: Vec3::ZERO,
            wheel,
            head,
            body,
            tail,
            in_wheel: pose.wheel,
            squat: 1.0 - 0.14 * pose.curl,
        };
        model.nose = model.at_head(0.0, 0.0, model.nose_height());
        model
    }

    /// A point `behind` the tip of the nose, as the head is turned.
    fn at_head(&self, behind: f32, side: f32, up: f32) -> Vec3 {
        let up = up + self.in_wheel * Wheel::floor(behind);
        self.head.point(-behind, side, up)
    }

    /// A point `behind` the neck, as the body is turned.
    fn at_body(&self, behind: f32, side: f32, up: f32) -> Vec3 {
        let up = up * self.squat + self.in_wheel * Wheel::floor(NECK + behind);
        self.body.point(-behind, side, up)
    }

    pub fn draw(&self, canvas: &mut Canvas, coat: &Coat, pose: &Pose) {
        self.shadow(canvas, pose);

        // Whatever is closer to the viewer covers what is further away.
        let skull = self.skull();
        let torso = nearness(self.shoulders().at);
        let mut parts: Vec<Part> = vec![
            (torso, Box::new(|c| self.torso(c, coat, pose))),
            (nearness(skull.at), Box::new(|c| self.face(c, coat, pose))),
            (self.tail_nearness(), Box::new(|c| self.draw_tail(c, coat))),
        ];
        for side in [-1.0, 1.0] {
            let ear = self.ear(side, pose);
            // An ear grows out of the top of the skull, so it is in front of it
            // only when seen from behind or from its own side.
            parts.push((nearness(ear.at) - 5.5, Box::new(move |c| ear.draw(c, coat))));
            for (foot, above) in self
                .feet(side, pose)
                .into_iter()
                .zip([self.shoulders(), self.hips()])
            {
                // Judge each foot by the part of the torso that it is under.
                let near = torso + nearness(foot[0].at) - nearness(above.at) + 1.5;
                parts.push((
                    near,
                    Box::new(move |c| c.solid(&foot, coat.skin, coat.outline)),
                ));
            }
        }
        if pose.carrying {
            let near = nearness(self.at_head(-3.0, 0.0, 5.0));
            parts.push((near, Box::new(|c| self.cheese(c))));
        }
        parts.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, draw) in &parts {
            draw(canvas);
        }

        if pose.squeaking {
            self.squeak(canvas, pose);
        }
        if pose.startle > 0.0 {
            self.startle(canvas, pose);
        }
    }

    fn shadow(&self, canvas: &mut Canvas, pose: &Pose) {
        // In the wheel there is no ground right below; the wheel has its own.
        let alpha = 1.0 - pose.wheel;
        // Jumping would move the nose off the cursor, so the ground drops.
        let drop = Vec3::Z * -9.0 * (pose.startle * PI).sin().max(0.0);
        for (grow, strength) in [(3.0, 0.08), (0.0, 0.12)] {
            for (center, long, wide) in [
                (self.at_body(9.0, 0.0, 0.0), 14.0, 10.0),
                (self.at_head(12.0, 0.0, 0.0), 10.0, 9.0),
            ] {
                let center = center.with_z(0.0) + drop + Vec3::new(2.5, 1.5, 0.0);
                let forward = self.body.direction(long + grow, 0.0).extend(0.0);
                let side = self.body.direction(0.0, wide + grow).extend(0.0);
                let shadow = disc(center, forward, side);
                canvas.fill(&shadow, fade(Color::BLACK, strength * alpha));
            }
        }
    }

    fn torso(&self, canvas: &mut Canvas, coat: &Coat, pose: &Pose) {
        let breath = 0.25 * (pose.clock * 2.4).sin() * (1.0 + pose.curl);
        let bounce = 0.7 * (pose.gait * 2.0).sin() * pose.stride;
        let balls = [
            self.shoulders(),
            Ball {
                at: self.hips().at + Vec3::Z * bounce,
                r: self.hips().r + breath,
            },
        ];
        canvas.solid(&balls, coat.fur, coat.outline);
    }

    /// Low, so that the head can be seen over them from behind.
    fn shoulders(&self) -> Ball {
        Ball::new(self.at_body(2.0, 0.0, 6.6), 6.6)
    }

    fn hips(&self) -> Ball {
        Ball::new(self.at_body(12.0, 0.0, 8.6), 8.8)
    }

    /// How far the mouse looks away from the viewer, from 0 to 1.
    fn away(&self) -> f32 {
        (-self.head.forward.y).max(0.0)
    }

    /// As large as the rest of the body, and close to the nose, for a baby's
    /// proportions. When the mouse runs away from the viewer, the head moves
    /// back and the nose up, so that the nose sticks out behind it even then.
    fn skull(&self) -> Ball {
        Ball::new(self.at_head(12.8 + 4.0 * self.away(), 0.0, 9.2), 9.6)
    }

    fn nose_height(&self) -> f32 {
        7.4 + 2.0 * self.away()
    }

    fn face(&self, canvas: &mut Canvas, coat: &Coat, pose: &Pose) {
        // Biting must not move the nose, so the rest of the head swells.
        let bite = 1.0 + 0.13 * pose.chomp + 0.08 * pose.startle;
        let sniff = 0.35 * (pose.clock * 11.0).sin() * (1.0 - pose.curl);
        let skull = self.skull();
        let skull = Ball::new(skull.at, skull.r * bite);
        let muzzle = Ball::new(self.at_head(4.8 + 2.6 * self.away(), 0.0, 6.6), 3.6 * bite);
        let nose = Ball::new(self.at_head(1.5, 0.0, self.nose_height()), 1.7);

        // The nose sticks out in front, so it is the first or the last to draw.
        let towards_viewer = self.head.forward.y > -0.25;
        if !towards_viewer {
            canvas.solid(&[nose], coat.skin, coat.outline);
        }
        for side in [-1.0, 1.0] {
            if self.head.direction(0.0, side).y < 0.0 {
                self.whiskers(canvas, coat, side, sniff);
            }
        }
        canvas.solid(&[skull, muzzle], coat.fur, coat.outline);
        canvas.soft(&[muzzle], coat.muzzle);
        for side in [-1.0, 1.0] {
            self.cheek(canvas, &skull, side);
            self.eye(canvas, coat, pose, &skull, side);
            if self.head.direction(0.0, side).y >= 0.0 {
                self.whiskers(canvas, coat, side, sniff);
            }
        }
        if towards_viewer {
            canvas.solid(&[nose], coat.skin, coat.outline);
        }
    }

    fn whiskers(&self, canvas: &mut Canvas, coat: &Coat, side: f32, sniff: f32) {
        let root = project(self.at_head(4.6, side * 3.0, 6.2));
        for (behind, out, up) in [(3.4, 8.6, 7.4), (4.8, 8.8, 5.0)] {
            let end = project(self.at_head(behind + sniff, side * out, up + sniff));
            canvas.line(&[root, end], 0.55, fade(coat.outline, 0.7));
        }
    }

    fn eye(&self, canvas: &mut Canvas, coat: &Coat, pose: &Pose, skull: &Ball, side: f32) {
        // Low and far apart, but turned up a little to be seen from behind.
        let up = 0.34 + 0.2 * self.away();
        let Some((center, along, up)) = self.on_skull(skull, Vec3::new(0.62, side * 0.72, up))
        else {
            return;
        };
        if pose.eyes_shut {
            let lid = [
                (-2.3, 0.6),
                (-1.2, -0.5),
                (0.0, -0.9),
                (1.2, -0.5),
                (2.3, 0.6),
            ];
            let lid = lid.map(|(x, y)| project(center + along * x + up * y));
            canvas.line(&lid, 1.1, coat.outline);
            return;
        }
        let r = 2.3 * (1.0 + 0.3 * pose.startle);
        for (grow, color) in [(0.5, coat.outline), (0.0, EYE)] {
            let ball = disc(center, along * (r + grow), up * (r * 1.25 + grow));
            canvas.fill(&ball, color);
        }
        let grown = along.length();
        let mut glint = |x: f32, y: f32, r: f32, alpha: f32| {
            let at = project(center) + Vec2::new(x, y) * grown;
            canvas.dot(at, r * grown, fade(Color::WHITE, alpha));
        };
        glint(-0.7, -0.95, 0.95, 1.0);
        glint(0.75, 0.95, 0.45, 0.8);
    }

    fn cheek(&self, canvas: &mut Canvas, skull: &Ball, side: f32) {
        if let Some((center, along, up)) = self.on_skull(skull, Vec3::new(0.58, side * 0.86, -0.24))
        {
            let blush = disc(center, along * 2.3, up * 1.6);
            canvas.fill(&blush, fade(BLUSH, 0.7));
        }
    }

    /// A place on the head, given by its direction from the middle: ahead, to
    /// the side and up. Comes with the directions along and up the surface
    /// there, each 1 long or less, or not at all if it is out of sight.
    fn on_skull(&self, skull: &Ball, direction: Vec3) -> Option<(Vec3, Vec3, Vec3)> {
        let ground = self.head.direction(direction.x, direction.y);
        let outward = ground.extend(direction.z).normalize();
        let seen = outward.dot(TO_VIEWER);
        if seen <= 0.0 {
            return None;
        }
        // Cheat like a cartoon: turn what is there to the viewer instead of
        // squashing it near the edge of the head, and let it grow into view.
        let normal = (outward + TO_VIEWER * 0.8).normalize();
        let along = Vec3::Z.cross(normal).normalize();
        let at = skull.at + outward * skull.r * 0.87;
        let grown = (seen / 0.2).min(1.0);
        Some((at, along * grown, normal.cross(along) * grown))
    }

    fn ear(&self, side: f32, pose: &Pose) -> Ear {
        let twitch = 0.12 * (pose.clock * 1.3 + side).sin().powi(9);
        // Ears fold back when running fast and when asleep.
        let fold = pose.ears_back.max(0.55 * pose.curl) - 0.4 * pose.startle;
        let ahead = 0.8 - 0.7 * fold + twitch;
        let up = 0.18 + 0.32 * self.head.forward.y + 0.4 * fold;
        let mut normal = (self.head.direction(ahead, side * 0.5).extend(up)).normalize();
        // Cheat like a cartoon: ears are never seen edge-on.
        let seen = normal.dot(TO_VIEWER);
        if seen.abs() < 0.4 {
            normal = (normal + TO_VIEWER * (0.4 * seen.signum() - seen)).normalize();
        }
        Ear {
            at: self.at_head(
                17.4 + 5.0 * self.away() + 1.6 * fold,
                side * 8.0,
                19.2 - 3.0 * fold,
            ),
            normal,
        }
    }

    /// A front and a hind foot, each from heel to toe.
    fn feet(&self, side: f32, pose: &Pose) -> [[Ball; 2]; 2] {
        let step = |phase: f32| {
            let (sin, cos) = (pose.gait + phase).sin_cos();
            (3.8 * sin * pose.stride, 2.4 * cos.max(0.0) * pose.stride)
        };
        // Diagonal pairs move together, as in a trot.
        let (front, hind) = if side > 0.0 { (0.0, PI) } else { (PI, 0.0) };
        let (swing, lift) = step(front);
        let front = if pose.grooming {
            let rub = 1.5 * (pose.clock * 15.0 + side).sin();
            [
                Ball::new(self.at_head(6.0, side * 5.0, 3.0), 1.9),
                Ball::new(self.at_head(3.6 + rub, side * 3.4, 5.2 + rub * 0.5), 2.1),
            ]
        } else {
            let tuck = 2.0 * pose.curl;
            [
                Ball::new(
                    self.at_body(1.5 - swing, side * (5.4 - tuck), 2.0 + lift),
                    2.0,
                ),
                Ball::new(
                    self.at_body(-0.2 - swing, side * (5.6 - tuck), 1.9 + lift),
                    1.9,
                ),
            ]
        };
        let (swing, lift) = step(hind);
        let hind = [
            Ball::new(self.at_body(13.0 - swing, side * 6.8, 2.2 + lift), 2.2),
            Ball::new(self.at_body(9.6 - swing, side * 7.4, 2.0 + lift), 2.1),
        ];
        [front, hind]
    }

    fn tail_nearness(&self) -> f32 {
        // A tail lies on the ground, below everything else, so what counts is
        // whether it is before or behind the body there.
        let middle = self.tail.iter().sum::<Vec3>() / TAIL_JOINTS as f32;
        nearness(middle.with_z(6.0))
    }

    fn draw_tail(&self, canvas: &mut Canvas, coat: &Coat) {
        let joints = self.tail.map(project);
        let last = TAIL_JOINTS - 1;
        let width = |i: usize| 2.7 - 1.2 * i as f32 / last as f32;
        // Curve from the middle of one segment to the middle of the next, with
        // the joint between them as the control point. One layer after the
        // other, all the way, so that the pieces do not show.
        let dark = mix(coat.skin, INK, 0.28);
        for (shift, scale, extra, color) in [
            (0.0, 1.0, 2.0 * OUTLINE, coat.outline),
            (0.0, 1.0, 0.0, dark),
            (-0.35, 0.7, 0.0, coat.skin),
            (-0.7, 0.25, 0.0, mix(coat.skin, Color::WHITE, 0.45)),
        ] {
            let at = |i: usize| joints[i] + Vec2::new(shift * 0.5, shift);
            for i in 0..last {
                let from = if i == 0 {
                    at(0)
                } else {
                    at(i - 1).midpoint(at(i))
                };
                let to = if i + 1 == last {
                    at(last)
                } else {
                    at(i).midpoint(at(i + 1))
                };
                let mut b = PathBuilder::new();
                b.move_to(from.x, from.y);
                b.quad_to(at(i).x, at(i).y, to.x, to.y);
                canvas.stroke(&finish(b), width(i) * scale + extra, color);
            }
        }
    }

    fn cheese(&self, canvas: &mut Canvas) {
        let corner = |(behind, side): (f32, f32), up: f32| self.at_head(behind, side, up);
        // Held crosswise in the mouth: blunt at one end, pointed at the other.
        let outline = [(2.0, -7.5), (2.0, 7.0), (-6.0, 5.0), (-6.0, -2.0)];
        let (low, high) = (2.4, 7.4);
        let mut faces = vec![(outline.map(|c| corner(c, high)).to_vec(), Vec3::Z)];
        for i in 0..outline.len() {
            let (a, b) = (outline[i], outline[(i + 1) % outline.len()]);
            let quad = vec![
                corner(a, low),
                corner(b, low),
                corner(b, high),
                corner(a, high),
            ];
            let middle = (quad[0] + quad[1]) / 2.0 - self.at_head(-2.0, 1.0, low);
            let edge = (quad[1] - quad[0]).normalize();
            let normal = edge.cross(Vec3::Z);
            faces.push((quad, normal * normal.dot(middle).signum()));
        }
        canvas.faces(&faces, CHEESE, CHEESE_EDGE);
        for (behind, side, r) in [(-2.8, 3.4, 1.4), (-4.2, 0.0, 1.0), (-0.4, -3.6, 1.2)] {
            let (u, v) = radii(Vec3::Z, r);
            let hole = disc(corner((behind, side), high), u, v);
            canvas.fill(&hole, fade(CHEESE_EDGE, 0.55));
        }
    }

    fn squeak(&self, canvas: &mut Canvas, pose: &Pose) {
        let tip = project(self.nose);
        let forward =
            (tip - project(self.at_head(8.0, 0.0, self.nose_height()))).normalize_or(Vec2::NEG_Y);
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
        let at = project(self.at_head(13.0, 0.0, 26.0 + lift));
        let alpha = (pose.startle * 2.0).min(1.0);
        for (width, color) in [(5.0, Color::WHITE), (2.8, rgb(232, 84, 72))] {
            for (from, to) in [(-9.0, -3.0), (1.6, 1.7)] {
                let mark = [at + Vec2::Y * from, at + Vec2::Y * to];
                canvas.line(&mark, width, fade(color, alpha));
            }
        }
    }
}

struct Ear {
    at: Vec3,
    /// Where its hollow side looks.
    normal: Vec3,
}

impl Ear {
    fn draw(&self, canvas: &mut Canvas, coat: &Coat) {
        let ring = |r: f32, off: f32| {
            let (u, v) = radii(self.normal, r);
            disc(self.at + self.normal * off, u, v)
        };
        // Two discs, one behind the other, make up its thickness.
        for off in [-0.8, 0.8] {
            canvas.stroke(&ring(6.6, off), 2.0 * OUTLINE, coat.outline);
        }
        let hollow_side = self.normal.dot(TO_VIEWER) > 0.0;
        let front = if hollow_side { 0.8 } else { -0.8 };
        canvas.fill(&ring(6.6, -front), mix(coat.fur, INK, 0.25));
        canvas.fill(&ring(6.6, front), mix(coat.fur, Color::WHITE, 0.12));
        if hollow_side {
            canvas.fill(&ring(4.7, front), mix(coat.skin, INK, 0.1));
            canvas.fill(&ring(4.0, front), coat.skin);
        } else {
            canvas.fill(&ring(4.4, front), mix(coat.fur, Color::WHITE, 0.3));
        }
    }
}
