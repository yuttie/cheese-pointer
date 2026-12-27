//! The camera that looks down on the mouse at an angle.
//!
//! The mouse lives on a flat ground with x to the right, y towards the viewer
//! and z up. The projection is parallel, so a sphere is a circle wherever it is
//! and the size of the mouse does not depend on its place on the screen.

use glam::{Vec2, Vec3};

/// Sine and cosine of the camera's elevation above the ground, 48 degrees.
/// Lower would show more of the face but hide the nose behind the head when the
/// mouse runs away from the viewer, and the nose is what the user points with.
const SIN: f32 = 0.743_144_8;
const COS: f32 = 0.669_130_6;

/// Points from the scene to the camera.
pub const TO_VIEWER: Vec3 = Vec3::new(0.0, COS, SIN);

pub fn project(point: Vec3) -> Vec2 {
    Vec2::new(point.x, point.y * SIN - point.z * COS)
}

/// The place on the ground that is seen at a place on the screen.
pub fn to_ground(screen: Vec2) -> Vec2 {
    Vec2::new(screen.x, screen.y / SIN)
}

pub fn to_screen(ground: Vec2) -> Vec2 {
    project(ground.extend(0.0))
}

/// The point at another height that is seen at the same place on the screen.
pub fn seen_at(point: Vec3, height: f32) -> Vec3 {
    let y = point.y + (height - point.z) * COS / SIN;
    Vec3::new(point.x, y, height)
}

/// Larger is closer to the viewer.
pub fn nearness(point: Vec3) -> f32 {
    point.dot(TO_VIEWER)
}

/// How high above the ground something is that is seen at `y` on the screen
/// and is so near to the viewer.
pub fn height(y: f32, nearness: f32) -> f32 {
    nearness * SIN - y * COS
}

/// The point that is seen at a place on the screen and is so near to the viewer.
pub fn unproject(screen: Vec2, nearness: f32) -> Vec3 {
    let y = screen.y * SIN + nearness * COS;
    Vec3::new(screen.x, y, height(screen.y, nearness))
}
