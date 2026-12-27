//! The wheel that the mouse runs in while the user scrolls.

use super::canvas::{Canvas, disc};
use super::{Facing, brightness, fade, from_hex, mix, rgb};
use crate::camera::{nearness, project};
use crate::pet::{Build, Pose, WHEEL_RADIUS};
use glam::Vec3;
use std::f32::consts::TAU;
use tiny_skia::Color;

pub(super) const HALF_WIDTH: f32 = 11.0;
/// Between the wheel and the ground.
const GAP: f32 = 2.5;
const RUNGS: usize = 14;
const SPOKES: usize = 5;

/// The colours that have a name, each with the stand that goes with such a wheel.
const COLORS: [(&str, Color, &str); 10] = [
    ("orange", rgb(245, 146, 58), "teal"),
    ("blue", rgb(93, 173, 226), "red"),
    ("yellow", rgb(247, 203, 69), "blue"),
    ("mint", rgb(92, 201, 160), "pink"),
    ("pink", rgb(244, 143, 177), "purple"),
    ("purple", rgb(155, 131, 220), "yellow"),
    ("red", rgb(230, 90, 80), "white"),
    ("teal", rgb(74, 168, 168), "orange"),
    ("cream", rgb(246, 226, 184), "orange"),
    ("white", rgb(241, 241, 244), "red"),
];

/// The colours of the wheel, all derived from those of its frame and its stand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WheelColors {
    frame: Color,
    frame_edge: Color,
    rung: Color,
    stand: Color,
    stand_edge: Color,
}

impl WheelColors {
    /// Each is a name or `#rrggbb`. Without a frame, it is orange, and without a
    /// stand, it gets one that goes with the frame.
    pub fn new(frame: Option<&str>, stand: Option<&str>) -> Result<Self, String> {
        let frame = frame.unwrap_or("orange");
        let matching = COLORS.iter().find(|(name, ..)| *name == frame);
        let stand = stand.unwrap_or(matching.map_or("white", |(.., stand)| *stand));
        let (frame, stand) = (color(frame)?, color(stand)?);
        Ok(Self {
            frame,
            frame_edge: edge(frame),
            rung: mix(frame, Color::WHITE, 0.78),
            stand,
            stand_edge: edge(stand),
        })
    }
}

impl Default for WheelColors {
    fn default() -> Self {
        Self::new(None, None).expect("the default colours have names")
    }
}

fn color(text: &str) -> Result<Color, String> {
    let named = COLORS.iter().find(|(name, ..)| *name == text);
    named
        .map(|(_, color, _)| *color)
        .or_else(|| from_hex(text))
        .ok_or_else(|| {
            let names = COLORS.map(|(name, ..)| name).join(", ");
            format!("`{text}` is not {names} or a #rrggbb colour")
        })
}

/// The outline of something of this colour, darker but not duller. What is dark
/// itself gets a light one, or it could not be seen on a dark page.
fn edge(color: Color) -> Color {
    if brightness(color) < 0.2 {
        return mix(color, Color::WHITE, 0.62);
    }
    let deep = |channel: f32| 0.5 * channel * channel;
    let [r, g, b] = [color.red(), color.green(), color.blue()].map(deep);
    Color::from_rgba(r, g, b, 1.0).expect("every channel is below 1")
}

pub struct Wheel {
    /// On the ground below the hub, looking the way the mouse runs.
    base: Facing,
    /// How far that is behind the tip of the nose.
    behind_nose: f32,
    angle: f32,
    /// From 0 to 1 while it appears.
    presence: f32,
    /// Which side faces away from the viewer.
    back: f32,
}

impl Wheel {
    pub fn new(nose: Facing, build: &Build, pose: &Pose) -> Self {
        let behind_nose = (build.head + build.trunk) / 2.0 + 2.5;
        let mut forward = nose.forward;
        // The stroke of the rim has gaps when it is seen exactly edge-on.
        if forward.x.abs() < 0.01 {
            forward.x = 0.01 * pose.wheel_side;
        }
        Self {
            base: Facing {
                at: nose.at - nose.forward * behind_nose,
                forward,
            },
            behind_nose,
            angle: pose.wheel_angle,
            presence: pose.wheel,
            back: -pose.wheel_side,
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
        self.base.point(-r * sin, 0.0, GAP + WHEEL_RADIUS - r * cos)
    }

    /// A point given relative to the hub, in the wheel's plane. The wheel grows
    /// out of the ground as it appears.
    fn point(&self, ahead: f32, side: f32, up: f32) -> Vec3 {
        let grown = 0.7 + 0.3 * self.presence;
        self.base
            .point(ahead * grown, side, (GAP + WHEEL_RADIUS + up) * grown)
    }

    /// Where the stand holds the hub, or below that while there is no wheel.
    #[cfg(test)]
    pub fn stand(&self) -> Vec3 {
        let below = self.base.point(0.0, 0.0, 0.0);
        below.lerp(self.point(0.0, self.back * HALF_WIDTH, 0.0), self.presence)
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
    fn rungs(&self, canvas: &mut Canvas, colors: &WheelColors, in_front: bool) {
        let mouse = nearness(self.base.point(0.0, 0.0, 10.0));
        for i in 0..RUNGS {
            let angle = i as f32 / RUNGS as f32 * TAU;
            // Those that it stands on are a little closer than its middle.
            if (nearness(self.on_rim(angle, 0.0)) > mouse + 6.0) == in_front {
                let ends = [-HALF_WIDTH, HALF_WIDTH].map(|side| self.on_rim(angle, side));
                self.bar(canvas, ends, 1.5, colors.rung, colors.frame_edge);
            }
        }
    }

    fn hoop(&self, canvas: &mut Canvas, colors: &WheelColors, side: f32) {
        let rim = self.rim(side, WHEEL_RADIUS);
        canvas.stroke(&rim, 4.6, fade(colors.frame_edge, self.presence));
        canvas.stroke(&rim, 2.8, fade(colors.frame, self.presence));
        let shine = fade(Color::WHITE, 0.45 * self.presence);
        canvas.stroke(&self.rim(side, WHEEL_RADIUS + 0.5), 0.8, shine);
    }
}

/// Everything that the mouse is in front of.
pub fn draw_behind(canvas: &mut Canvas, wheel: &Wheel, colors: &WheelColors) {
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
        wheel.bar(canvas, [hub, foot], 3.0, colors.stand, colors.stand_edge);
    }
    wheel.hoop(canvas, colors, back);
    for i in 0..SPOKES {
        let end = wheel.on_rim(i as f32 / SPOKES as f32 * TAU, back);
        let middle = wheel.point(0.0, back, 0.0);
        wheel.bar(canvas, [middle, end], 1.4, colors.frame, colors.frame_edge);
    }
    let cap = project(wheel.point(0.0, back, 0.0));
    canvas.dot(cap, 4.0, fade(colors.stand_edge, wheel.presence));
    canvas.dot(cap, 3.0, fade(colors.stand, wheel.presence));
    wheel.rungs(canvas, colors, false);
}

/// The open side, which the mouse is seen through, and what is before the mouse.
pub fn draw_in_front(canvas: &mut Canvas, wheel: &Wheel, colors: &WheelColors) {
    wheel.rungs(canvas, colors, true);
    wheel.hoop(canvas, colors, -wheel.back * HALF_WIDTH);
}
