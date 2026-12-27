//! The piece of cheese that stands in for the cursor.

use super::canvas::{Canvas, disc, polyline};
use super::{CHEESE, CHEESE_EDGE, fade, mix, rgb};
use crate::camera::project;
use glam::{Vec2, Vec3};
use tiny_skia::Color;

const RIND: Color = rgb(240, 150, 52);
const HEIGHT: f32 = 7.5;
/// The top as seen from above, clockwise from the sharp corner. That one is at the
/// upper left on the screen, like the tip of an ordinary cursor.
const TOP: [Vec2; 6] = [
    Vec2::new(0.0, 0.0),
    Vec2::new(20.0, 7.5),
    Vec2::new(21.5, 13.5),
    Vec2::new(19.0, 19.5),
    Vec2::new(14.5, 23.5),
    Vec2::new(8.0, 25.5),
];
/// Where they are on the top, and their radii.
const HOLES: [(Vec2, f32); 3] = [
    (Vec2::new(8.3, 8.6), 1.9),
    (Vec2::new(15.6, 11.3), 2.4),
    (Vec2::new(10.6, 18.3), 2.7),
];
const OUTLINE: f32 = 2.6;

/// Draws it with its tip at the origin, where the user points.
pub fn draw(canvas: &mut Canvas) {
    // The outline goes around the tip, and it is the outline that has to be there.
    let tip = Vec2::ONE.normalize() * OUTLINE / 2.0;
    let place = |at: Vec2, up: f32| at.extend(up - HEIGHT);
    let seen = |at: Vec2, up: f32| project(place(at, up)) + tip;
    let top = TOP.map(|at| seen(at, HEIGHT));
    let foot = TOP.map(|at| seen(at, 0.0));

    // What can be seen from the front: the cut on the left, and the rind from its
    // rightmost corner on.
    let cut = [top[5], top[0], foot[0], foot[5]];
    let rind: Vec<Vec2> = (top[2..].iter().copied())
        .chain(foot[2..].iter().rev().copied())
        .collect();

    let shadow = foot.map(|at| at + Vec2::new(1.5, 1.5));
    for (width, alpha) in [(5.0, 0.07), (2.5, 0.1)] {
        let shadow = polyline(&shadow, true);
        canvas.stroke(&shadow, width, fade(Color::BLACK, alpha));
        canvas.fill(&shadow, fade(Color::BLACK, alpha));
    }
    let [top, cut, rind] = [&top[..], &cut[..], &rind[..]].map(|points| polyline(points, true));
    for part in [&cut, &rind, &top] {
        canvas.stroke(part, OUTLINE, CHEESE_EDGE);
    }
    canvas.fill(&cut, mix(CHEESE, CHEESE_EDGE, 0.24));
    canvas.fill(&rind, RIND);
    canvas.fill(&top, CHEESE);

    let shade = mix(CHEESE, CHEESE_EDGE, 0.45);
    let light = mix(CHEESE, Color::WHITE, 0.55);
    let mut hole = |at: Vec3, u: Vec3, v: Vec3| {
        // The lower edge catches the light.
        let lower = disc(at + Vec3::Y * 0.7, u, v);
        canvas.fill(&shifted(lower, tip), light);
        canvas.fill(&shifted(disc(at, u, v), tip), shade);
    };
    for (at, r) in HOLES {
        hole(place(at, HEIGHT), Vec3::X * r, Vec3::Y * r);
    }
    let along = (TOP[5] - TOP[0]).normalize().extend(0.0);
    hole(place(TOP[5] * 0.62, 3.6), along * 2.0, Vec3::Z * 1.7);
}

fn shifted(path: tiny_skia::Path, by: Vec2) -> tiny_skia::Path {
    path.transform(tiny_skia::Transform::from_translate(by.x, by.y))
        .expect("moving a path keeps it finite")
}
