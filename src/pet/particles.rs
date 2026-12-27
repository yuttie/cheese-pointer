//! Short-lived decorations: crumbs, dust and the Zs of a sleeping mouse.

use glam::{Vec2, Vec3};
use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Crumb,
    Dust,
    Z,
}

#[derive(Clone, Copy, Debug)]
pub struct Particle {
    pub kind: Kind,
    /// On the ground, with the height as z.
    pub at: Vec3,
    pub radius: f32,
    velocity: Vec3,
    gravity: f32,
    age: f32,
    lifetime: f32,
}

impl Particle {
    pub(super) fn crumb(at: Vec2, size: f32, rng: &mut Rng) -> Self {
        let sideways = Vec2::from_angle(rng.next() * TAU) * (18.0 + rng.next() * 42.0);
        Self {
            kind: Kind::Crumb,
            at: at.extend(5.0 * size),
            radius: (0.9 + rng.next() * 1.1) * size,
            velocity: sideways.extend(45.0 + rng.next() * 55.0) * size,
            gravity: 420.0 * size,
            age: 0.0,
            lifetime: 0.45 + rng.next() * 0.25,
        }
    }

    pub(super) fn dust(at: Vec2, behind: Vec2, size: f32, rng: &mut Rng) -> Self {
        let spread = Vec2::from_angle((rng.next() - 0.5) * 1.8);
        let sideways = spread.rotate(behind) * (20.0 + rng.next() * 40.0);
        Self {
            kind: Kind::Dust,
            at: at.extend(2.0 * size),
            radius: (2.0 + rng.next() * 2.0) * size,
            velocity: sideways.extend(12.0) * size,
            gravity: 0.0,
            age: 0.0,
            lifetime: 0.4 + rng.next() * 0.25,
        }
    }

    pub(super) fn z(at: Vec2, size: f32, rng: &mut Rng) -> Self {
        Self {
            kind: Kind::Z,
            at: (at + Vec2::X * 6.0 * size).extend(27.0 * size),
            radius: (3.0 + rng.next()) * size,
            velocity: Vec3::new(5.0 + rng.next() * 4.0, 0.0, 16.0) * size,
            gravity: 0.0,
            age: 0.0,
            lifetime: 2.6,
        }
    }

    pub(super) fn update(&mut self, dt: f32) {
        self.age += dt;
        self.velocity.z -= self.gravity * dt;
        self.at += self.velocity * dt;
        if self.at.z < self.radius {
            // Bounce once or twice, then lie still.
            self.at.z = self.radius;
            self.velocity *= Vec3::new(0.5, 0.5, -0.35);
        }
        if self.kind == Kind::Dust {
            self.velocity *= (-5.0 * dt).exp();
        }
    }

    pub(super) fn alive(&self) -> bool {
        self.age < self.lifetime
    }

    /// From 0 when it appears to 1 when it vanishes.
    pub fn progress(&self) -> f32 {
        (self.age / self.lifetime).clamp(0.0, 1.0)
    }
}

/// xorshift32. Scattering crumbs does not call for anything better.
pub(super) struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Self {
        Self(seed.max(1))
    }

    /// Uniform in 0..1.
    pub fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1u32 << 24) as f32
    }
}
