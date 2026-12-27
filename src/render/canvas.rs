//! Flat vector shapes.

use super::sculpt::Sculpt;
use crate::camera::project;
use glam::{Vec2, Vec3};
use std::f32::consts::{FRAC_PI_2, TAU};
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, PixmapMut, Stroke, Transform,
};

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

    pub fn sculpt(&mut self, sculpt: &Sculpt) {
        sculpt.render(self.target, self.view);
    }

    pub fn line(&mut self, points: &[Vec2], width: f32, color: Color) {
        self.stroke(&polyline(points, false), width, color);
    }

    pub fn dot(&mut self, at: Vec2, r: f32, color: Color) {
        if let Some(circle) = PathBuilder::from_circle(at.x, at.y, r) {
            self.fill(&circle, color);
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
