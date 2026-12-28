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
pub(crate) mod gallop;
mod idle;
mod nap;
mod particles;
pub(crate) mod pratfall;
pub(crate) mod rear;
mod spine;
pub(crate) mod wash;

pub use particles::{Kind as ParticleKind, Particle};

use crate::camera;
pub(crate) use build::Build;
use gait::Gait;
use glam::Vec2;
use idle::Idle;
pub(crate) use idle::Pastime;
use nap::{Chain, Nap};
use particles::Rng;
use pratfall::track;
use spine::LINKS;
pub(crate) use spine::Spine;
use std::f32::consts::TAU;
use std::time::Duration;

pub const TAIL_JOINTS: usize = 11;

/// How far the head may turn relative to the body, in radians.
const MAX_BEND: f32 = 1.15;
/// The same while curled up asleep.
const CURLED_BEND: f32 = 1.45;
/// How fast it gets up when it wakes, as a rate per second.
const GET_UP: f32 = 9.0;
/// How far each link of the trunk may turn against the one before it when it runs on
/// the spot or gets up. When it walks, the trunk is stiff.
const TRUNK_BEND: f32 = 0.5;
/// Where the hip joints are along the trunk.
pub(crate) const HIPS: f32 = 0.72;

/// How far each joint of the tail may turn, which keeps it from kinking.
const TAIL_BEND: f32 = 0.42;
/// How fast it may do so, in radians per second.
const TAIL_BEND_SPEED: f32 = 40.0;

/// In companion mode, how close the mouse comes to the cursor before it stops,
/// and how far the cursor has to get away before it sets off again.
const COMPANION_STOP: f32 = 26.0;
const COMPANION_START: f32 = 44.0;
/// The middle of the cheese as seen from the cursor, on the ground at size 1.0, and
/// the same two distances from there, which leave the nose next to the cheese.
const CHEESE_MIDDLE: Vec2 = Vec2::new(12.0, 17.0);
const CHEESE_STOP: f32 = 19.0;
const CHEESE_START: f32 = 34.0;

const DRAG_THRESHOLD: f32 = 6.0;
/// How long it takes to get the cheese out, and to eat it up, in seconds.
const BITE: f32 = 0.25;

/// How long it takes to poke at something with the nose, in seconds.
pub(crate) const POKE: f32 = 0.48;
/// The nose has struck when this much of it is over.
pub(crate) const POKED: f32 = 0.33;
/// When it may draw back for the next one.
const POKE_AGAIN: f32 = 0.42;

/// How long it goes on running after the last scroll event. Hyprland reports
/// scrolling at most every 0.3 s by default, so this has to bridge that.
const RUN_ON: f32 = 0.65;
/// To run the other way, it turns its head first, by so many radians per second. Its
/// forelegs step after it.
const RUN_LOOK: f32 = 11.0;
/// How much of its speed is left when it has to turn round completely.
const RUN_TURN: f32 = 0.2;
/// How far beside the cursor its nose gets at most, however often the user scrolls back.
const MAX_ASIDE: f32 = 50.0;
/// A nose faster than this, in ground pixels per second, has something else to do.
const RUN_ESCAPE: f32 = 320.0;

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
    /// What it does by chance follows from this number.
    pub seed: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            size: 1.0,
            head: 0.32,
            plumpness: 0.5,
            sleep_after: Duration::from_secs(20),
            role: Role::Pointer,
            seed: 0x9e37_79b9,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    Awake,
    /// It stands on its hind legs and sniffs at the air.
    Standing,
    /// It sits on its bottom and washes its face.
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
    pub(crate) neck: Vec2,
    pub(crate) rump: Vec2,
    /// The joints between those two.
    back: [Vec2; LINKS - 1],
    pub(crate) tail: [Vec2; TAIL_JOINTS],
    /// How far each link of the tail is turned against the one before.
    tail_bends: [f32; TAIL_JOINTS],

    speed: f32,
    gait: Gait,
    still_for: f32,
    idle: Idle,
    chasing: bool,

    /// 0 is stretched out, 1 is curled up asleep, `curl_side` says which way.
    curl: f32,
    curl_side: f32,
    /// How it lies down, and how far it has got with that.
    nap: Option<Nap>,

    /// 0 is on all fours, 1 is upright on its hind legs, and since when it is not on all
    /// fours.
    stand: f32,
    stood_for: f32,

    /// The same for sitting on its bottom with its forepaws at its face.
    groom: f32,
    groomed_for: f32,

    // These count down to zero.
    poke: f32,
    pratfall: f32,
    chomp: f32,
    squeak: f32,
    startle: f32,
    next_z: f32,

    /// How much of the poke before this one was over when this one began.
    poke_before: f32,
    /// Whether it has been asked to do so once more.
    poke_again: bool,

    /// Whether it has been asked to do so once more.
    pratfall_again: bool,
    /// The side on which the tail sweeps over the ground, as a factor.
    tail_side: f32,

    /// While the user scrolls, it runs on the spot: the ground slides away below it, as
    /// if it was the page. This is how fast it runs over that, in lengths of its trunk
    /// per second, and `gallop` is how much its body takes part in that, from 0 to 1.
    /// `run_down` is where it wants to, 1 for down the screen and -1 for up.
    run: f32,
    gallop: f32,
    feet: gallop::Feet,
    /// How far its nose is from the cursor, on the ground. The page does not move to the
    /// side, so neither may the feet that it turns round on.
    aside: Vec2,
    /// Which way round it goes if both are as long, as a factor. It is 0 while it looks
    /// where it runs, and will take the shorter one.
    run_side: f32,
    run_down: f32,
    run_left: f32,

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
            rng: Rng::new(settings.seed),
            clock: 0.0,
            tip: camera::to_screen(at),
            cursor,
            cursor_moved: 0.0,
            nose: at,
            neck,
            rump,
            back: std::array::from_fn(|i| neck.lerp(rump, (i + 1) as f32 / LINKS as f32)),
            tail,
            tail_bends: [0.0; TAIL_JOINTS],
            speed: 0.0,
            gait: Gait::new(build.trunk),
            still_for: 0.0,
            idle: Idle::default(),
            chasing: false,
            curl: 0.0,
            curl_side: 1.0,
            nap: None,
            stand: 0.0,
            stood_for: 0.0,
            groom: 0.0,
            groomed_for: 0.0,
            poke: 0.0,
            poke_before: 1.0,
            poke_again: false,
            pratfall: 0.0,
            pratfall_again: false,
            tail_side: 1.0,
            chomp: 0.0,
            squeak: 0.0,
            startle: 0.0,
            next_z: 0.0,
            run: 0.0,
            gallop: 0.0,
            feet: Default::default(),
            aside: Vec2::ZERO,
            run_side: 1.0,
            run_down: 1.0,
            run_left: 0.0,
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
        let sleep_after = self.settings.sleep_after.as_secs_f32();
        self.idle.update(self.still_for, sleep_after, &mut self.rng);
        if was_asleep && self.still_for == 0.0 {
            self.startle = 0.55;
        }

        for event in events {
            self.react(*event);
        }
        if self.speed > RUN_ESCAPE {
            self.run_left = 0.0;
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

        self.update_run(dt);
        self.update_curl(dt);
        self.update_stand(dt);
        self.update_groom(dt);
        if self.poke_again && self.poke_progress() >= POKE_AGAIN {
            self.poke_again = false;
            self.poke_before = self.poke_progress();
            self.poke = POKE;
        }
        self.update_pratfall(dt);
        self.follow_nose(old_nose, dt);
        self.update_particles(dt);

        for timer in [
            &mut self.cursor_moved,
            &mut self.poke,
            &mut self.chomp,
            &mut self.squeak,
            &mut self.startle,
            &mut self.run_left,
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
            .chain(&mut self.back)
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
                if self.pratfall == 0.0 {
                    self.start_pratfall();
                } else {
                    self.pratfall_again = true;
                }
            },
            Event::Release(_) => {},
            Event::Scroll(way) => {
                // It runs to where the user is going.
                self.run_down = if way < 0 { -1.0 } else { 1.0 };
                self.run_left = RUN_ON;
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

    /// Whether it wants to run on the spot, and can. It cannot while it sits.
    fn runs(&self) -> bool {
        self.run_left > 0.0 && self.pratfall == 0.0
    }

    fn update_run(&mut self, dt: f32) {
        let target = if self.runs() {
            // It is slow until its hind legs have come round.
            let back = self.back[LINKS - 2] - self.rump;
            let round = 0.5 + 0.5 * back.normalize_or_zero().y * self.run_down;
            gallop::SPEED * (RUN_TURN + (1.0 - RUN_TURN) * round * round)
        } else {
            0.0
        };
        // It stops faster than it gets going.
        let rate = if target < self.run { 30.0 } else { 12.0 };
        self.run += (target - self.run) * ease(rate, dt);
        let rate = if self.runs() { 14.0 } else { 9.0 };
        self.gallop += (f32::from(self.runs()) - self.gallop) * ease(rate, dt);
        if !self.runs() && self.gallop < 0.002 {
            (self.run, self.gallop) = (0.0, 0.0);
        }
    }

    fn update_curl(&mut self, dt: f32) {
        let busy = self.gallop + self.pratfall + self.stand + self.groom > 0.0;
        if self.mood() == Mood::Asleep && !busy {
            let mut nap = self.nap.unwrap_or_else(|| self.begin_nap());
            nap.time = (nap.time + dt).min(nap::TIME);
            (self.curl, self.curl_side) = (nap.curl().max(self.curl), nap.side);
            self.nap = Some(nap);
            return;
        }
        self.curl *= 1.0 - ease(GET_UP, dt);
        if self.curl < 0.002 {
            (self.curl, self.nap) = (0.0, None);
        }
    }

    fn begin_nap(&self) -> Nap {
        let chain = self.chain(self.nose);
        // The face looks at the viewer rather than hiding behind the body.
        let side = if chain.forward.x.abs() > 0.2 {
            chain.forward.x
        } else {
            self.bend()
        };
        Nap::new(chain.bends, if side < 0.0 { -1.0 } else { 1.0 })
    }

    /// Its back as seen from the `nose`, which is where the joints belong to.
    fn chain(&self, nose: Vec2) -> Chain {
        let [a, b, c] = self.back;
        Chain::new([self.rump, c, b, a, self.neck, nose].map(|place| place - nose))
    }

    /// Lies down or gets up again. The rump stays where it is, and the head goes to
    /// wherever the back takes it. All joints belong to the `nose`.
    fn bend_down(&mut self, nap: &Nap, nose: Vec2, dt: f32) {
        let s = self.settings.size;
        let mut chain = self.chain(nose);
        chain.bends = if self.mood() == Mood::Asleep {
            nap.bends()
        } else {
            let left = 1.0 - ease(GET_UP, dt);
            std::array::from_fn(|i| nap.stood[i] + (chain.bends[i] - nap.stood[i]) * left)
        };
        let (link, head) = (self.build.trunk / LINKS as f32 * s, self.build.head * s);
        let [rump, c, b, a, neck, moved] = chain.joints(link, head);
        self.aside += moved * nap.left;
        let place = |at: Vec2| at - moved + nose;
        self.rump = place(rump);
        self.neck = place(neck);
        self.back = [a, b, c].map(place);
        // The tail lies on the ground.
        for joint in &mut self.tail {
            *joint -= moved;
        }
    }

    fn most_bend(&self) -> f32 {
        MAX_BEND + (CURLED_BEND - MAX_BEND) * self.curl
    }

    /// The signed angle from the direction of the body to that of the head.
    fn bend(&self) -> f32 {
        (self.neck - self.rump).angle_to(self.nose - self.neck)
    }

    fn poke_progress(&self) -> f32 {
        1.0 - self.poke / POKE
    }

    fn start_pratfall(&mut self) {
        self.pratfall = pratfall::TIME;
        let (back, tail) = (
            self.rump - self.neck,
            self.tail[TAIL_JOINTS - 1] - self.rump,
        );
        self.tail_side = if back.perp_dot(tail) < 0.0 { -1.0 } else { 1.0 };
        self.run_left = 0.0;
    }

    fn update_pratfall(&mut self, dt: f32) {
        // Nothing can speed up a fall, but it gets up faster if it has to go on.
        let landed = self.pratfall_progress() > pratfall::LANDED;
        let hurry = match landed {
            true if self.pratfall_again || self.run_left > 0.0 => 1.0,
            true => self.hurry(),
            false => 0.0,
        };
        self.pratfall = (self.pratfall - (1.0 + 1.5 * hurry) * dt).max(0.0);
        if self.pratfall == 0.0 && self.pratfall_again {
            self.pratfall_again = false;
            self.start_pratfall();
        }
    }

    fn pratfall_progress(&self) -> f32 {
        1.0 - self.pratfall / pratfall::TIME
    }

    /// From 0 to 1, where it is running rather than walking.
    fn hurry(&self) -> f32 {
        ((self.speed / self.settings.size - 60.0) / 190.0).clamp(0.0, 1.0)
    }

    /// Lets the body and the tail follow the nose, which has moved from `old`.
    fn follow_nose(&mut self, old: Vec2, dt: f32) {
        let (new, s) = (self.nose, self.settings.size);
        if let Some(nap) = self.nap {
            self.bend_down(&nap, old, dt);
        }
        let run = self.run * self.build.trunk * s * dt;
        let travelled = new.distance(old) + run;
        self.gait.update(travelled / s, self.gallop, dt);
        // In steps that are short compared to the head. Turning back, the nose would
        // jump over the neck otherwise, and the body to the other side.
        let steps = (travelled / (1.5 * s)).ceil().clamp(1.0, 100.0);
        let mut over_ground = new - old;
        let mut way = Vec2::ZERO;
        if self.aside != Vec2::ZERO {
            // The pointer takes the nose along if it moves, and the feet with it. They
            // would stay behind otherwise and stretch the legs out to the side.
            // Lying down takes it away, and getting up brings it back.
            let stays = self.runs() || self.nap.is_some();
            let rest = if stays { 0.0 } else { 9.0 * dt };
            let hold = if self.nap.is_some() { 14.0 } else { 6.0 } * s;
            let left = (-rest - new.distance(old) / hold).exp();
            let back = self.aside * (left - 1.0);
            self.aside += back;
            if let Some(nap) = &mut self.nap {
                nap.left *= left;
            } else if !self.runs() && self.aside.length() < 0.02 * s {
                self.aside = Vec2::ZERO;
            }
            if new == old {
                over_ground += back;
            }
        }
        for i in 1..=steps as usize {
            if self.gallop > 0.0 {
                self.nose = old.lerp(new, (i - 1) as f32 / steps);
                let (step, got) = self.run_on(run / steps, dt / steps);
                way = step;
                over_ground += got;
            }
            self.nose = old.lerp(new, i as f32 / steps);
            self.update_spine();
            self.update_tail(dt / steps);
        }
        self.nose = new;
        if self.gallop > 0.0 {
            let (spine, speed) = (self.spine(), self.run * self.build.trunk);
            let (feet, done) = (&mut self.feet, self.gait.done);
            gallop::step(feet, &self.build, &spine, done, over_ground / s, speed, way);
        } else {
            self.feet = gallop::rest(&self.build, &self.spine());
        }
    }

    /// Runs on by a `step`, after which the nose is as far up or down the screen as
    /// before. Says which way that was and how far the nose got over the ground.
    fn run_on(&mut self, step: f32, dt: f32) -> (Vec2, Vec2) {
        let s = self.settings.size;
        let chest = (self.neck - self.back[0]).normalize_or(Vec2::NEG_Y);
        let head = (self.nose - self.neck).normalize_or(chest);
        let bend = chest.angle_to(head);
        // Its nose has to get back to the cursor.
        let back = (-self.aside.x / (25.0 * s)).clamp(-0.9, 0.9);
        let mut left = head.angle_to(Vec2::new(back, self.run_down));
        if left.abs() < 0.5 {
            self.run_side = 0.0;
        } else if left.abs() < 2.6 || self.run_side == 0.0 {
            self.run_side = if left < 0.0 { -1.0 } else { 1.0 };
        } else if left * self.run_side < 0.0 {
            left += TAU * self.run_side;
        }
        let most = if self.runs() { RUN_LOOK * dt } else { 0.0 };
        let limit = self.most_bend();
        let look = (bend + left.clamp(-most, most)).clamp(-limit, limit);
        let head = Vec2::from_angle(look).rotate(chest);
        // It turns while its back is bent.
        let push = 1.0 + 0.8 * look.sin().abs() * gallop::bent(self.gait.done + 0.06);
        let neck = self.neck + head * step * push;
        let nose = neck + head * self.build.head * s;
        let got = nose - self.nose;
        self.aside.x = (self.aside.x + got.x).clamp(-MAX_ASIDE * s, MAX_ASIDE * s);
        self.neck = neck;
        for place in [&mut self.neck, &mut self.rump]
            .into_iter()
            .chain(&mut self.back)
            .chain(&mut self.tail)
        {
            *place -= got;
        }
        (head, got)
    }

    /// The line of its back at size 1.0, seen from the tip of the nose.
    pub(crate) fn spine(&self) -> Spine {
        let place = |p: Vec2| (p - self.nose) / self.settings.size;
        let mut joints = [place(self.neck); LINKS + 1];
        for (joint, at) in joints[1..].iter_mut().zip(self.back) {
            *joint = place(at);
        }
        joints[LINKS] = place(self.rump);
        let head = (self.nose - self.neck).normalize_or(Vec2::NEG_Y);
        Spine::new(head, joints, self.build.trunk)
    }

    fn update_spine(&mut self) {
        let s = self.settings.size;
        let mut head = (self.nose - self.neck).normalize_or(Vec2::NEG_Y);
        // Pushed back in a perfectly straight line, it would never begin to turn round.
        let pushed = 1.0 - self.nose.distance(self.neck) / (self.build.head * s);
        let side = if head.angle_to(self.neck - self.rump) < 0.0 {
            1.0
        } else {
            -1.0
        };
        head = Vec2::from_angle(0.05 * side * pushed.max(0.0)).rotate(head);
        self.neck = self.nose - head * self.build.head * s;

        let limit = self.most_bend();
        let link = self.build.trunk * s / LINKS as f32;
        if self.gallop + self.curl > 0.0 {
            // Every link follows the one before it.
            let (mut before, mut forward) = (self.neck, head);
            for (i, joint) in self.back.iter_mut().chain([&mut self.rump]).enumerate() {
                let most = if i == 0 {
                    limit
                } else {
                    TRUNK_BEND * self.gallop.max(self.curl)
                };
                let bend = forward.angle_to((before - *joint).normalize_or(forward));
                forward = Vec2::from_angle(bend.clamp(-most, most)).rotate(forward);
                *joint = before - forward * link;
                before = *joint;
            }
            return;
        }
        let body = (self.neck - self.rump).normalize_or(head);
        let bend = body.angle_to(head);
        let body = Vec2::from_angle(-bend.clamp(-limit, limit)).rotate(head);
        self.rump = self.neck - body * self.build.trunk * s;
        for (i, joint) in self.back.iter_mut().enumerate() {
            *joint = self.neck - body * link * (i + 1) as f32;
        }
    }

    fn update_tail(&mut self, dt: f32) {
        let s = self.settings.size;
        let rump = self.rump;
        let back = (rump - self.back[LINKS - 2]).normalize_or(Vec2::Y);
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

    fn update_stand(&mut self, dt: f32) {
        let change = if self.mood() == Mood::Standing {
            dt / rear::RAISE
        } else if self.still_for > idle::FIRST.start {
            -dt / rear::DROP
        } else {
            -dt / rear::HURRY
        };
        self.stand = (self.stand + change).clamp(0.0, 1.0);
        self.stood_for = if self.stand > 0.0 {
            self.stood_for + dt
        } else {
            0.0
        };
    }

    fn update_groom(&mut self, dt: f32) {
        let change = if self.mood() == Mood::Grooming {
            dt / wash::RAISE
        } else if self.still_for > idle::FIRST.start {
            -dt / wash::DROP
        } else {
            -dt / wash::HURRY
        };
        self.groom = (self.groom + change).clamp(0.0, 1.0);
        if self.groom == 0.0 {
            self.groomed_for = 0.0;
        } else if change > 0.0 {
            // Whatever comes up stops the paws where they are.
            self.groomed_for += dt;
        }
    }

    fn update_particles(&mut self, dt: f32) {
        if self.mood() == Mood::Asleep && self.curl > 0.99 {
            self.next_z -= dt;
            if self.next_z <= 0.0 {
                self.next_z = 1.6;
                let at = self.neck + self.aside;
                self.particles
                    .push(Particle::z(at, self.settings.size, &mut self.rng));
            }
        }
        for particle in &mut self.particles {
            particle.update(dt);
        }
        self.particles.retain(Particle::alive);
    }

    /// Makes sure what it does next, and when, in seconds since it was left alone.
    #[cfg(test)]
    pub(crate) fn plan(&mut self, pastime: Pastime, start: f32) {
        self.idle.plan(pastime, start);
    }

    pub fn mood(&self) -> Mood {
        if self.still_for >= self.settings.sleep_after.as_secs_f32() {
            return Mood::Asleep;
        }
        match self.idle.doing() {
            Some(Pastime::Stand) => Mood::Standing,
            Some(Pastime::Wash) => Mood::Grooming,
            None => Mood::Awake,
        }
    }

    /// How long the current picture may stay on screen. `None` means it is in
    /// motion and wants every frame the display can show.
    pub fn frame_budget(&self) -> Option<Duration> {
        let in_motion = self.speed > 2.0
            || (self.cheese().is_some() && self.cursor_moved > 0.0)
            || self.gait.going > 0.02
            || self.stand > 0.0
            || self.groom > 0.0
            || self.bite != f32::from(self.carrying)
            || self.poke
                + self.pratfall
                + self.chomp
                + self.squeak
                + self.startle
                + self.gallop
                + self.run_left
                > 0.0
            || (self.mood() != Mood::Asleep && (self.curl > 0.0 || self.aside != Vec2::ZERO))
            || self.nap.is_some_and(|nap| nap.time < nap::TIME)
            || self.particles.iter().any(|p| p.kind != ParticleKind::Z);
        match self.mood() {
            _ if in_motion => None,
            Mood::Standing | Mood::Grooming => None,
            Mood::Awake => Some(Duration::from_millis(50)),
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
        let asleep = self.mood() == Mood::Asleep && self.curl > 0.1;
        let washing = self.groom > 0.5 && wash::shuts_its_eyes(self.groomed_for);
        let startle = self.startle / 0.55;
        Pose {
            clock: self.clock,
            gait: self.gait,
            gallop: self.gallop,
            effort: 0.6 + 0.4 * self.run / gallop::SPEED,
            feet: self.feet,
            aside: self.aside / self.settings.size,

            curl: self.curl,
            poke: self.poke_progress(),
            poke_before: self.poke_before,
            pratfall: self.pratfall_progress(),
            tail_side: self.tail_side,
            chomp: pulse(self.chomp, 0.26),
            squeak: 1.0 - self.squeak / 0.45,
            squeaking: self.squeak > 0.0,
            startle,
            jolt: startle * ((1.0 - startle) / 0.12).min(1.0),
            stand: smooth(self.stand),
            stood_for: self.stood_for,
            groom: smooth(self.groom),
            groomed_for: self.groomed_for,
            eyes_shut: asleep || washing || (self.clock % 3.7) < 0.12,
            ears_back: (self.speed / 1800.0).min(1.0),
            bite: smooth(self.bite),
        }
    }
}

pub(crate) struct Pose {
    pub clock: f32,
    pub gait: Gait,
    /// How much its whole body takes part in the running, how much of an effort that
    /// is, and where its feet are then.
    pub gallop: f32,
    pub effort: f32,
    pub feet: gallop::Feet,
    /// See [`Pet::aside`].
    pub aside: Vec2,
    pub curl: f32,
    /// Progress from 0 to 1, where it stays when there is nothing to poke.
    pub poke: f32,
    /// How much of the one before was over when this one began.
    pub poke_before: f32,
    /// The same for falling on its bottom.
    pub pratfall: f32,
    /// See [`Pet::tail_side`].
    pub tail_side: f32,
    pub chomp: f32,
    /// Progress from 0 to 1.
    pub squeak: f32,
    pub squeaking: bool,
    pub startle: f32,
    /// The same for the body, which takes a moment to react.
    pub jolt: f32,
    /// See [`Pet::stand`].
    pub stand: f32,
    pub stood_for: f32,
    /// See [`Pet::groom`].
    pub groom: f32,
    pub groomed_for: f32,
    pub eyes_shut: bool,
    pub ears_back: f32,
    /// See [`Pet::bite`].
    pub bite: f32,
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
