//! The wheel that the mouse runs in while the user scrolls.

use super::canvas::{Canvas, disc};
use super::{Facing, fade, rgb};
use crate::camera::{nearness, project};
use crate::pet::{Build, WHEEL_RADIUS};
use glam::Vec3;
use std::f32::consts::TAU;
use tiny_skia::Color;

const HALF_WIDTH: f32 = 11.0;
/// How far a mouse that runs straight towards the viewer is from the middle, on the
/// open side. Otherwise the rim would hide its face.
const ASIDE: f32 = 5.5;
/// Between the wheel and the ground.
const GAP: f32 = 2.5;
const RUNGS: usize = 14;
const SPOKES: usize = 5;

const FRAME: Color = rgb(93, 173, 226);
const FRAME_EDGE: Color = rgb(28, 66, 104);
const RUNG: Color = rgb(214, 226, 236);
const STAND: Color = rgb(236, 112, 99);
const STAND_EDGE: Color = rgb(110, 34, 38);

pub struct Wheel {
    /// On the ground below the hub, looking the way the mouse runs.
    base: Facing,
    /// How far that is behind the tip of the nose.
    behind_nose: f32,
    /// How far that is to the side of the mouse.
    aside: f32,
    angle: f32,
    /// From 0 to 1 while it appears.
    presence: f32,
    /// Which side faces away from the viewer.
    back: f32,
}

impl Wheel {
    pub fn new(nose: Facing, build: &Build, angle: f32, presence: f32) -> Self {
        let behind_nose = (build.head + build.trunk) / 2.0 + 2.5;
        let back = if nose.forward.perp().y > 0.0 {
            -1.0
        } else {
            1.0
        };
        let hub = nose.at - nose.forward * behind_nose;
        let aside = back * ASIDE * nose.forward.y.max(0.0);
        Self {
            base: Facing {
                at: hub + nose.direction(0.0, aside),
                forward: nose.forward,
            },
            behind_nose,
            aside,
            angle,
            presence,
            back,
        }
    }

    /// How high the inside of the wheel is above the ground, `behind` the nose.
    pub fn floor(&self, behind: f32) -> f32 {
        let off = (behind - self.behind_nose).clamp(-WHEEL_RADIUS, WHEEL_RADIUS);
        GAP + WHEEL_RADIUS - (WHEEL_RADIUS * WHEEL_RADIUS - off * off).sqrt()
    }

    /// The `i`th joint of the tail when it swings up along the wheel's inside.
    pub fn tail_joint(&self, i: usize, clock: f32) -> Vec3 {
        let i = i as f32;
        let r = WHEEL_RADIUS - 5.0 - 0.5 * (clock * 6.0 - i * 0.4).sin() * (i / 10.0);
        let (sin, cos) = (0.72 + i * 0.12).sin_cos();
        self.base
            .point(-r * sin, -self.aside, GAP + WHEEL_RADIUS - r * cos)
    }

    /// A point given relative to the hub, in the wheel's plane. The wheel grows
    /// out of the ground as it appears.
    fn point(&self, ahead: f32, side: f32, up: f32) -> Vec3 {
        let grown = 0.7 + 0.3 * self.presence;
        self.base
            .point(ahead * grown, side, (GAP + WHEEL_RADIUS + up) * grown)
    }

    fn rim(&self, side: f32, r: f32) -> tiny_skia::Path {
        let hub = self.point(0.0, side, 0.0);
        let u = self.point(r, side, 0.0) - hub;
        let v = self.point(0.0, side, r) - hub;
        disc(hub, u, v)
    }

    pub(super) fn on_rim(&self, angle: f32, side: f32) -> Vec3 {
        // The floor has to run backwards under a mouse that runs forwards.
        let (sin, cos) = (angle + self.angle).sin_cos();
        self.point(sin * WHEEL_RADIUS, side, cos * WHEEL_RADIUS)
    }

    fn bar(&self, canvas: &mut Canvas, ends: [Vec3; 2], width: f32, color: Color, edge: Color) {
        let ends = ends.map(project);
        canvas.line(&ends, width + 1.6, fade(edge, self.presence));
        canvas.line(&ends, width, fade(color, self.presence));
    }

    /// Draws those that are in front of the mouse, or the others.
    fn rungs(&self, canvas: &mut Canvas, in_front: bool) {
        let mouse = nearness(self.base.point(0.0, 0.0, 10.0));
        for i in 0..RUNGS {
            let angle = i as f32 / RUNGS as f32 * TAU;
            // Those that it stands on are a little closer than its middle.
            if (nearness(self.on_rim(angle, 0.0)) > mouse + 6.0) == in_front {
                let ends = [-HALF_WIDTH, HALF_WIDTH].map(|side| self.on_rim(angle, side));
                self.bar(canvas, ends, 1.5, RUNG, FRAME_EDGE);
            }
        }
    }

    fn hoop(&self, canvas: &mut Canvas, side: f32) {
        let rim = self.rim(side, WHEEL_RADIUS);
        canvas.stroke(&rim, 4.6, fade(FRAME_EDGE, self.presence));
        canvas.stroke(&rim, 2.8, fade(FRAME, self.presence));
        let shine = fade(Color::WHITE, 0.45 * self.presence);
        canvas.stroke(&self.rim(side, WHEEL_RADIUS + 0.5), 0.8, shine);
    }
}

/// Everything that the mouse is in front of.
pub fn draw_behind(canvas: &mut Canvas, wheel: &Wheel) {
    let shadow = disc(
        wheel.base.point(0.0, 0.0, 0.0),
        wheel.base.direction(WHEEL_RADIUS * 0.8, 0.0).extend(0.0),
        wheel.base.direction(0.0, HALF_WIDTH + 5.0).extend(0.0),
    );
    canvas.fill(&shadow, fade(Color::BLACK, 0.2 * wheel.presence));

    let back = wheel.back * HALF_WIDTH;
    let outside = back + wheel.back * 3.5;
    let hub = wheel.point(0.0, outside, 0.0);
    for ahead in [-20.0, 20.0] {
        let foot = wheel.base.point(ahead, outside, 1.0);
        wheel.bar(canvas, [hub, foot], 3.0, STAND, STAND_EDGE);
    }
    wheel.hoop(canvas, back);
    for i in 0..SPOKES {
        let end = wheel.on_rim(i as f32 / SPOKES as f32 * TAU, back);
        let middle = wheel.point(0.0, back, 0.0);
        wheel.bar(canvas, [middle, end], 1.4, FRAME, FRAME_EDGE);
    }
    let cap = project(wheel.point(0.0, back, 0.0));
    canvas.dot(cap, 4.0, fade(STAND_EDGE, wheel.presence));
    canvas.dot(cap, 3.0, fade(STAND, wheel.presence));
    wheel.rungs(canvas, false);
}

/// The open side, which the mouse is seen through, and what is before the mouse.
pub fn draw_in_front(canvas: &mut Canvas, wheel: &Wheel) {
    wheel.rungs(canvas, true);
    wheel.hoop(canvas, -wheel.back * HALF_WIDTH);
}
