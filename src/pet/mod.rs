//! Simulation of the mouse.
//!
//! The animal is a chain that lies on the ground and hangs off the tip of its
//! nose: nose, neck, rump, then the tail. Moving the nose drags everything
//! behind it, which is what makes it turn and swing without any key frames.
//!
//! Callers give and get positions on the screen, in logical pixels of whatever
//! global space they use. Inside, everything is on the ground that the camera
//! looks down on; heights only matter to the renderer.

mod build;
mod gait;
pub(crate) mod lash;
mod particles;

pub use particles::{Kind as ParticleKind, Particle};

use crate::camera;
pub(crate) use build::Build;
use gait::Gait;
use glam::{Vec2, Vec3};
use particles::Rng;
use std::f32::consts::{FRAC_PI_2, TAU};
use std::time::Duration;

pub const TAIL_JOINTS: usize = 11;

/// How far the head may turn relative to the body, in radians.
const MAX_BEND: f32 = 1.15;
/// The same while curled up asleep.
const CURLED_BEND: f32 = 1.75;

/// How far each joint of the tail may turn, which keeps it from kinking.
const TAIL_BEND: f32 = 0.42;
/// How fast it may do so, in radians per second.
const TAIL_BEND_SPEED: f32 = 40.0;

const GROOM_PERIOD: f32 = 9.0;
const GROOM_START: f32 = 5.0;
const GROOM_LENGTH: f32 = 2.4;
/// How long it takes to raise the forepaws to the face, and to put them down again
/// when something else comes up.
const GROOM_RAISE: f32 = 0.4;
const GROOM_DROP: f32 = 0.15;

/// In companion mode, how close the mouse comes to the cursor before it stops,
/// and how far the cursor has to get away before it sets off again.
const COMPANION_STOP: f32 = 26.0;
const COMPANION_START: f32 = 44.0;
/// The middle of the cheese as seen from the cursor, on the ground at size 1.0, and
/// the same two distances from there, which leave the nose next to the cheese.
const CHEESE_MIDDLE: Vec2 = Vec2::new(12.0, 17.0);
const CHEESE_STOP: f32 = 19.0;
const CHEESE_START: f32 = 34.0;

/// Of the wheel's inside, at size 1.0.
pub(crate) const WHEEL_RADIUS: f32 = 33.0;

const DRAG_THRESHOLD: f32 = 6.0;
/// How long it takes to get the cheese out, and to eat it up, in seconds.
const BITE: f32 = 0.25;

/// How long it takes to poke at something with the nose, in seconds.
const POKE: f32 = 0.48;
/// The nose has struck when this much of it is over.
pub(crate) const POKED: f32 = 0.33;
/// When it may draw back for the next one.
const POKE_AGAIN: f32 = 0.42;

/// How long the wheel stays after the last scroll event. Hyprland reports
/// scrolling at most every 0.3 s by default, so this has to bridge that.
const WHEEL_STAY: f32 = 0.9;
/// The angular speed of the wheel at full run, in radians per second.
const WHEEL_SPEED: f32 = 9.5;
/// A nose faster than this, in ground pixels per second, leaves the wheel.
const WHEEL_ESCAPE: f32 = 320.0;
/// In the wheel the mouse runs straight down or up the screen, in radians from the
/// side. The little that is missing tells the mouse which way to turn round. The rim
/// needs it too: its stroke has gaps when it is seen exactly edge-on.
const WHEEL_YAW: f32 = FRAC_PI_2 - 0.01;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Press(Button),
    Release(Button),
    /// Positive is down.
    Scroll(i32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// The nose is the pointer: it is exactly where the cursor is.
    Pointer,
    /// The mouse runs after a cursor that stays visible.
    Companion,
    /// The mouse runs after a piece of cheese that takes the place of the cursor.
    CheeseHunter,
}

#[derive(Clone, Copy, Debug)]
pub struct Settings {
    /// 1.0 is a mouse about 40 logical pixels long, not counting the tail.
    pub size: f32,
    /// The head's share of the length without the tail.
    pub head: f32,
    /// From 0.0, slim, to 1.0, as round as a hamster.
    pub plumpness: f32,
    pub sleep_after: Duration,
    pub role: Role,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            size: 1.0,
            head: 0.32,
            plumpness: 0.5,
            sleep_after: Duration::from_secs(20),
            role: Role::Pointer,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    Awake,
    Grooming,
    Asleep,
}

pub struct Pet {
    settings: Settings,
    build: Build,
    rng: Rng,
    clock: f32,

    /// The tip of the nose on the screen. All other positions are on the ground.
    tip: Vec2,
    /// Also on the screen, and how long to go on as if it was still moving.
    cursor: Vec2,
    cursor_moved: f32,
    pub(crate) nose: Vec2,
    /// These two are without what [`Pet::spine`] adds.
    pub(crate) neck: Vec2,
    pub(crate) rump: Vec2,
    pub(crate) tail: [Vec2; TAIL_JOINTS],
    /// How far each link of the tail is turned against the one before.
    tail_bends: [f32; TAIL_JOINTS],

    speed: f32,
    gait: Gait,
    still_for: f32,
    chasing: bool,

    /// 0 is stretched out, 1 is curled up asleep, `curl_side` says which way.
    curl: f32,
    curl_side: f32,

    /// 0 is forepaws on the ground, 1 is forepaws at the face.
    groom: f32,

    // These count down to zero.
    poke: f32,
    lash: f32,
    chomp: f32,
    squeak: f32,
    startle: f32,
    next_z: f32,

    /// How much of the poke before this one was over when this one began.
    poke_before: f32,
    /// Whether it has been asked to do so once more.
    poke_again: bool,

    /// Which side the tail comes from, as a factor. 0 is over the back.
    lash_side: f32,
    /// Whether it has been asked to do so once more.
    lash_again: bool,

    /// 0 is no wheel, 1 is a mouse inside a wheel; `wheel_left` counts down.
    wheel: f32,
    wheel_left: f32,
    wheel_angle: f32,
    wheel_speed: f32,
    wheel_heading: Vec2,

    held_from: Option<Vec2>,
    carrying: bool,
    /// 0 is an empty mouth, 1 is a whole piece of cheese in it.
    bite: f32,
    particles: Vec<Particle>,
}

impl Pet {
    pub fn new(settings: Settings, cursor: Vec2) -> Self {
        let s = settings.size;
        let build = Build::new(settings.head, settings.plumpness);
        // Start out like an ordinary pointer: nose to the upper left.
        let back = Vec2::new(1.0, 1.2).normalize();
        let mut at = camera::to_ground(cursor);
        if settings.role == Role::CheeseHunter {
            // Next to the cheese rather than under it.
            at += (CHEESE_MIDDLE + back * CHEESE_STOP * 0.9) * s;
        }
        let neck = at + back * build.head * s;
        let rump = neck + back * build.trunk * s;
        let tail = std::array::from_fn(|i| rump + back * (i as f32) * build.tail_segment * s);
        Self {
            settings,
            build,
            rng: Rng::new(0x9e37_79b9),
            clock: 0.0,
            tip: camera::to_screen(at),
            cursor,
            cursor_moved: 0.0,
            nose: at,
            neck,
            rump,
            tail,
            tail_bends: [0.0; TAIL_JOINTS],
            speed: 0.0,
            gait: Gait::new(build.trunk),
            still_for: 0.0,
            chasing: false,
            curl: 0.0,
            curl_side: 1.0,
            groom: 0.0,
            poke: 0.0,
            poke_before: 1.0,
            poke_again: false,
            lash: 0.0,
            lash_side: 0.0,
            lash_again: false,
            chomp: 0.0,
            squeak: 0.0,
            startle: 0.0,
            next_z: 0.0,
            wheel: 0.0,
            wheel_left: 0.0,
            wheel_angle: 0.0,
            wheel_speed: 0.0,
            wheel_heading: Vec2::from_angle(WHEEL_YAW),
            held_from: None,
            carrying: false,
            bite: 0.0,
            particles: Vec::new(),
        }
    }

    pub fn update(&mut self, dt: Duration, cursor: Vec2, events: &[Event]) {
        // After a stall, carry on from where we were instead of jumping ahead.
        let dt = dt.as_secs_f32().clamp(0.0, 0.05);
        if dt == 0.0 && events.is_empty() {
            return;
        }
        self.clock += dt;
        if cursor != self.cursor {
            self.cursor = cursor;
            self.cursor_moved = 0.1;
        }

        let was_asleep = self.mood() == Mood::Asleep;
        let old_nose = self.nose;
        self.move_nose(cursor, dt);
        let moved = self.nose.distance(old_nose);

        let measured = if dt > 0.0 { moved / dt } else { self.speed };
        self.speed += (measured - self.speed) * ease(18.0, dt);
        if moved > 0.4 || !events.is_empty() || self.held_from.is_some() {
            self.still_for = 0.0;
        } else {
            self.still_for += dt;
        }
        if was_asleep && self.still_for == 0.0 {
            self.startle = 0.55;
        }

        for event in events {
            self.react(*event);
        }
        if self.speed > WHEEL_ESCAPE || self.carrying {
            self.wheel_left = 0.0;
        }
        if let Some(from) = self.held_from
            && !self.carrying
            // One piece of cheese is enough.
            && self.settings.role != Role::CheeseHunter
            && self.nose.distance(from) > DRAG_THRESHOLD
        {
            self.carrying = true;
        }
        let change = if self.carrying { dt } else { -dt } / BITE;
        self.bite = (self.bite + change).clamp(0.0, 1.0);

        self.update_wheel(dt);
        self.update_gait(moved, dt);
        self.update_curl(dt);
        self.update_groom(dt);
        if self.poke_again && self.poke_progress() >= POKE_AGAIN {
            self.poke_again = false;
            self.poke_before = self.poke_progress();
            self.poke = POKE;
        }
        self.update_lash(dt);
        self.follow_nose(old_nose, dt);
        self.update_particles(dt);

        for timer in [
            &mut self.cursor_moved,
            &mut self.poke,
            &mut self.chomp,
            &mut self.squeak,
            &mut self.startle,
            &mut self.wheel_left,
        ] {
            *timer = (*timer - dt).max(0.0);
        }
    }

    /// Moves everything, including where the cursor was last, by a distance on the
    /// screen without that counting as a movement. This is for a caller whose
    /// logical space changes, such as with the scale of the display.
    pub fn shift(&mut self, by: Vec2) {
        self.tip += by;
        self.cursor += by;
        let by = camera::to_ground(by);
        let joints = [&mut self.nose, &mut self.neck, &mut self.rump];
        for place in (joints.into_iter())
            .chain(&mut self.tail)
            .chain(&mut self.held_from)
        {
            *place += by;
        }
        for particle in &mut self.particles {
            particle.at += by.extend(0.0);
        }
    }

    fn move_nose(&mut self, cursor: Vec2, dt: f32) {
        if self.settings.role == Role::Pointer {
            self.tip = cursor;
            self.nose = camera::to_ground(cursor);
            return;
        }
        let s = self.settings.size;
        let (aim, stop, start) = if self.settings.role == Role::CheeseHunter {
            (CHEESE_MIDDLE * s, CHEESE_STOP, CHEESE_START)
        } else {
            (Vec2::ZERO, COMPANION_STOP, COMPANION_START)
        };
        let away = camera::to_ground(cursor) + aim - self.nose;
        let distance = away.length();
        let limit = if self.chasing { stop } else { start };
        self.chasing = distance > limit * s;
        if self.chasing {
            let gap = distance - stop * s * 0.9;
            let step = (gap * 7.0).clamp(90.0 * s, 2600.0) * dt;
            self.nose += away / distance * step.min(gap.max(0.0));
            self.tip = camera::to_screen(self.nose);
        }
    }

    fn react(&mut self, event: Event) {
        match event {
            Event::Press(Button::Left) => {
                // It does not start again before it has struck.
                self.poke_again = true;
                self.held_from = Some(self.nose);
            },
            Event::Release(Button::Left) => {
                self.held_from = None;
                if self.carrying {
                    self.carrying = false;
                    self.chomp = 0.26;
                    self.spawn_crumbs(9);
                }
            },
            Event::Press(Button::Right) => self.squeak = 0.45,
            Event::Press(Button::Middle) => {
                if self.lash == 0.0 {
                    self.start_lash();
                } else {
                    self.lash_again = true;
                }
            },
            Event::Release(_) => {},
            Event::Scroll(way) => {
                // The stand keeps its side for as long as there is a wheel.
                if self.wheel == 0.0 {
                    // Turn to whichever side is closer.
                    let side = if self.nose.x > self.neck.x { 1.0 } else { -1.0 };
                    self.wheel_heading.x = side * WHEEL_YAW.cos();
                }
                // It runs to where the user is going. The floor of the wheel moves the
                // other way then, along with the page, as if the wheel stood on it.
                self.wheel_heading.y = way.signum() as f32 * WHEEL_YAW.sin();
                self.wheel_left = WHEEL_STAY;
            },
        }
    }

    fn spawn_crumbs(&mut self, count: usize) {
        for _ in 0..count {
            self.particles.push(Particle::crumb(
                self.nose,
                self.settings.size,
                &mut self.rng,
            ));
        }
    }

    fn update_wheel(&mut self, dt: f32) {
        let wanted = self.wheel_left > 0.0;
        let rate = if wanted { 13.0 } else { 9.0 };
        self.wheel += (f32::from(wanted) - self.wheel) * ease(rate, dt);
        // Its lines overlap, so it can still be seen when it is almost gone.
        if !wanted && self.wheel < 0.001 {
            self.wheel = 0.0;
        }
        // Slow down before it goes, so that it is seen to have been turning.
        let running = self.wheel_left > 0.25;
        let target = if running { WHEEL_SPEED } else { 0.0 };
        self.wheel_speed += (target - self.wheel_speed) * ease(7.0, dt);
        self.wheel_angle = (self.wheel_angle + self.wheel_speed * dt).rem_euclid(TAU);
    }

    fn update_gait(&mut self, moved: f32, dt: f32) {
        let s = self.settings.size;
        let treading = self.wheel_speed * self.wheel;
        let travelled = moved + treading * WHEEL_RADIUS * s * dt;
        self.gait.update(travelled / s, dt);
    }

    fn update_curl(&mut self, dt: f32) {
        let asleep = self.mood() == Mood::Asleep;
        if asleep && self.curl < 0.01 {
            // Curl further into whichever way the body already bends.
            self.curl_side = if self.bend() < 0.0 { -1.0 } else { 1.0 };
        }
        let rate = if asleep { 1.7 } else { 9.0 };
        self.curl += (f32::from(asleep) - self.curl) * ease(rate, dt);
        if !asleep && self.curl < 0.002 {
            self.curl = 0.0;
        }
    }

    /// The signed angle from the direction of the body to that of the head.
    fn bend(&self) -> f32 {
        (self.neck - self.rump).angle_to(self.nose - self.neck)
    }

    fn poke_progress(&self) -> f32 {
        1.0 - self.poke / POKE
    }

    fn start_lash(&mut self) {
        self.lash = lash::TIME;
        // The side that is closer to the viewer.
        self.lash_side = if self.nose.x < self.rump.x { -1.0 } else { 1.0 };
        if self.wheel_left > 0.0 {
            // There is no room for the body in the wheel, which stays until it is done.
            self.lash_side = 0.0;
            self.wheel_left = self.wheel_left.max(lash::TIME);
        }
    }

    fn update_lash(&mut self, dt: f32) {
        // If it has to strike again, it hurries to get back into its place.
        let back = self.lash_progress() > lash::STRIKE;
        let hurry = if self.lash_again && back { 2.5 } else { 1.0 };
        self.lash = (self.lash - hurry * dt).max(0.0);
        if self.lash == 0.0 && self.lash_again {
            self.lash_again = false;
            self.start_lash();
        }
    }

    fn lash_progress(&self) -> f32 {
        1.0 - self.lash / lash::TIME
    }

    /// How far the body is [thrown](lash::throw) now.
    fn thrown(&self) -> Vec3 {
        lash::throw(self.lash_progress()) * (1.0 - 0.6 * self.hurry())
    }

    /// Where the forefeet and the hind feet are, those on the left first.
    fn stance(&self) -> [[lash::Footing; 2]; 2] {
        // It braces itself against the ground, but not when it is running. The
        // forefeet reach less far, so they have to follow the body sooner.
        let follow = |foot: lash::Footing, share: f32| lash::Footing {
            thrown: foot.thrown.lerp(self.thrown(), share.min(1.0)),
            ..foot
        };
        let (progress, hurry) = (self.lash_progress(), self.hurry());
        let leading = [-1.0, 1.0].map(|side| side == self.lash_side);
        [
            leading.map(|leading| follow(lash::forefoot(progress, leading), 2.0 * hurry)),
            leading.map(|leading| follow(lash::hind_foot(progress, leading), hurry)),
        ]
    }

    /// From 0 to 1, where it is running rather than walking.
    fn hurry(&self) -> f32 {
        ((self.speed / self.settings.size - 60.0) / 190.0).clamp(0.0, 1.0)
    }

    /// Where the nose, the neck and the rump are when the body is
    /// [thrown](lash::throw).
    pub(crate) fn spine(&self, thrown: Vec3) -> [Vec2; 3] {
        let back = thrown.z * self.settings.size * self.lash_side.abs() * (1.0 - self.wheel);
        let thrown = thrown * self.lash_side * (1.0 - self.wheel);
        let bend = self.bend();
        let limit = MAX_BEND.max(bend.abs());
        let more = (bend + thrown.y).clamp(-limit, limit) - bend;
        // The other way round, as the body is behind the nose.
        let turn = |angle: f32, v: Vec2| Vec2::from_angle(-angle).rotate(v);
        let head = turn(thrown.x, self.neck - self.nose);
        let nose = self.nose + head.normalize_or_zero() * back;
        let neck = nose + head;
        [
            nose,
            neck,
            neck + turn(thrown.x + more, self.rump - self.neck),
        ]
    }

    /// Lets the body and the tail follow the nose, which has moved from `old`.
    fn follow_nose(&mut self, old: Vec2, dt: f32) {
        // In steps that are short compared to the head. Turning back, the nose would
        // jump over the neck otherwise, and the body to the other side.
        let step = 1.5 * self.settings.size;
        let steps = (self.nose.distance(old) / step).ceil().clamp(1.0, 100.0);
        let new = self.nose;
        for i in 1..=steps as usize {
            self.nose = old.lerp(new, i as f32 / steps);
            // The wheel is carried along with the mouse in it, without turning.
            let carried = (new - old) / steps * self.wheel;
            self.neck += carried;
            self.rump += carried;
            self.update_spine(dt / steps);
            self.update_tail(dt / steps);
        }
        self.nose = new;
    }

    fn update_spine(&mut self, dt: f32) {
        let s = self.settings.size;
        let into_wheel = if self.wheel_left > 0.0 {
            ease(15.0, dt)
        } else {
            0.0
        };
        let mut head = (self.nose - self.neck).normalize_or(Vec2::NEG_Y);
        // Pushed back in a perfectly straight line, it would never begin to turn round.
        let pushed = 1.0 - self.nose.distance(self.neck) / (self.build.head * s);
        let side = if head.angle_to(self.neck - self.rump) < 0.0 {
            1.0
        } else {
            -1.0
        };
        head = Vec2::from_angle(0.05 * side * pushed.max(0.0)).rotate(head);
        let turn = head.angle_to(self.wheel_heading) * into_wheel;
        head = Vec2::from_angle(turn).rotate(head);
        self.neck = self.nose - head * self.build.head * s;
        let body = (self.neck - self.rump).normalize_or(head);

        let limit = MAX_BEND + (CURLED_BEND - MAX_BEND) * self.curl;
        let mut bend = body.angle_to(head);
        if self.curl > 0.0 && self.mood() == Mood::Asleep {
            bend += (self.curl_side * CURLED_BEND - bend) * self.curl * ease(7.7, dt);
        }
        let bend = bend.clamp(-limit, limit) * (1.0 - into_wheel);
        let body = Vec2::from_angle(-bend).rotate(head);
        self.rump = self.neck - body * self.build.trunk * s;
    }

    fn update_tail(&mut self, dt: f32) {
        let s = self.settings.size;
        let [_, neck, rump] = self.spine(self.thrown());
        let back = (rump - neck).normalize_or(Vec2::Y);
        let side = back.perp();
        let resting = (1.0 - self.gait.going) * (1.0 - self.curl);

        let before = self.tail;
        self.tail[0] = rump + back * 2.0 * s;
        let mut along = back;
        let mut previous = back;
        for i in 1..TAIL_JOINTS {
            let t = i as f32 / (TAIL_JOINTS - 1) as f32;
            // It is limp and light: each joint stays where it lies until the one
            // before pulls it along. Only at rest does the tip stir a little.
            let stir = (self.clock * 1.3 - i as f32 * 0.35).sin() * 0.8 * t * t * resting;
            let mut next = self.tail[i] + side * stir * s * dt;
            // Pushed from behind, it would fold up and flip over. It gives way instead.
            let pushed = self.tail[i - 1] - before[i - 1];
            let link = (before[i] - before[i - 1]).normalize_or_zero();
            next += pushed * pushed.normalize_or_zero().dot(link).max(0.0);

            if self.curl > 0.0 {
                // Wrap around the sleeping body, continuing the way it bends.
                along = Vec2::from_angle(-self.curl_side * 0.38).rotate(along);
                let wrapped = self.tail[i - 1] + along * self.build.tail_segment * s;
                next = next.lerp(wrapped, self.curl * ease(5.0, dt));
            }
            let link = (next - self.tail[i - 1]).normalize_or(previous);
            let (bend, most) = (self.tail_bends[i], TAIL_BEND_SPEED * dt);
            let turn = (previous.angle_to(link).clamp(-TAIL_BEND, TAIL_BEND))
                .clamp(bend - most, bend + most);
            self.tail_bends[i] = turn;
            previous = Vec2::from_angle(turn).rotate(previous);
            self.tail[i] = self.tail[i - 1] + previous * self.build.tail_segment * s;
        }
    }

    fn update_groom(&mut self, dt: f32) {
        let change = if self.mood() == Mood::Grooming {
            dt / GROOM_RAISE
        } else if self.still_for > GROOM_START {
            -dt / GROOM_RAISE
        } else {
            -dt / GROOM_DROP
        };
        self.groom = (self.groom + change).clamp(0.0, 1.0);
    }

    fn update_particles(&mut self, dt: f32) {
        if self.mood() == Mood::Asleep && self.curl > 0.8 {
            self.next_z -= dt;
            if self.next_z <= 0.0 {
                self.next_z = 1.6;
                self.particles
                    .push(Particle::z(self.neck, self.settings.size, &mut self.rng));
            }
        }
        for particle in &mut self.particles {
            particle.update(dt);
        }
        self.particles.retain(Particle::alive);
    }

    pub fn mood(&self) -> Mood {
        if self.still_for >= self.settings.sleep_after.as_secs_f32() {
            Mood::Asleep
        } else if (GROOM_START..GROOM_START + GROOM_LENGTH)
            .contains(&(self.still_for % GROOM_PERIOD))
        {
            Mood::Grooming
        } else {
            Mood::Awake
        }
    }

    /// How long the current picture may stay on screen. `None` means it is in
    /// motion and wants every frame the display can show.
    pub fn frame_budget(&self) -> Option<Duration> {
        let in_motion = self.speed > 2.0
            || (self.cheese().is_some() && self.cursor_moved > 0.0)
            || self.gait.going > 0.02
            || self.groom > 0.0
            || self.bite != f32::from(self.carrying)
            || self.poke
                + self.lash
                + self.chomp
                + self.squeak
                + self.startle
                + self.wheel
                + self.wheel_left
                > 0.0
            || (self.mood() != Mood::Asleep && self.curl > 0.0)
            || self.particles.iter().any(|p| p.kind != ParticleKind::Z);
        match self.mood() {
            _ if in_motion => None,
            Mood::Grooming => None,
            Mood::Awake => Some(Duration::from_millis(50)),
            Mood::Asleep if self.curl < 0.95 => Some(Duration::from_millis(33)),
            Mood::Asleep => Some(Duration::from_millis(100)),
        }
    }

    /// The radius around the nose, in logical pixels, that a drawing must cover.
    pub fn reach(&self) -> f32 {
        let Build {
            head,
            trunk,
            tail_segment,
            ..
        } = self.build;
        let chain = head + trunk + tail_segment * TAIL_JOINTS as f32;
        (chain + 8.0) * self.settings.size
    }

    /// The tip of the nose on the screen.
    pub fn tip(&self) -> Vec2 {
        self.tip
    }

    /// 0 while there is no wheel, 1 when the mouse is well inside it.
    pub fn wheel(&self) -> f32 {
        self.wheel
    }

    /// Where the tip of the cheese is, if that is what the mouse runs after.
    pub fn cheese(&self) -> Option<Vec2> {
        (self.settings.role == Role::CheeseHunter).then_some(self.cursor)
    }

    pub fn is_carrying(&self) -> bool {
        self.carrying
    }

    pub fn particles(&self) -> &[Particle] {
        &self.particles
    }

    pub(crate) fn settings(&self) -> &Settings {
        &self.settings
    }

    pub(crate) fn build(&self) -> &Build {
        &self.build
    }

    /// Everything the renderer needs that is not a position.
    pub(crate) fn pose(&self) -> Pose {
        let asleep = self.mood() == Mood::Asleep;
        let [forefeet, hind_feet] = self.stance();
        let startle = self.startle / 0.55;
        Pose {
            clock: self.clock,
            gait: self.gait,

            curl: self.curl,
            poke: self.poke_progress(),
            poke_before: self.poke_before,
            lash: self.lash_progress(),
            lash_side: self.lash_side,
            thrown: self.thrown(),
            forefeet,
            hind_feet,
            chomp: pulse(self.chomp, 0.26),
            squeak: 1.0 - self.squeak / 0.45,
            squeaking: self.squeak > 0.0,
            startle,
            jolt: startle * ((1.0 - startle) / 0.12).min(1.0),
            groom: smooth(self.groom),
            eyes_shut: asleep || (self.clock % 3.7) < 0.12,
            ears_back: (self.speed / 1800.0).min(1.0),
            bite: smooth(self.bite),
            wheel: self.wheel,
            wheel_angle: self.wheel_angle,
            wheel_side: self.wheel_heading.x.signum(),
        }
    }
}

pub(crate) struct Pose {
    pub clock: f32,
    pub gait: Gait,
    pub curl: f32,
    /// Progress from 0 to 1, where it stays when there is nothing to poke.
    pub poke: f32,
    /// How much of the one before was over when this one began.
    pub poke_before: f32,
    /// The same for lashing the tail.
    pub lash: f32,
    pub lash_side: f32,
    /// See [`Pet::thrown`] and [`Pet::stance`].
    pub thrown: Vec3,
    pub forefeet: [lash::Footing; 2],
    pub hind_feet: [lash::Footing; 2],
    pub chomp: f32,
    /// Progress from 0 to 1.
    pub squeak: f32,
    pub squeaking: bool,
    pub startle: f32,
    /// The same for the body, which takes a moment to react.
    pub jolt: f32,
    /// See [`Pet::groom`].
    pub groom: f32,
    pub eyes_shut: bool,
    pub ears_back: f32,
    /// See [`Pet::bite`].
    pub bite: f32,
    pub wheel: f32,
    pub wheel_angle: f32,
    /// 1 if the stand is behind the mouse when it looks to the right, -1 if that is so
    /// when it looks to the left.
    pub wheel_side: f32,
}

/// The fraction of the way to a target to cover in `dt` when approaching it at
/// `rate` per second; the result does not depend on the frame rate.
fn ease(rate: f32, dt: f32) -> f32 {
    1.0 - (-rate * dt).exp()
}

/// From 0 to 1, where it stays, and without a jerk at either end.
pub(crate) fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Up and down again while a timer of `length` runs out.
fn pulse(left: f32, length: f32) -> f32 {
    (left / length * std::f32::consts::PI).sin().max(0.0)
}

#[cfg(test)]
mod tests;
