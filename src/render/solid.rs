//! Drawing primitives that make flat vector shapes look solid.

use super::mix;
use crate::camera::{TO_VIEWER, project};
use glam::{Vec2, Vec3};
use std::f32::consts::{FRAC_PI_2, TAU};
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, PixmapMut, Stroke, Transform,
};

pub const OUTLINE: f32 = 1.1;

/// Where light falls on a ball, as seen on the screen: from the upper left.
const LIGHT: Vec2 = Vec2::new(-0.42, -0.78);
/// How many shades there are between the dark and the light side.
const SHADES: usize = 9;

#[derive(Clone, Copy, Debug)]
pub struct Ball {
    pub at: Vec3,
    pub r: f32,
}

impl Ball {
    pub fn new(at: Vec3, r: f32) -> Self {
        Self { at, r }
    }

    fn circle(&self) -> Circle {
        Circle {
            at: project(self.at),
            r: self.r,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Circle {
    at: Vec2,
    r: f32,
}

pub struct Canvas<'a, 'b> {
    target: &'a mut PixmapMut<'b>,
    view: Transform,
}

impl<'a, 'b> Canvas<'a, 'b> {
    pub fn new(target: &'a mut PixmapMut<'b>, view: Transform) -> Self {
        Self { target, view }
    }

    pub fn fill(&mut self, path: &Path, color: Color) {
        self.target
            .fill_path(path, &paint(color), FillRule::Winding, self.view, None);
    }

    pub fn stroke(&mut self, path: &Path, width: f32, color: Color) {
        let stroke = Stroke {
            width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        self.target
            .stroke_path(path, &paint(color), &stroke, self.view, None);
    }

    pub fn line(&mut self, points: &[Vec2], width: f32, color: Color) {
        self.stroke(&polyline(points, false), width, color);
    }

    pub fn dot(&mut self, at: Vec2, r: f32, color: Color) {
        self.fill(&hull(Circle { at, r }, Circle { at, r }), color);
    }

    /// A skin pulled tight over a row of balls, lit from the upper left.
    pub fn solid(&mut self, balls: &[Ball], color: Color, outline: Color) {
        let circles: Vec<_> = balls.iter().map(Ball::circle).collect();
        self.hulls(&circles, outline, |c| Circle {
            r: c.r + OUTLINE,
            ..c
        });
        self.soft(balls, color);
    }

    /// The same without an outline, for markings.
    pub fn soft(&mut self, balls: &[Ball], color: Color) {
        let circles: Vec<_> = balls.iter().map(Ball::circle).collect();
        // Paint ever smaller copies of the shape, ever closer to the light. The
        // shades follow the form, whatever it is, and need no clipping.
        let dark = mix(color, Color::from_rgba8(74, 40, 88, 255), 0.26);
        let light = mix(color, Color::WHITE, 0.42);
        for i in 0..SHADES {
            let t = i as f32 / (SHADES - 1) as f32;
            let shade = if t < 0.5 {
                mix(dark, color, t * 2.0)
            } else {
                mix(color, light, t * 2.0 - 1.0)
            };
            self.hulls(&circles, shade, |c| Circle {
                at: c.at + LIGHT * c.r * 0.52 * t,
                r: c.r * (1.0 - 0.8 * t),
            });
        }
    }

    fn hulls(&mut self, circles: &[Circle], color: Color, change: impl Fn(Circle) -> Circle) {
        match circles {
            [only] => self.fill(&hull(change(*only), change(*only)), color),
            _ => {
                for pair in circles.windows(2) {
                    self.fill(&hull(change(pair[0]), change(pair[1])), color);
                }
            },
        }
    }

    /// The outline and the flat colour of a solid whose faces are flat and
    /// given with their normals; only those that face the viewer are drawn.
    pub fn faces(&mut self, faces: &[(Vec<Vec3>, Vec3)], color: Color, edge: Color) {
        let seen: Vec<_> = faces
            .iter()
            .filter(|(_, normal)| normal.dot(TO_VIEWER) > 0.0)
            .map(|(corners, normal)| {
                let corners: Vec<_> = corners.iter().map(|c| project(*c)).collect();
                (polyline(&corners, true), normal)
            })
            .collect();
        for (path, _) in &seen {
            self.stroke(path, 2.0 * OUTLINE, edge);
        }
        for (path, normal) in seen {
            self.fill(&path, mix(edge, color, 0.62 + 0.38 * normal.z));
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

pub fn finish(builder: PathBuilder) -> Path {
    builder.finish().expect("the path has points, all finite")
}

pub fn polyline(points: &[Vec2], close: bool) -> Path {
    let mut b = PathBuilder::new();
    b.move_to(points[0].x, points[0].y);
    for p in &points[1..] {
        b.line_to(p.x, p.y);
    }
    if close {
        b.close();
    }
    finish(b)
}

/// A flat disc or ring in space: `u` and `v` are two perpendicular radii.
pub fn disc(center: Vec3, u: Vec3, v: Vec3) -> Path {
    let place = |p: Vec2| project(center + u * p.x + v * p.y);
    let mut b = PathBuilder::new();
    let start = place(Vec2::X);
    b.move_to(start.x, start.y);
    arc(&mut b, 0.0, TAU, place);
    b.close();
    finish(b)
}

/// Two radii of a disc with the given normal.
pub fn radii(normal: Vec3, r: f32) -> (Vec3, Vec3) {
    let u = normal.any_orthonormal_vector();
    (u * r, normal.cross(u) * r)
}

/// The convex hull of two circles.
fn hull(a: Circle, b: Circle) -> Path {
    let between = b.at - a.at;
    let distance = between.length();
    let mut path = PathBuilder::new();
    let around = |c: Circle| move |p: Vec2| c.at + p * c.r;
    if distance <= (a.r - b.r).abs() + 1e-4 {
        let larger = around(if a.r > b.r { a } else { b });
        let start = larger(Vec2::X);
        path.move_to(start.x, start.y);
        arc(&mut path, 0.0, TAU, larger);
    } else {
        let direction = between.to_angle();
        // Where the common tangents touch, measured from the line to `b`.
        let touch = ((a.r - b.r) / distance).acos();
        let start = around(a)(Vec2::from_angle(direction + touch));
        path.move_to(start.x, start.y);
        arc(&mut path, direction + touch, TAU - 2.0 * touch, around(a));
        let corner = around(b)(Vec2::from_angle(direction - touch));
        path.line_to(corner.x, corner.y);
        arc(&mut path, direction - touch, 2.0 * touch, around(b));
    }
    path.close();
    finish(path)
}

/// Continues a path along the unit circle, as `place` maps it to the screen.
/// `place` has to be affine.
fn arc(path: &mut PathBuilder, from: f32, sweep: f32, place: impl Fn(Vec2) -> Vec2) {
    let pieces = (sweep / FRAC_PI_2).ceil().max(1.0);
    let step = sweep / pieces;
    let pull = 4.0 / 3.0 * (step / 4.0).tan();
    for i in 0..pieces as usize {
        let (p, q) = (
            Vec2::from_angle(from + step * i as f32),
            Vec2::from_angle(from + step * (i + 1) as f32),
        );
        let (c1, c2, end) = (
            place(p + p.perp() * pull),
            place(q - q.perp() * pull),
            place(q),
        );
        path.cubic_to(c1.x, c1.y, c2.x, c2.y, end.x, end.y);
    }
}
