//! Draws a [`Pet`] into a pixel buffer.
//!
//! Every shape is defined at size 1.0 in a local frame that looks along +x, and
//! is placed by a transform; there are no image assets.

use crate::pet::{Particle, ParticleKind, Pet, Pose, TAIL_JOINTS};
use glam::Vec2;
use std::str::FromStr;
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, PixmapMut, Stroke, Transform,
};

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
            mix(fur, Color::from_rgba8(38, 28, 40, 255), 0.78)
        } else {
            mix(fur, Color::WHITE, 0.62)
        };
        let eye = if light > 0.35 {
            Color::from_rgba8(30, 22, 30, 255)
        } else {
            Color::from_rgba8(250, 240, 225, 255)
        };
        Self {
            fur,
            outline,
            skin: Color::from_rgba8(244, 168, 176, 255),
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

/// Clears `target` and draws the pet into it. `origin` is the logical position
/// of the buffer's top left corner, and `scale` its pixels per logical pixel.
pub fn draw(pet: &Pet, coat: &Coat, target: &mut PixmapMut, origin: Vec2, scale: f32) {
    target.fill(Color::TRANSPARENT);
    let size = pet.settings().size;
    let extent = Vec2::new(target.width() as f32, target.height() as f32) / scale;
    let mut canvas = Canvas {
        target,
        view: Transform::from_translate(-origin.x, -origin.y).post_scale(scale, scale),
        size,
        coat: *coat,
    };
    let pose = pet.pose();

    let head = Frame::new(pet.nose, pet.nose - pet.neck);
    let body = Frame::new(pet.neck, pet.neck - pet.rump);

    for particle in pet
        .particles()
        .iter()
        .filter(|p| p.kind == ParticleKind::Dust)
    {
        canvas.particle(particle, origin, extent);
    }
    canvas.shadow(&body);
    canvas.tail(&pet.tail);
    canvas.feet(&body, &pose);
    canvas.body(&body, &pose);
    if pose.carrying {
        canvas.cheese(&head);
    }
    canvas.head(&head, &pose);
    if pose.squeaking {
        canvas.squeak(&head, &pose);
    }
    if pose.startle > 0.0 {
        canvas.startle(&head, &pose);
    }
    for particle in pet
        .particles()
        .iter()
        .filter(|p| p.kind != ParticleKind::Dust)
    {
        canvas.particle(particle, origin, extent);
    }
}

/// A local coordinate system: an origin and the direction of its x axis.
struct Frame {
    at: Vec2,
    forward: Vec2,
}

impl Frame {
    fn new(at: Vec2, forward: Vec2) -> Self {
        Self {
            at,
            forward: forward.normalize_or(Vec2::NEG_Y),
        }
    }
}

struct Canvas<'a, 'b> {
    target: &'a mut PixmapMut<'b>,
    view: Transform,
    size: f32,
    coat: Coat,
}

impl Canvas<'_, '_> {
    fn place(&self, frame: &Frame) -> Transform {
        let (f, s) = (frame.forward, self.size);
        Transform::from_row(f.x * s, f.y * s, -f.y * s, f.x * s, frame.at.x, frame.at.y)
            .post_concat(self.view)
    }

    fn fill(&mut self, path: &Path, color: Color, at: Transform) {
        self.target
            .fill_path(path, &paint(color), FillRule::Winding, at, None);
    }

    fn line(&mut self, path: &Path, color: Color, width: f32, at: Transform) {
        let stroke = Stroke {
            width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        self.target
            .stroke_path(path, &paint(color), &stroke, at, None);
    }

    fn outlined(&mut self, path: &Path, color: Color, at: Transform) {
        let outline = self.coat.outline;
        self.line(path, outline, 2.4, at);
        self.fill(path, color, at);
    }

    fn shadow(&mut self, body: &Frame) {
        let at = self.place(body).post_translate(0.0, 2.6 * self.size);
        let path = ellipse(-11.0, 0.0, 19.0, 11.5);
        self.fill(&path, fade(Color::BLACK, 0.16), at);
    }

    fn tail(&mut self, joints: &[Vec2; TAIL_JOINTS]) {
        let (view, s) = (self.view, self.size);
        let width = |i: usize| (3.2 - 2.0 * i as f32 / TAIL_JOINTS as f32) * s;
        // Curve from the middle of one segment to the middle of the next, with
        // the joint between them as the control point. Outline first, all the
        // way, so that the pieces do not show.
        let last = TAIL_JOINTS - 1;
        for (extra, color) in [(2.0 * s, self.coat.outline), (0.0, self.coat.skin)] {
            for i in 0..last {
                let from = if i == 0 {
                    joints[0]
                } else {
                    joints[i - 1].midpoint(joints[i])
                };
                let to = if i == last - 1 {
                    joints[last]
                } else {
                    joints[i].midpoint(joints[i + 1])
                };
                let mut b = PathBuilder::new();
                b.move_to(from.x, from.y);
                b.quad_to(joints[i].x, joints[i].y, to.x, to.y);
                self.line(&finish(b), color, width(i) + extra, view);
            }
        }
    }

    fn feet(&mut self, body: &Frame, pose: &Pose) {
        let at = self.place(body);
        let tucked = 1.0 - pose.curl;
        // Diagonal pairs move together, as in a trot.
        for (x, side, phase) in [
            (1.0, 1.0, 0.0),
            (1.0, -1.0, std::f32::consts::PI),
            (-19.0, 1.0, std::f32::consts::PI),
            (-19.0, -1.0, 0.0),
        ] {
            if pose.grooming && x > 0.0 {
                continue;
            }
            let swing = (pose.gait + phase).sin() * 4.2 * pose.stride;
            let spread = 6.0 + 3.4 * tucked;
            let foot = ellipse(x + swing, side * spread, 3.5, 2.1);
            self.outlined(&foot, self.coat.skin, at);
        }
    }

    fn body(&mut self, body: &Frame, pose: &Pose) {
        let breath = 1.0 + 0.025 * (pose.clock * 2.4).sin() * (1.0 + pose.curl);
        let at = self.place(body).pre_scale(1.0, breath);
        let path = symmetric(
            (6.0, 0.0),
            &[
                [(6.0, 6.0), (-4.0, 10.0), (-14.0, 10.4)],
                [(-23.0, 10.4), (-28.5, 6.0), (-28.5, 0.0)],
            ],
        );
        self.outlined(&path, self.coat.fur, at);
        let sheen = ellipse(-13.0, 0.0, 9.5, 4.6);
        self.fill(&sheen, fade(Color::WHITE, 0.13), at);
    }

    fn head(&mut self, head: &Frame, pose: &Pose) {
        // Scaling about the nose keeps its tip in place, which matters because
        // that is the point the user aims with.
        let bite = 1.0 + 0.16 * pose.chomp + 0.1 * pose.startle;
        let sniff = 1.0 + 0.02 * (pose.clock * 11.0).sin() * (1.0 - pose.curl);
        let at = self.place(head).pre_scale(bite, bite * sniff);

        for side in [-1.0f32, 1.0] {
            let twitch = 0.5 * (pose.clock * 1.3 + side).sin().powi(9);
            let x = -15.2 - 3.0 * pose.ears_back + twitch;
            let y = side * (7.4 - 1.8 * pose.ears_back);
            self.outlined(&ellipse(x, y, 5.3, 5.5), self.coat.fur, at);
            self.fill(&ellipse(x + 0.5, y, 3.4, 3.6), self.coat.skin, at);
        }

        let path = symmetric(
            (-0.6, 0.0),
            &[
                [(-0.6, 2.4), (-4.5, 4.6), (-8.0, 6.0)],
                [(-12.0, 7.6), (-19.5, 7.4), (-20.0, 0.0)],
            ],
        );
        self.outlined(&path, self.coat.fur, at);

        for side in [-1.0f32, 1.0] {
            let sweep = 0.8 * (pose.clock * 11.0).sin() * (1.0 - pose.curl);
            for (x, y) in [(-1.5, 8.6), (-5.5, 9.6)] {
                let whisker = polyline(&[(-3.4, side * 2.4), (x + sweep, side * y)]);
                self.line(&whisker, fade(self.coat.outline, 0.75), 0.6, at);
            }
            if pose.eyes_shut {
                let lid = polyline(&[(-9.6, side * 3.1), (-8.2, side * 3.9), (-6.6, side * 3.3)]);
                self.line(&lid, self.coat.eye, 1.0, at);
            } else {
                let wide = 1.0 + 0.45 * pose.startle;
                let eye = ellipse(-8.0, side * 3.5, 1.7 * wide, 1.5 * wide);
                self.fill(&eye, self.coat.eye, at);
                let glint = ellipse(-7.4, side * 3.5 - 0.5, 0.5, 0.5);
                self.fill(&glint, Color::WHITE, at);
            }
        }

        if pose.grooming {
            for side in [-1.0f32, 1.0] {
                let rub = (pose.clock * 15.0 + side).sin() * 1.8;
                let paw = ellipse(-4.6 + rub, side * 3.4, 2.7, 1.8);
                self.outlined(&paw, self.coat.skin, at);
            }
        }
        // The tip of the nose sits at the origin: this is the hot spot.
        self.outlined(&ellipse(-1.8, 0.0, 1.8, 1.7), self.coat.skin, at);
    }

    fn cheese(&mut self, head: &Frame) {
        let at = self.place(head);
        let wedge = polygon(&[(-4.0, -8.0), (-4.0, 8.0), (6.5, 3.6), (6.5, -2.2)]);
        self.line(&wedge, CHEESE_EDGE, 2.2, at);
        self.fill(&wedge, CHEESE, at);
        for (x, y, r) in [(1.5, 4.2, 1.5), (3.6, -0.4, 1.2), (-0.6, -4.8, 1.3)] {
            self.fill(&ellipse(x, y, r, r), fade(CHEESE_EDGE, 0.5), at);
        }
    }

    fn squeak(&mut self, head: &Frame, pose: &Pose) {
        let at = self.place(head);
        let ink = fade(INK, 1.0 - pose.squeak);
        let halo = fade(Color::WHITE, 1.0 - pose.squeak);
        for angle in [-0.7f32, 0.0, 0.7] {
            let (sin, cos) = angle.sin_cos();
            let (near, far) = (5.0 + 5.0 * pose.squeak, 9.0 + 7.0 * pose.squeak);
            let ray = polyline(&[(cos * near, sin * near), (cos * far, sin * far)]);
            self.line(&ray, halo, 3.4, at);
            self.line(&ray, ink, 1.6, at);
        }
    }

    fn startle(&mut self, head: &Frame, pose: &Pose) {
        // An upright exclamation mark, whichever way the mouse faces.
        let up = Frame {
            at: head.at - head.forward * 12.0 * self.size,
            forward: Vec2::X,
        };
        let lift = -17.0 - 5.0 * (1.0 - pose.startle);
        let at = self.place(&up).pre_translate(0.0, lift);
        let alpha = (pose.startle * 2.0).min(1.0);
        for (width, color) in [(5.0, Color::WHITE), (2.8, rgb(232, 84, 72))] {
            for mark in [
                polyline(&[(0.0, -9.0), (0.0, -3.0)]),
                polyline(&[(0.0, 1.6), (0.0, 1.7)]),
            ] {
                self.line(&mark, fade(color, alpha), width, at);
            }
        }
    }

    fn particle(&mut self, particle: &Particle, origin: Vec2, extent: Vec2) {
        // A fast mouse leaves its dust behind, and the buffer moves with the
        // mouse; fade out before the edge would cut the particle off.
        let from_edge = (particle.at - origin).min(origin + extent - particle.at);
        let room = (from_edge.min_element() - particle.radius) / (12.0 * self.size);
        let alpha = room.clamp(0.0, 1.0) * (1.0 - particle.progress());
        if alpha <= 0.0 {
            return;
        }
        let (p, r, view, s) = (particle.at, particle.radius, self.view, self.size);
        match particle.kind {
            ParticleKind::Crumb => {
                let crumb = ellipse(p.x, p.y, r, r);
                self.line(&crumb, fade(CHEESE_EDGE, alpha), 1.4 * s, view);
                self.fill(&crumb, fade(CHEESE, alpha), view);
            },
            ParticleKind::Dust => {
                let r = r * (1.0 + particle.progress());
                self.fill(&ellipse(p.x, p.y, r, r), fade(DUST, alpha * 0.7), view);
            },
            ParticleKind::Z => {
                let z = polyline(&[
                    (p.x - r, p.y - r),
                    (p.x + r, p.y - r),
                    (p.x - r, p.y + r),
                    (p.x + r, p.y + r),
                ]);
                self.line(&z, fade(Color::WHITE, alpha), 3.6 * s, view);
                self.line(&z, fade(INK, alpha), 1.6 * s, view);
            },
        }
    }
}

fn paint(color: Color) -> Paint<'static> {
    let mut paint = Paint {
        anti_alias: true,
        ..Paint::default()
    };
    paint.set_color(color);
    paint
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

fn finish(builder: PathBuilder) -> Path {
    builder.finish().expect("the path has points, all finite")
}

fn ellipse(x: f32, y: f32, rx: f32, ry: f32) -> Path {
    // The distance of the control points that best approximates a quarter turn.
    const K: f32 = 0.552_284_8;
    let mut b = PathBuilder::new();
    b.move_to(x + rx, y);
    b.cubic_to(x + rx, y + ry * K, x + rx * K, y + ry, x, y + ry);
    b.cubic_to(x - rx * K, y + ry, x - rx, y + ry * K, x - rx, y);
    b.cubic_to(x - rx, y - ry * K, x - rx * K, y - ry, x, y - ry);
    b.cubic_to(x + rx * K, y - ry, x + rx, y - ry * K, x + rx, y);
    b.close();
    finish(b)
}

fn trace(points: &[(f32, f32)]) -> PathBuilder {
    let mut b = PathBuilder::new();
    b.move_to(points[0].0, points[0].1);
    for (x, y) in &points[1..] {
        b.line_to(*x, *y);
    }
    b
}

fn polyline(points: &[(f32, f32)]) -> Path {
    finish(trace(points))
}

fn polygon(points: &[(f32, f32)]) -> Path {
    let mut b = trace(points);
    b.close();
    finish(b)
}

/// A closed shape from one half of its outline, given as cubic curves from the
/// front to the back, mirrored across the x axis.
fn symmetric(start: (f32, f32), half: &[[(f32, f32); 3]]) -> Path {
    let mut b = PathBuilder::new();
    b.move_to(start.0, start.1);
    for [c1, c2, end] in half {
        b.cubic_to(c1.0, c1.1, c2.0, c2.1, end.0, end.1);
    }
    for (i, [c1, c2, _]) in half.iter().enumerate().rev() {
        let end = if i == 0 { start } else { half[i - 1][2] };
        b.cubic_to(c2.0, -c2.1, c1.0, -c1.1, end.0, -end.1);
    }
    b.close();
    finish(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pet::Settings;
    use tiny_skia::Pixmap;

    #[test]
    fn coats_are_parsed_by_name_and_by_hex() {
        assert_eq!("gray".parse(), Ok(Coat::default()));
        assert_eq!("#ff8000".parse(), Ok(Coat::from_fur(255, 128, 0)));
        for bad in ["", "plaid", "#fff", "#gggggg", "ff8000", "#+12345"] {
            assert!(bad.parse::<Coat>().is_err(), "{bad} was accepted");
        }
    }

    #[test]
    fn the_drawing_fits_the_reach_and_starts_at_the_nose() {
        let settings = Settings {
            size: 1.5,
            ..Settings::default()
        };
        let pet = Pet::new(settings, Vec2::new(300.0, 300.0));
        let reach = Pet::reach(&settings).ceil();
        let origin = pet.nose() - Vec2::splat(reach);
        let mut pixmap = Pixmap::new(2 * reach as u32, 2 * reach as u32).unwrap();
        draw(&pet, &Coat::default(), &mut pixmap.as_mut(), origin, 1.0);

        let alpha = |x: u32, y: u32| pixmap.pixel(x, y).unwrap().alpha();
        let (w, h) = (pixmap.width(), pixmap.height());
        assert!((0..w).all(|x| alpha(x, 0) == 0 && alpha(x, h - 1) == 0));
        assert!((0..h).all(|y| alpha(0, y) == 0 && alpha(w - 1, y) == 0));

        // The pet faces the upper left: ink right behind the nose, and nothing
        // a few pixels in front of it.
        let c = reach as u32;
        assert_eq!(alpha(c + 2, c + 3), 255);
        assert_eq!(alpha(c - 4, c - 5), 0);
    }
}
