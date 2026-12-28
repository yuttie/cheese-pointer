//! Draws a [`Pet`] into a pixel buffer.
//!
//! The mouse is a small 3D model of bones and flesh, seen by the
//! [`camera`](crate::camera) and drawn by [`sculpt`]. What surrounds it, such
//! as its wheel and shadow, is made of flat vector shapes. There are no image
//! assets, so everything is sharp at any scale.
//!
//! Models are built at size 1.0 around the ground below the nose.

mod bones;
mod canvas;
mod cheese;
mod mouse;
mod sculpt;
mod wheel;

use crate::camera::project;
use crate::pet::{ParticleKind, Pet, smooth};
use canvas::Canvas;
use glam::{Vec2, Vec3};
use std::str::FromStr;
use tiny_skia::{Color, PixmapMut, Transform};
pub use wheel::WheelColors;

/// All the colours that the user can choose.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    pub coat: Coat,
    pub wheel: WheelColors,
}

/// The colours of one animal, all derived from its fur.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coat {
    fur: Color,
    belly: Color,
    outline: Color,
    skin: Color,
}

impl Coat {
    pub fn from_fur(r: u8, g: u8, b: u8) -> Self {
        Self::from_color(rgb(r, g, b))
    }

    fn from_color(fur: Color) -> Self {
        // The outline has to separate the fur from a background of any colour,
        // so dark fur gets a light one.
        let outline = if brightness(fur) > 0.35 {
            mix(fur, rgb(38, 28, 40), 0.78)
        } else {
            mix(fur, Color::WHITE, 0.62)
        };
        Self {
            fur,
            belly: mix(fur, Color::WHITE, 0.6),
            outline,
            skin: rgb(244, 168, 176),
        }
    }
}

impl Default for Coat {
    fn default() -> Self {
        Self::from_fur(0xbc, 0xb8, 0xc6)
    }
}

impl FromStr for Coat {
    type Err = String;

    fn from_str(name: &str) -> Result<Self, String> {
        let hex = match name {
            "gray" | "grey" => "#bcb8c6",
            "white" => "#f6f1ea",
            "brown" => "#b0835a",
            "black" => "#3a3740",
            "cream" => "#ecd2a4",
            other => other,
        };
        from_hex(hex).map(Self::from_color).ok_or_else(|| {
            format!("`{name}` is not gray, white, brown, black, cream or a #rrggbb colour")
        })
    }
}

const CHEESE: Color = rgb(255, 205, 74);
const CHEESE_EDGE: Color = rgb(150, 96, 20);
const EYE: Color = rgb(30, 22, 30);
const INK: Color = rgb(52, 44, 66);

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    // SAFETY: a u8 divided by 255 is within 0..=1.
    unsafe { Color::from_rgba_unchecked(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0) }
}

fn from_hex(text: &str) -> Option<Color> {
    let hex = text.strip_prefix('#')?;
    let valid = hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit());
    let value = valid.then(|| u32::from_str_radix(hex, 16).ok()).flatten()?;
    let [_, r, g, b] = value.to_be_bytes();
    Some(rgb(r, g, b))
}

/// From 0 to 1, as the eye sees it.
fn brightness(color: Color) -> f32 {
    0.299 * color.red() + 0.587 * color.green() + 0.114 * color.blue()
}

fn fade(mut color: Color, alpha: f32) -> Color {
    color.apply_opacity(alpha.clamp(0.0, 1.0));
    color
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    let blend = |a: f32, b: f32| (a + (b - a) * t).clamp(0.0, 1.0);
    Color::from_rgba(
        blend(a.red(), b.red()),
        blend(a.green(), b.green()),
        blend(a.blue(), b.blue()),
        1.0,
    )
    .expect("every channel is clamped")
}

/// Clears `target` and draws the pet into it. `origin` is the logical position
/// of the buffer's top left corner, and `scale` its pixels per logical pixel.
pub fn draw(pet: &Pet, look: &Look, target: &mut PixmapMut, origin: Vec2, scale: f32) {
    target.fill(Color::TRANSPARENT);
    let size = pet.settings().size;
    let pose = pet.pose();
    let model = mouse::Model::new(pet, &pose);

    // The tip of the nose has to end up exactly where the user points.
    let hot_spot = project(model.nose);
    let tip = pet.tip() - origin;
    let view = Transform::from_translate(-hot_spot.x, -hot_spot.y)
        .post_scale(size * scale, size * scale)
        .post_translate(tip.x * scale, tip.y * scale);
    let extent = Vec2::new(target.width() as f32, target.height() as f32) / scale;
    let edges = Edges {
        low: hot_spot - tip / size,
        high: hot_spot + (extent - tip) / size,
    };
    let mut canvas = Canvas::new(target, view);

    if pose.wheel > 0.0 {
        wheel::draw_behind(&mut canvas, &model.wheel, &look.wheel);
    }
    model.draw(&mut canvas, &look.coat, &pose);
    if pose.wheel > 0.0 {
        wheel::draw_in_front(&mut canvas, &model.wheel, &look.wheel);
    }
    particles(&mut canvas, pet, &edges);
}

/// How far the cheese reaches from the point that it marks, at size 1.0.
const CHEESE_REACH: f32 = 34.0;

/// How far from the cursor [`draw_cheese`] may draw, in logical pixels.
pub fn cheese_reach(pet: &Pet) -> f32 {
    CHEESE_REACH * pet.settings().size
}

/// Clears `target` and draws the cheese into it whose tip is `at` the cursor. The
/// rest is as for [`draw`].
pub fn draw_cheese(pet: &Pet, at: Vec2, target: &mut PixmapMut, origin: Vec2, scale: f32) {
    target.fill(Color::TRANSPARENT);
    let size = pet.settings().size * scale;
    let at = (at - origin) * scale;
    let view = Transform::from_scale(size, size).post_translate(at.x, at.y);
    cheese::draw(&mut Canvas::new(target, view));
}

/// The part of the scene that is within the buffer.
struct Edges {
    low: Vec2,
    high: Vec2,
}

fn particles(canvas: &mut Canvas, pet: &Pet, edges: &Edges) {
    let size = pet.settings().size;
    for particle in pet.particles() {
        let at = project((particle.at - pet.nose.extend(0.0)) / size);
        let r = particle.radius / size;
        // A fast mouse leaves its crumbs behind, and the buffer moves with the
        // mouse; fade out before the edge would cut the particle off.
        let room = (at - edges.low).min(edges.high - at).min_element() - 2.0 * r;
        let alpha = (room / 12.0).clamp(0.0, 1.0) * (1.0 - particle.progress());
        if alpha <= 0.0 {
            continue;
        }
        match particle.kind {
            ParticleKind::Crumb => {
                // They would hide the cheese that is being eaten otherwise.
                let r = r * smooth(4.0 * particle.progress());
                canvas.dot(at, r + 0.7, fade(CHEESE_EDGE, alpha));
                canvas.dot(at, r, fade(CHEESE, alpha));
            },
            ParticleKind::Z => {
                let corner = |x: f32, y: f32| at + Vec2::new(x, y) * r;
                let z = [
                    corner(-1.0, -1.0),
                    corner(1.0, -1.0),
                    corner(-1.0, 1.0),
                    corner(1.0, 1.0),
                ];
                canvas.line(&z, 3.6, fade(Color::WHITE, alpha));
                canvas.line(&z, 1.6, fade(INK, alpha));
            },
        }
    }
}

/// A direction on the ground and the one to its right hand, for placing the
/// parts of something that faces that way.
#[derive(Clone, Copy)]
struct Facing {
    at: Vec2,
    forward: Vec2,
}

impl Facing {
    /// `ahead` and `side` along the ground, and `up`.
    fn point(&self, ahead: f32, side: f32, up: f32) -> Vec3 {
        (self.at + self.direction(ahead, side)).extend(up)
    }

    fn direction(&self, ahead: f32, side: f32) -> Vec2 {
        self.forward * ahead + self.forward.perp() * side
    }

    /// The reverse: how far ahead and to the side that is.
    fn seen(&self, way: Vec2) -> Vec2 {
        Vec2::new(self.forward.dot(way), self.forward.perp().dot(way))
    }
}

#[cfg(test)]
mod tests;
