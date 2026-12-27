//! Draws a [`Pet`] into a pixel buffer.
//!
//! The mouse is a small 3D model made of balls, discs and lines, seen by the
//! [`camera`](crate::camera). As the projection is parallel, a ball is always a
//! circle, so the model can be drawn with sharp vector shapes at any scale:
//! there are neither image assets nor a 3D rasteriser.
//!
//! Models are built at size 1.0 around the ground below the nose.

mod mouse;
mod solid;
mod wheel;

use crate::camera::project;
use crate::pet::{ParticleKind, Pet};
use glam::{Vec2, Vec3};
use solid::Canvas;
use std::str::FromStr;
use tiny_skia::{Color, PixmapMut, Transform};

/// The colours of one animal, all derived from its fur.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coat {
    fur: Color,
    outline: Color,
    skin: Color,
    eye: Color,
}

impl Coat {
    pub fn from_fur(r: u8, g: u8, b: u8) -> Self {
        let fur = Color::from_rgba8(r, g, b, 255);
        let light = 0.299 * fur.red() + 0.587 * fur.green() + 0.114 * fur.blue();
        // The outline has to separate the fur from a background of any colour,
        // so dark fur gets a light one.
        let outline = if light > 0.35 {
            mix(fur, rgb(38, 28, 40), 0.78)
        } else {
            mix(fur, Color::WHITE, 0.62)
        };
        let eye = if light > 0.35 {
            rgb(30, 22, 30)
        } else {
            rgb(250, 240, 225)
        };
        Self {
            fur,
            outline,
            skin: rgb(244, 168, 176),
            eye,
        }
    }
}

impl Default for Coat {
    fn default() -> Self {
        Self::from_fur(0xa9, 0xa6, 0xb4)
    }
}

impl FromStr for Coat {
    type Err = String;

    fn from_str(name: &str) -> Result<Self, String> {
        let hex = match name {
            "gray" | "grey" => "a9a6b4",
            "white" => "f6f1ea",
            "brown" => "b0835a",
            "black" => "3a3740",
            "cream" => "ecd2a4",
            other => other.strip_prefix('#').unwrap_or(""),
        };
        let valid = hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit());
        let value = valid.then(|| u32::from_str_radix(hex, 16).ok()).flatten();
        let [_, r, g, b] = value
            .ok_or_else(|| {
                format!("`{name}` is not gray, white, brown, black, cream or a #rrggbb colour")
            })?
            .to_be_bytes();
        Ok(Self::from_fur(r, g, b))
    }
}

const CHEESE: Color = rgb(255, 205, 74);
const CHEESE_EDGE: Color = rgb(150, 96, 20);
const DUST: Color = rgb(214, 204, 190);
const INK: Color = rgb(52, 44, 66);

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    // SAFETY: a u8 divided by 255 is within 0..=1.
    unsafe { Color::from_rgba_unchecked(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0) }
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
pub fn draw(pet: &Pet, coat: &Coat, target: &mut PixmapMut, origin: Vec2, scale: f32) {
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

    particles(&mut canvas, pet, &edges, |kind| kind == ParticleKind::Dust);
    if pose.wheel > 0.0 {
        wheel::draw_behind(&mut canvas, &model.wheel);
    }
    model.draw(&mut canvas, coat, &pose);
    if pose.wheel > 0.0 {
        wheel::draw_in_front(&mut canvas, &model.wheel);
    }
    particles(&mut canvas, pet, &edges, |kind| kind != ParticleKind::Dust);
}

/// The part of the scene that is within the buffer.
struct Edges {
    low: Vec2,
    high: Vec2,
}

fn particles(canvas: &mut Canvas, pet: &Pet, edges: &Edges, wanted: fn(ParticleKind) -> bool) {
    let size = pet.settings().size;
    for particle in pet.particles().iter().filter(|p| wanted(p.kind)) {
        let at = project((particle.at - pet.nose.extend(0.0)) / size);
        let r = particle.radius / size;
        // A fast mouse leaves its dust behind, and the buffer moves with the
        // mouse; fade out before the edge would cut the particle off.
        let room = (at - edges.low).min(edges.high - at).min_element() - 2.0 * r;
        let alpha = (room / 12.0).clamp(0.0, 1.0) * (1.0 - particle.progress());
        if alpha <= 0.0 {
            continue;
        }
        match particle.kind {
            ParticleKind::Crumb => {
                canvas.dot(at, r + 0.7, fade(CHEESE_EDGE, alpha));
                canvas.dot(at, r, fade(CHEESE, alpha));
            },
            ParticleKind::Dust => {
                let r = r * (1.0 + particle.progress());
                canvas.dot(at, r, fade(DUST, alpha * 0.7));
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
}

#[cfg(test)]
mod tests;
