//! Turns soft, rounded bodies into pixels.
//!
//! A body is made of limbs: balls of changing size, swept along a line. As the
//! projection is parallel, the point of a limb that is seen at a place on the
//! screen has a closed form, so there is no need for a mesh. Limbs of the same
//! flesh melt into each other. Contours are drawn wherever one part is clearly
//! in front of another, and so vanish by themselves where parts join.

use crate::camera::{height, nearness, project, unproject};
use glam::{Vec2, Vec3, Vec3Swizzles};
use std::ops::Range;
use std::sync::Mutex;
use std::thread::Builder;
use tiny_skia::{Path, PathBuilder, PixmapMut, PremultipliedColorU8, Rect, Transform};

/// Red, green and blue from 0 to 1.
pub type Rgb = Vec3;

/// The width of the outer contour. Those inside are thinner.
const CONTOUR: f32 = 0.85;
const INNER_CONTOUR: f32 = 0.5;
/// How far a part has to be in front of another for a contour between them.
const CONTOUR_GAP: f32 = 0.9;

/// Where the light comes from on the screen: the upper left, before it.
const LIGHT: Vec3 = Vec3::new(-0.436, -0.545, 0.716);

#[derive(Clone, Copy, Debug)]
pub struct Ball {
    pub at: Vec3,
    pub r: f32,
    pub color: Rgb,
}

/// What a part is made of.
#[derive(Clone, Copy, Debug)]
pub struct Flesh {
    /// Parts with the same number melt into each other.
    pub id: u8,
    /// Over which distance they do.
    pub blend: f32,
    pub contour: Option<Rgb>,
}

/// A corner of a thin sheet that may differ between its two sides.
#[derive(Clone, Copy, Debug)]
pub struct Corner {
    pub at: Vec3,
    /// Of the front.
    pub normal: Vec3,
    pub front: Rgb,
    pub back: Rgb,
}

/// Colour that soaks into whatever flesh is within a limb.
#[derive(Clone, Copy, Debug)]
pub struct Tint {
    pub from: Ball,
    pub to: Ball,
    /// Over which distance it fades out.
    pub soft: f32,
    pub strength: f32,
    pub on: u8,
}

/// Collects the parts of a body; [`Sculpt::render`] draws them all.
#[derive(Default)]
pub struct Sculpt {
    limbs: Vec<(Vec<Piece>, Flesh)>,
    sheets: Vec<([Corner; 3], Flesh)>,
    /// Where curved sheets turn away from the viewer.
    folds: Vec<(Piece, Flesh)>,
    tints: Vec<Tint>,
}

impl Sculpt {
    /// A limb through a row of balls.
    pub fn limb(&mut self, balls: &[Ball], flesh: Flesh) {
        let pieces = match balls {
            [only] => vec![Piece::new(only, only)],
            _ => (balls.windows(2))
                .map(|pair| Piece::new(&pair[0], &pair[1]))
                .collect(),
        };
        self.limbs.push((pieces, flesh));
    }

    /// The same, but curved and swelling gently from ball to ball.
    pub fn smooth_limb(&mut self, balls: &[Ball], flesh: Flesh) {
        const STEPS: usize = 4;
        let at = |i: isize| balls[i.clamp(0, balls.len() as isize - 1) as usize];
        let mut fine = Vec::with_capacity(STEPS * balls.len());
        for i in 0..balls.len() as isize - 1 {
            let [a, b, c, d] = [at(i - 1), at(i), at(i + 1), at(i + 2)];
            for step in 0..STEPS {
                let t = step as f32 / STEPS as f32;
                // Catmull-Rom.
                let weights = [
                    ((2.0 - t) * t - 1.0) * t / 2.0,
                    ((3.0 * t - 5.0) * t * t + 2.0) / 2.0,
                    ((4.0 - 3.0 * t) * t + 1.0) * t / 2.0,
                    (t - 1.0) * t * t / 2.0,
                ];
                let [p, q, r, s] = weights;
                fine.push(Ball {
                    at: a.at * p + b.at * q + c.at * r + d.at * s,
                    r: a.r * p + b.r * q + c.r * r + d.r * s,
                    color: mix(b.color, c.color, t),
                });
            }
        }
        fine.extend(balls.last());
        self.limb(&fine, flesh);
    }

    pub fn sheet(&mut self, corners: [Corner; 3], flesh: Flesh) {
        self.sheets.push((corners, flesh));
    }

    /// A curved sheet through rows of equally many corners. It gets a contour
    /// where it folds over, but not along its border.
    pub fn curved_sheet<const N: usize>(&mut self, rows: &[[Corner; N]], flesh: Flesh) {
        for pair in rows.windows(2) {
            for i in 1..N {
                let [a, b, c, d] = [pair[0][i - 1], pair[0][i], pair[1][i - 1], pair[1][i]];
                for corners in [[a, b, c], [b, d, c]] {
                    self.sheet(corners, flesh);
                    self.folds
                        .extend(fold(&corners).map(|piece| (piece, flesh)));
                }
            }
        }
    }

    pub fn tint(&mut self, tint: Tint) {
        self.tints.push(tint);
    }

    /// The shadow on the ground of all flesh that `casts` one, or `None` if it is
    /// all shrunk away. The shadow of something moves by `slant` for every pixel
    /// that it is above the ground. `grow` makes the shadow wider, which serves to
    /// soften its edge.
    pub fn shadow(
        &self,
        casts: impl Fn(u8) -> bool,
        slant: Vec2,
        ground: f32,
        grow: f32,
    ) -> Option<Path> {
        let fall = |at: Vec3| (at.xy() + slant * (at.z - ground)).extend(ground);
        let mut path = PathBuilder::new();
        // All parts have to go round the same way for the path to be their union.
        let mut patch = |mut corners: Vec<Vec2>| {
            if (corners[1] - corners[0]).perp_dot(corners[2] - corners[0]) < 0.0 {
                corners.reverse();
            }
            path.move_to(corners[0].x, corners[0].y);
            for corner in &corners[1..] {
                path.line_to(corner.x, corner.y);
            }
            path.close();
        };
        let mut discs = Vec::new();
        for (pieces, _) in self.limbs.iter().filter(|(_, flesh)| casts(flesh.id)) {
            // Every other ball is enough for a shape without any detail.
            let balls: Vec<_> = (pieces.iter().step_by(2).map(|piece| (piece.start, piece.r)))
                .chain(pieces.last().map(|p| (p.start + p.along, p.r + p.growth)))
                .map(|(at, r)| (fall(unproject(at.xy(), at.z)), r + grow))
                .filter(|(_, r)| *r > 0.0)
                .collect();
            for pair in balls.windows(2) {
                let [(from, r), (to, s)] = [pair[0], pair[1]];
                let aside = (to - from).xy().perp().normalize_or_zero().extend(0.0);
                if aside != Vec3::ZERO {
                    let (r, s) = (aside * r, aside * s);
                    patch([from + r, to + s, to - s, from - r].map(project).to_vec());
                }
            }
            discs.extend(balls);
        }
        for (corners, _) in self.sheets.iter().filter(|(_, flesh)| casts(flesh.id)) {
            patch(corners.map(|corner| project(fall(corner.at))).to_vec());
        }
        for (at, r) in discs {
            // Seen from above at an angle.
            let (at, tall) = (project(at), project(Vec3::Y).y * r);
            path.push_oval(Rect::from_ltrb(
                at.x - r,
                at.y - tall,
                at.x + r,
                at.y + tall,
            )?);
        }
        path.finish()
    }

    /// Draws everything. `view` maps the screen at size 1.0 to pixels and must
    /// only scale evenly and move.
    pub fn render(&self, target: &mut PixmapMut, view: Transform) {
        let Some(area) = self.area(target, view) else {
            return;
        };
        let stride = target.width() as usize;
        let rows = &mut target.pixels_mut()[area.top * stride..area.bottom * stride];
        // Threads only pay off for a large picture.
        let bands = (area.samples() / BAND + 1).min(MAX_BANDS);
        let height = (area.bottom - area.top).div_ceil(bands);
        let draw = &|(i, rows): (usize, &mut [PremultipliedColorU8])| {
            let top = area.top + i * height;
            let bottom = top + rows.len() / stride;
            let film = Film::new(
                &Area {
                    top,
                    bottom,
                    ..area
                },
                view,
            );
            self.expose(film).develop(rows, stride);
        };
        let left = Mutex::new(rows.chunks_mut(height * stride).enumerate());
        let next = || left.lock().expect("no thread panics here").next();
        let work = || std::iter::from_fn(next).for_each(draw);
        std::thread::scope(|threads| {
            for _ in 1..bands {
                // If there can be no more threads, the others do its share.
                let _ = Builder::new().spawn_scoped(threads, work);
            }
            work();
        });
    }

    /// The pixels that something is drawn to.
    fn area(&self, target: &PixmapMut, view: Transform) -> Option<Area> {
        let [low, high] = (self.limbs.iter())
            .map(|(limb, _)| bounds(limb, CONTOUR))
            .reduce(join)?;
        let shift = Vec2::new(view.tx, view.ty);
        let extent = Vec2::new(target.width() as f32, target.height() as f32);
        let low = (low * view.sx + shift).floor().clamp(Vec2::ZERO, extent);
        let high = (high * view.sx + shift).ceil().clamp(Vec2::ZERO, extent);
        low.cmplt(high).all().then_some(Area {
            left: low.x as usize,
            right: high.x as usize,
            top: low.y as usize,
            bottom: high.y as usize,
            fine: if view.sx < 2.0 { 3 } else { 2 },
        })
    }

    fn expose(&self, mut film: Film) -> Film {
        for (i, (limb, flesh)) in self.limbs.iter().enumerate() {
            film.limb(limb, flesh, i as u8 + 1);
        }
        for (corners, flesh) in &self.sheets {
            film.sheet(corners, flesh);
        }
        for tint in &self.tints {
            film.tint(tint);
        }
        for (i, (limb, flesh)) in self.limbs.iter().enumerate() {
            if let Some(color) = flesh.contour {
                limb.iter()
                    .for_each(|piece| film.contour(piece, flesh, color, i as u8 + 1));
            }
        }
        for (piece, flesh) in &self.folds {
            if let Some(color) = flesh.contour {
                film.contour(piece, flesh, color, 0);
            }
        }
        film
    }
}

/// How many samples keep a thread busy for longer than it takes to start.
const BAND: usize = 100_000;
const MAX_BANDS: usize = 8;

/// Some pixels of the target.
#[derive(Clone, Copy)]
struct Area {
    left: usize,
    right: usize,
    top: usize,
    bottom: usize,
    /// Samples per pixel, along either axis.
    fine: usize,
}

impl Area {
    fn samples(&self) -> usize {
        (self.right - self.left) * (self.bottom - self.top) * self.fine * self.fine
    }
}

/// Screen coordinates, with the nearness to the viewer as the third.
fn to_view(point: Vec3) -> Vec3 {
    project(point).extend(nearness(point))
}

/// The line on which a curved triangle is seen edge-on.
fn fold(corners: &[Corner; 3]) -> Option<Piece> {
    let facing = corners.map(|corner| nearness(corner.normal));
    let mut ends = [(0, 1), (1, 2), (2, 0)].into_iter().filter_map(|(i, j)| {
        let turns = (facing[i] < 0.0) != (facing[j] < 0.0);
        turns.then(|| Ball {
            at: mix(
                corners[i].at,
                corners[j].at,
                facing[i] / (facing[i] - facing[j]),
            ),
            r: 0.0,
            color: Vec3::ZERO,
        })
    });
    Some(Piece::new(&ends.next()?, &ends.next()?))
}

/// The box around two boxes.
fn join(a: [Vec2; 2], b: [Vec2; 2]) -> [Vec2; 2] {
    [a[0].min(b[0]), a[1].max(b[1])]
}

fn bounds(limb: &[Piece], margin: f32) -> [Vec2; 2] {
    (limb.iter().map(|piece| piece.bounds(margin)))
        .reduce(join)
        .unwrap_or_default()
}

pub fn mix(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    a + (b - a) * t
}

fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Two balls and all those between them, as seen by the viewer.
struct Piece {
    start: Vec3,
    along: Vec3,
    r: f32,
    /// How much larger the ball at the end is.
    growth: f32,
    colors: [Rgb; 2],
}

impl Piece {
    fn new(from: &Ball, to: &Ball) -> Self {
        let start = to_view(from.at);
        Self {
            start,
            along: to_view(to.at) - start,
            r: from.r,
            growth: to.r - from.r,
            colors: [from.color, to.color],
        }
    }

    fn color(&self, t: f32) -> Rgb {
        mix(self.colors[0], self.colors[1], t)
    }

    /// The corners of a box around it on the screen.
    fn bounds(&self, margin: f32) -> [Vec2; 2] {
        let (a, b) = (self.start.xy(), self.start.xy() + self.along.xy());
        let (ra, rb) = (self.r + margin, self.r + self.growth + margin);
        [(a - ra).min(b - rb), (a + ra).max(b + rb)]
    }

    /// The point closest to the viewer at a place on the screen: which ball it
    /// belongs to, from 0 to 1, how near it is, and its normal.
    fn hit(&self, at: Vec2) -> Option<(f32, f32, Vec3)> {
        let (p, d) = (at - self.start.xy(), self.along.xy());
        let dz = self.along.z;
        // The squared height of ball `t` above its own middle is a quadratic.
        let a = self.growth * self.growth - d.length_squared();
        let b = 2.0 * (self.r * self.growth + p.dot(d));
        let c = self.r * self.r - p.length_squared();
        let squared = |t: f32| (a * t + b) * t + c;
        let t = if a < -1e-5 {
            let discriminant = b * b - 4.0 * a * c;
            if discriminant < 0.0 {
                return None;
            }
            // Where the sum of the ball's nearness and that height peaks.
            let slope = -dz * (discriminant / (dz * dz - a)).sqrt();
            ((slope - b) / (2.0 * a)).clamp(0.0, 1.0)
        } else {
            // One end hides the other.
            let near = |t: f32| t * dz + squared(t).max(0.0).sqrt();
            let end = squared(1.0) >= 0.0 && (squared(0.0) < 0.0 || near(1.0) > near(0.0));
            f32::from(u8::from(end))
        };
        let height = squared(t);
        if height < 0.0 {
            return None;
        }
        let height = height.sqrt();
        let normal = (p - d * t).extend(height) / (self.r + self.growth * t).max(1e-3);
        Some((t, self.start.z + dz * t + height, normal))
    }

    /// The ball whose edge is the closest on the screen, and the distance to
    /// that edge.
    fn edge(&self, at: Vec2) -> (f32, f32) {
        let (p, d) = (at - self.start.xy(), self.along.xy());
        let length = d.length();
        let sin = -self.growth / length.max(1e-5);
        let t = if length < 1e-5 {
            0.0
        } else if sin.abs() < 0.999 {
            let x = p.dot(d) / length;
            let y = p.perp_dot(d).abs() / length;
            ((x - y * sin / (1.0 - sin * sin).sqrt()) / length).clamp(0.0, 1.0)
        } else {
            f32::from(u8::from(self.growth > 0.0))
        };
        (t, (p - d * t).length() - (self.r + self.growth * t))
    }
}

#[derive(Clone, Copy)]
struct Sample {
    near: f32,
    normal: Vec3,
    color: Rgb,
    /// From 0 to 1, at the foot of something in front of it.
    shadow: f32,
    /// The number of the flesh, or one of the two below.
    what: u8,
    /// The number of the limb, starting with 1, or 0 for anything else.
    limb: u8,
}

const NOTHING: u8 = u8::MAX;
const LINE: u8 = u8::MAX - 1;

/// What is seen in an area, at a higher resolution than that of the target.
struct Film {
    samples: Vec<Sample>,
    /// In samples.
    size: [usize; 2],
    /// Samples per pixel, along either axis.
    fine: usize,
    /// The first column of pixels.
    left: usize,
    /// The place of the first sample, and the distance between two.
    origin: Vec2,
    step: f32,
}

impl Film {
    fn new(area: &Area, view: Transform) -> Self {
        let Area {
            fine, left, top, ..
        } = *area;
        let size = [(area.right - left) * fine, (area.bottom - top) * fine];
        let step = 1.0 / (view.sx * fine as f32);
        let corner = Vec2::new(left as f32 - view.tx, top as f32 - view.ty) / view.sx;
        let empty = Sample {
            near: f32::NEG_INFINITY,
            normal: Vec3::Z,
            color: Vec3::ZERO,
            shadow: 0.0,
            what: NOTHING,
            limb: 0,
        };
        Self {
            samples: vec![empty; size[0] * size[1]],
            size,
            fine,
            left,
            origin: corner + step / 2.0,
            step,
        }
    }

    /// The rows and columns of the samples in a box.
    fn window(&self, [low, high]: [Vec2; 2]) -> [Range<usize>; 2] {
        let index = |x: f32, size: usize| (x.max(0.0) as usize).min(size);
        let low = ((low - self.origin) / self.step).ceil();
        let high = ((high - self.origin) / self.step).floor() + 1.0;
        [(low.y, high.y, self.size[1]), (low.x, high.x, self.size[0])]
            .map(|(low, high, size)| index(low, size)..index(high, size))
    }

    /// Where the samples of a row are, and the samples.
    fn row(
        &mut self,
        row: usize,
        columns: Range<usize>,
    ) -> impl Iterator<Item = (Vec2, &mut Sample)> {
        let (origin, step) = (self.origin, self.step);
        let first = columns.start;
        self.samples[row * self.size[0]..][columns]
            .iter_mut()
            .enumerate()
            .map(move |(i, sample)| {
                let place = Vec2::new((first + i) as f32, row as f32);
                (origin + place * step, sample)
            })
    }

    /// Calls `change` with the place and the content of each sample in a box.
    fn within(&mut self, area: [Vec2; 2], mut change: impl FnMut(Vec2, &mut Sample)) {
        let [rows, columns] = self.window(area);
        for row in rows {
            for (at, sample) in self.row(row, columns.clone()) {
                change(at, sample);
            }
        }
    }

    fn limb(&mut self, limb: &[Piece], flesh: &Flesh, number: u8) {
        if flesh.blend == 0.0 {
            // What does not melt can be drawn piece by piece.
            for piece in limb {
                self.within(piece.bounds(0.0), |at, sample| {
                    if let Some((t, near, normal)) = piece.hit(at)
                        && near > sample.near
                    {
                        sample.meet(near, normal, piece.color(t), flesh, number);
                    }
                });
            }
            return;
        }
        // The nearest point of the whole limb, one row at a time.
        let windows: Vec<_> = (limb.iter())
            .map(|piece| self.window(piece.bounds(0.0)))
            .collect();
        let [rows, columns] = self.window(bounds(limb, 0.0));
        let mut nearest = vec![(f32::NEG_INFINITY, Vec3::Z, Vec3::ZERO); columns.len()];
        for row in rows {
            nearest.fill((f32::NEG_INFINITY, Vec3::Z, Vec3::ZERO));
            for (piece, [rows, own]) in limb.iter().zip(&windows) {
                if !rows.contains(&row) {
                    continue;
                }
                let y = self.origin.y + row as f32 * self.step;
                for column in own.clone() {
                    let x = self.origin.x + column as f32 * self.step;
                    let best = &mut nearest[column - columns.start];
                    if let Some((t, near, normal)) = piece.hit(Vec2::new(x, y))
                        && near > best.0
                    {
                        *best = (near, normal, piece.color(t));
                    }
                }
            }
            for ((_, sample), &(near, normal, color)) in
                self.row(row, columns.clone()).zip(&nearest)
            {
                if near > f32::NEG_INFINITY {
                    sample.meet(near, normal, color, flesh, number);
                }
            }
        }
    }

    fn sheet(&mut self, corners: &[Corner; 3], flesh: &Flesh) {
        let [a, b, c] = corners.map(|c| to_view(c.at));
        let area = (b - a).xy().perp_dot((c - a).xy());
        if area.abs() < 1e-6 {
            return;
        }
        let low = a.min(b).min(c).xy();
        let high = a.max(b).max(c).xy();
        self.within([low, high], |at, sample| {
            let v = (at - a.xy()).perp_dot((c - a).xy()) / area;
            let w = (b - a).xy().perp_dot(at - a.xy()) / area;
            let u = 1.0 - v - w;
            if u < 0.0 || v < 0.0 || w < 0.0 {
                return;
            }
            let blend = |f: fn(&Corner) -> Vec3| {
                f(&corners[0]) * u + f(&corners[1]) * v + f(&corners[2]) * w
            };
            let normal = to_view(blend(|c| c.normal)).normalize_or(Vec3::Z);
            let (normal, color) = if normal.z >= 0.0 {
                (normal, blend(|c| c.front))
            } else {
                (-normal, blend(|c| c.back))
            };
            sample.meet(a.z * u + b.z * v + c.z * w, normal, color, flesh, 0);
        });
    }

    fn tint(&mut self, tint: &Tint) {
        let limb = Piece::new(&tint.from, &tint.to);
        let length = limb.along.length_squared().max(1e-6);
        self.within(limb.bounds(tint.soft), |at, sample| {
            if sample.what != tint.on {
                return;
            }
            let p = at.extend(sample.near) - limb.start;
            let t = (p.dot(limb.along) / length).clamp(0.0, 1.0);
            let distance = (p - limb.along * t).length() - (limb.r + limb.growth * t);
            let strength = tint.strength * (1.0 - smoothstep(-tint.soft, tint.soft, distance));
            sample.color = mix(sample.color, limb.color(t), strength);
        });
    }

    fn contour(&mut self, limb: &Piece, flesh: &Flesh, color: Rgb, number: u8) {
        let nearest = limb.start.z + limb.along.z.max(0.0) - CONTOUR_GAP;
        self.within(limb.bounds(CONTOUR), |at, sample| {
            if sample.near >= nearest {
                return;
            }
            let (t, distance) = limb.edge(at);
            let width = if sample.what == NOTHING || sample.what == LINE {
                CONTOUR
            } else {
                INNER_CONTOUR
            };
            // It is a flat collar around the widest part of the limb.
            let near = limb.start.z + limb.along.z * t - CONTOUR_GAP;
            if distance <= 0.0 || distance >= width || near <= sample.near {
                return;
            }
            if sample.what == flesh.id && sample.limb == number && near - sample.near < flesh.blend
            {
                // They melt into each other.
                return;
            }
            if sample.what == flesh.id && flesh.blend == 0.0 {
                // Within a thin part, only a shadow.
                let shadow = smoothstep(0.0, 1.5, near - sample.near);
                sample.shadow = sample.shadow.max(shadow);
            } else {
                *sample = Sample {
                    near,
                    normal: Vec3::Z,
                    color,
                    shadow: 0.0,
                    what: LINE,
                    limb: 0,
                };
            }
        });
    }

    /// Puts the picture over the rows of pixels that it belongs to.
    fn develop(&self, pixels: &mut [PremultipliedColorU8], stride: usize) {
        let share = 1.0 / (self.fine * self.fine) as f32;
        for row in 0..self.size[1] / self.fine {
            for column in 0..self.size[0] / self.fine {
                let mut sum = Vec3::ZERO;
                let mut seen = 0.0;
                for y in row * self.fine..(row + 1) * self.fine {
                    for x in column * self.fine..(column + 1) * self.fine {
                        let sample = &self.samples[y * self.size[0] + x];
                        if sample.what != NOTHING {
                            let y = self.origin.y + y as f32 * self.step;
                            sum += sample.lit(y);
                            seen += share;
                        }
                    }
                }
                if seen > 0.0 {
                    let i = row * stride + self.left + column;
                    pixels[i] = over(sum * share, seen, pixels[i]);
                }
            }
        }
    }
}

impl Sample {
    /// Puts another surface here, which melts into what is here or hides it or
    /// is hidden by it.
    fn meet(&mut self, near: f32, normal: Vec3, color: Rgb, flesh: &Flesh, limb: u8) {
        let ahead = near - self.near;
        if self.what == flesh.id && ahead.abs() < flesh.blend {
            let t = 0.5 + 0.5 * ahead / flesh.blend;
            self.near += ahead * t + flesh.blend * t * (1.0 - t);
            self.normal = mix(self.normal, normal, t);
            self.color = mix(self.color, color, t);
            if t > 0.5 {
                self.limb = limb;
            }
        } else if ahead > 0.0 {
            *self = Sample {
                near,
                normal,
                color,
                shadow: 0.0,
                what: flesh.id,
                limb,
            };
        }
    }

    /// The colour in the light, `y` being where the sample is on the screen.
    fn lit(&self, y: f32) -> Rgb {
        if self.what == LINE {
            return self.color;
        }
        let light = self.normal.normalize_or(Vec3::Z).dot(LIGHT);
        // Shade is cooler than the light, and there is more of it close to the
        // ground.
        let ground = 0.25 * (1.0 - smoothstep(0.0, 6.0, height(y, self.near)));
        let lit = smoothstep(-0.45, 0.8, light) - ground;
        let shade = self.color * Vec3::new(0.78, 0.70, 0.78);
        let color = mix(shade, self.color, lit.max(0.0));
        let color = mix(color, Vec3::ONE, 0.35 * smoothstep(0.7, 1.05, light));
        color * (1.0 - 0.55 * self.shadow)
    }
}

/// Puts a premultiplied colour over a pixel.
fn over(color: Rgb, alpha: f32, below: PremultipliedColorU8) -> PremultipliedColorU8 {
    let alpha = alpha.min(1.0);
    let channel = |above: f32, below: u8| {
        ((above.clamp(0.0, alpha) * 255.0 + f32::from(below) * (1.0 - alpha)).round()) as u8
    };
    let a = channel(alpha, below.alpha());
    PremultipliedColorU8::from_rgba(
        channel(color.x, below.red()).min(a),
        channel(color.y, below.green()).min(a),
        channel(color.z, below.blue()).min(a),
        a,
    )
    .expect("no channel exceeds the alpha")
}
