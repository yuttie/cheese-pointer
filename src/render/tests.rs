use super::mouse::{FORELEG, HIND_LEG, Model};
use super::*;
use crate::camera::{TO_VIEWER, project};
use crate::pet::{Button, Event, Pastime, Settings, gallop, pratfall};
use glam::Vec3;
use std::f32::consts::{PI, TAU};
use std::ops::Range;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Duration;
use tiny_skia::Pixmap;

const FRAME: Duration = Duration::from_micros(16_667);

/// The usual build and the extremes that the program accepts.
fn builds() -> [Settings; 5] {
    let usual = Settings::default();
    [
        (usual.head, usual.plumpness),
        (0.28, 0.0),
        (0.28, 1.0),
        (0.45, 0.0),
        (0.45, 1.0),
    ]
    .map(|(head, plumpness)| Settings {
        head,
        plumpness,
        ..usual
    })
}

#[test]
fn coats_are_parsed_by_name_and_by_hex() {
    assert_eq!("gray".parse(), Ok(Coat::default()));
    assert_eq!("#ff8000".parse(), Ok(Coat::from_fur(255, 128, 0)));
    for bad in ["", "plaid", "#fff", "#gggggg", "ff8000", "#+12345"] {
        assert!(bad.parse::<Coat>().is_err(), "{bad} was accepted");
    }
}

/// Draws the pet with just enough room around it, the nose in the middle.
fn picture(pet: &Pet, scale: f32) -> Pixmap {
    let reach = pet.reach().ceil();
    let origin = pet.tip() - Vec2::splat(reach);
    let side = (2.0 * reach * scale) as u32;
    let mut pixmap = Pixmap::new(side, side).unwrap();
    draw(pet, &Look::default(), &mut pixmap.as_mut(), origin, scale);
    pixmap
}

fn alpha(pixmap: &Pixmap, x: u32, y: u32) -> u8 {
    pixmap.pixel(x, y).unwrap().alpha()
}

fn assert_nothing_is_cut_off(pixmap: &Pixmap, what: &str) {
    let end = pixmap.width() - 1;
    for i in 0..=end {
        for (x, y) in [(i, 0), (i, end), (0, i), (end, i)] {
            assert_eq!(alpha(pixmap, x, y), 0, "{what} is cut off at {x},{y}");
        }
    }
}

#[test]
fn nothing_is_ever_cut_off() {
    std::thread::scope(|threads| {
        for heading in 0..16 {
            let way = Vec2::from_angle(heading as f32 * std::f32::consts::TAU / 16.0);
            threads.spawn(move || {
                for settings in builds() {
                    live_through_everything(way, settings);
                }
            });
        }
    });
}

fn live_through_everything(way: Vec2, settings: Settings) {
    let settings = Settings {
        size: 1.5,
        sleep_after: Duration::from_secs(3),
        ..settings
    };
    let mut pet = Pet::new(settings, Vec2::ZERO);
    let mut nose = Vec2::ZERO;
    let mut check = |what: &str, frames: usize, speed: f32, events: &[Event]| {
        for frame in 0..frames {
            nose += way * speed;
            pet.update(FRAME, nose, if frame == 0 { events } else { &[] });
            if frame % 5 == 0 {
                assert_nothing_is_cut_off(&picture(&pet, 1.0), what);
            }
        }
    };
    check("running", 40, 9.0, &[]);
    check("biting", 20, 0.0, &[Event::Press(Button::Left)]);
    check("carrying", 20, 3.0, &[]);
    check("dropping", 20, 0.0, &[Event::Release(Button::Left)]);
    check("falling", 75, 0.0, &[Event::Press(Button::Middle)]);
    check("running on the spot", 45, 0.0, &[Event::Scroll(1)]);
    check("turning round on the spot", 60, 0.0, &[Event::Scroll(-1)]);
    check("sleeping", 400, 0.0, &[]);
    check("waking", 30, 1.0, &[]);
}

#[test]
fn the_hot_spot_is_at_the_nose_whichever_way_it_faces() {
    for settings in builds() {
        for heading in 0..32 {
            assert_the_nose_is_at_the_hot_spot(settings, heading, 4.0, &[]);
        }
    }
}

#[test]
fn the_hot_spot_is_at_the_nose_at_full_speed() {
    for heading in 0..32 {
        assert_the_nose_is_at_the_hot_spot(Settings::default(), heading, 9.0, &[]);
    }
}

#[test]
fn the_cheese_does_not_hide_the_nose() {
    let press = [Event::Press(Button::Left)];
    for heading in 0..32 {
        assert_the_nose_is_at_the_hot_spot(Settings::default(), heading, 4.0, &press);
    }
}

#[test]
fn the_nose_stays_in_sight_when_it_sleeps() {
    let settings = Settings {
        sleep_after: Duration::from_secs(1),
        ..Settings::default()
    };
    for heading in 0..32 {
        let way = Vec2::from_angle(heading as f32 * std::f32::consts::TAU / 32.0);
        let mut pet = Pet::new(settings, Vec2::ZERO);
        for i in 0..300 {
            pet.update(FRAME, way * i.min(40) as f32 * 4.0, &[]);
        }
        assert!(pet.pose().curl > 0.9);
        let nose = crate::camera::to_screen(pet.pose().aside);
        assert!(nose.length() > 8.0, "it is still at the cursor");
        let seen = is_nose_at(&picture(&pet, 2.0), nose * 2.0);
        assert!(seen, "the nose is hidden, heading {heading}");
    }
}

fn is_nose_in_the_middle(pixmap: &Pixmap) -> bool {
    is_nose_at(pixmap, Vec2::ZERO)
}

/// Whether the nose is so many pixels from the middle.
fn is_nose_at(pixmap: &Pixmap, place: Vec2) -> bool {
    let middle = place.as_ivec2() + pixmap.width() as i32 / 2;
    (-6..=6).any(|x| {
        (-6..=6).any(|y| {
            let pixel = pixmap.pixel((middle.x + x) as u32, (middle.y + y) as u32);
            let color = pixel.unwrap().demultiply();
            color.red() > color.green().saturating_add(60)
        })
    })
}

#[test]
fn a_click_draws_the_nose_back_and_thrusts_it_at_the_hot_spot() {
    let up_left = Vec2::NEG_ONE.normalize();
    for way in [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y, up_left] {
        let mut pet = Pet::new(Settings::default(), Vec2::ZERO);
        for i in 0..60 {
            pet.update(FRAME, way * i as f32 * 4.0, &[]);
        }
        let here = pet.tip();
        for _ in 0..60 {
            pet.update(FRAME, here, &[]);
        }
        let mut seen = String::new();
        for i in 0..36 {
            let press = [Event::Press(Button::Left)];
            pet.update(FRAME, here, if i == 0 { &press } else { &[] });
            let there = is_nose_in_the_middle(&picture(&pet, 2.0));
            seen.push(if there { '#' } else { '.' });
        }
        // It is away for a moment, then it hits and stays.
        let away = seen.trim_matches('#');
        assert!((4..=9).contains(&away.len()), "{way}: {seen}");
        assert!(!away.contains('#'), "{way}: {seen}");
        assert!(
            seen.starts_with('#') && seen.ends_with('#'),
            "{way}: {seen}"
        );
    }
}

fn assert_the_nose_is_at_the_hot_spot(
    settings: Settings,
    heading: usize,
    speed: f32,
    events: &[Event],
) {
    let way = Vec2::from_angle(heading as f32 * std::f32::consts::TAU / 32.0);
    let mut pet = Pet::new(settings, Vec2::ZERO);
    for i in 0..60 {
        let events = if i == 5 { events } else { &[] };
        pet.update(FRAME, way * i as f32 * speed, events);
    }
    let pixmap = picture(&pet, 1.0);
    let middle = pixmap.width() as i32 / 2;
    let close = |from: i32, to: i32| {
        (from..=to).any(|d| {
            let p = way * d as f32;
            let (x, y) = (middle + p.x.round() as i32, middle + p.y.round() as i32);
            alpha(&pixmap, x as u32, y as u32) == 255
        })
    };
    assert!(
        close(-3, 1),
        "nothing at the hot spot, heading {heading}, {settings:?}"
    );
    // Large enough for the colour of the nose not to blend with the fur.
    let pixmap = picture(&pet, 2.0);
    assert!(
        is_nose_in_the_middle(&pixmap),
        "the nose is hidden, heading {heading}, {settings:?}"
    );
    assert!(
        !close(5, 14),
        "something is in front of it, heading {heading}, {settings:?}"
    );
}

/// Where all of its body is. The tip of the nose stays where the cursor is.
fn landmarks(pet: &Pet) -> Vec<(&'static str, Vec3)> {
    let pose = pet.pose();
    let mut marks = Model::new(pet, &pose).landmarks(&pose);
    for (_, at) in &mut marks {
        *at += pet.nose.extend(0.0) / pet.settings().size;
    }
    marks
}

/// What the user does.
#[derive(Clone, Copy, Debug)]
enum Act {
    Press(Button),
    Scroll(i32),
    /// Moves on for half a second by that much a second, seen from where it looks.
    Move(Vec2),
    Drag,
}

/// The farthest that a part of the body gets in a millisecond while the user does two
/// things, having left it alone to do something after 5 s. In so short a time, nothing
/// gets far, unless it jumps.
fn fastest_part(way: Vec2, pastime: Option<Pastime>, acts: [(f32, Act); 2]) -> (f32, &'static str) {
    const STEP: f32 = 0.001;
    let (mut events, mut moves) = (vec![], vec![]);
    for (at, act) in acts {
        match act {
            Act::Press(button) => {
                events.push((at, Event::Press(button)));
                events.push((at + 0.07, Event::Release(button)));
            },
            Act::Scroll(by) => events.push((at, Event::Scroll(by))),
            Act::Move(by) => moves.push((at, by)),
            Act::Drag => {
                events.push((at, Event::Press(Button::Left)));
                events.push((at + 0.55, Event::Release(Button::Left)));
                moves.push((at + 0.03, Vec2::X * 300.0));
            },
        }
    }
    let mut pet = Pet::new(Settings::default(), Vec2::ZERO);
    let mut cursor = Vec2::ZERO;
    for _ in 0..60 {
        cursor += way * 5.0;
        pet.update(FRAME, cursor, &[]);
    }
    let (start, end) = (acts[0].0, acts[1].0 + 1.5);
    let waiting = (start / FRAME.as_secs_f32()) as usize;
    for i in 0..waiting {
        pet.update(FRAME, cursor, &[]);
        if let (0, Some(pastime)) = (i, pastime) {
            pet.plan(pastime, 5.0);
        }
    }
    let mut fastest = (0.0, "");
    let mut before = landmarks(&pet);
    let mut now = waiting as f32 * FRAME.as_secs_f32();
    while now < end {
        let due = |at: f32| (now..now + STEP).contains(&at);
        let due: Vec<Event> = (events.iter().filter(|e| due(e.0))).map(|e| e.1).collect();
        for (at, by) in &moves {
            if (*at..at + 0.5).contains(&now) {
                cursor += way.rotate(*by) * STEP;
            }
        }
        pet.update(Duration::from_secs_f32(STEP), cursor, &due);
        let after = landmarks(&pet);
        for ((part, from), (_, to)) in before.iter().zip(&after) {
            let far = from.distance(*to);
            if far > fastest.0 {
                fastest = (far, part);
            }
        }
        before = after;
        now += STEP;
    }
    fastest
}

#[test]
fn no_part_of_it_ever_jumps() {
    let acts = [
        Act::Press(Button::Left),
        Act::Press(Button::Right),
        Act::Press(Button::Middle),
        Act::Scroll(1),
        Act::Scroll(-1),
        Act::Move(Vec2::X * 250.0),
        Act::Move(Vec2::NEG_X * 400.0),
        Act::Move(Vec2::Y * 700.0),
        Act::Drag,
    ];
    let mut cases = vec![];
    for way in [(1.0, 0.3), (-0.4, 1.0), (-0.7, -0.8)] {
        let way = Vec2::from(way).normalize();
        // Awake, standing up, standing, sitting down, washing its face with one paw and
        // with both, about to curl up, and asleep.
        let (stand, wash) = (Some(Pastime::Stand), Some(Pastime::Wash));
        for (pastime, start, gaps) in [
            (None, 1.0, &[0.05, 0.13, 0.3, 0.6, 1.1][..]),
            (stand, 5.3, &[0.05]),
            (stand, 6.6, &[0.05, 0.15]),
            (wash, 5.2, &[0.05]),
            (wash, 6.6, &[0.05]),
            (wash, 7.3, &[0.05, 0.15]),
            (None, 20.5, &[0.05, 0.3]),
            (None, 26.0, &[0.05]),
        ] {
            for (first, second, gap) in acts.iter().flat_map(|a| {
                (acts.iter()).flat_map(move |b| gaps.iter().map(move |gap| (*a, *b, gap)))
            }) {
                cases.push((way, pastime, [(start, first), (start + gap, second)]));
            }
        }
    }
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(4, usize::from);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while let Some(&(way, pastime, acts)) = cases.get(next.fetch_add(1, Relaxed)) {
                    let (far, part) = fastest_part(way, pastime, acts);
                    assert!(
                        far < 4.5,
                        "its {part} jumps by {far}, {way}, {pastime:?}, {acts:?}"
                    );
                }
            });
        }
    });
}

#[test]
fn it_turns_round_instead_of_flipping_over() {
    for speed in [3.0, 8.0, 13.0, 18.0, 25.0, 40.0] {
        let mut pet = Pet::new(Settings::default(), Vec2::ZERO);
        let mut cursor = Vec2::ZERO;
        for i in 0..600 {
            // To and fro, never quite along the same line.
            let back = i / 20 % 2 == 1;
            let way = Vec2::from_angle(if back { PI + 0.1 } else { 0.0 });
            cursor += way * speed;
            let rump = pet.rump;
            pet.update(FRAME, cursor, &[]);
            let beyond = pet.rump.distance(rump) - speed;
            assert!(
                beyond < 15.0,
                "the rump jumps by {beyond} more than the cursor at {speed}, frame {i}"
            );
        }
    }
}

#[test]
fn it_turns_round_when_the_pointer_goes_straight_back() {
    for speed in [3.0, 10.0, 20.0, 40.0] {
        let mut pet = Pet::new(Settings::default(), Vec2::ZERO);
        let mut cursor = Vec2::ZERO;
        while cursor.x < 400.0 {
            cursor.x += speed;
            pet.update(FRAME, cursor, &[]);
        }
        let turned = cursor.x - 80.0;
        while cursor.x > turned {
            cursor.x -= speed;
            pet.update(FRAME, cursor, &[]);
        }
        let ahead = (pet.nose - pet.neck).normalize();
        assert!(ahead.x < -0.5, "it still looks {ahead} at {speed}");
    }
}

/// The farthest that any joint of its forelegs gets within a frame, as seen from the
/// nose at size 1.0, `since` then. It is left alone and washes its face after 5 s, but
/// for moving on at `speed` pixels a frame and for `events`, both `at` a time.
fn fastest_foreleg(settings: Settings, since: f32, at: f32, speed: f32, events: &[Event]) -> f32 {
    let mut pet = Pet::new(settings, Vec2::ZERO);
    pet.plan(Pastime::Wash, 5.0);
    let joints = |pet: &Pet| {
        let pose = pet.pose();
        let model = Model::new(pet, &pose);
        [-1.0, 1.0].map(|side| model.front_leg_at(&pose, side).0)
    };
    let (mut cursor, mut fastest) = (Vec2::ZERO, 0.0_f32);
    let mut before = joints(&pet);
    let start = (at / FRAME.as_secs_f32()) as usize;
    for i in 0..start + 180 {
        if (start..start + 60).contains(&i) {
            cursor.x -= speed;
        }
        pet.update(FRAME, cursor, if i == start { events } else { &[] });
        let now = joints(&pet);
        if i as f32 * FRAME.as_secs_f32() > since {
            for (before, now) in before.iter().flatten().zip(now.iter().flatten()) {
                fastest = fastest.max(before.distance(*now));
            }
        }
        before = now;
    }
    fastest
}

#[test]
fn its_forepaws_do_not_jump_to_its_face_and_back() {
    let click = [Event::Press(Button::Left), Event::Release(Button::Left)];
    for settings in builds() {
        // Until it has washed its face and fallen asleep.
        let sleepy = Settings {
            sleep_after: Duration::from_secs(10),
            ..settings
        };
        let alone = fastest_foreleg(sleepy, 4.0, 12.0, 0.0, &[]);
        assert!(alone < 3.5, "{alone}, {settings:?}");

        // Whatever makes it stop is hardly faster than when it was not grooming, though
        // they may have to come from behind its ears.
        for (speed, events) in [(1.0, &[][..]), (0.0, &click)] {
            let usual = fastest_foreleg(settings, 4.0, 4.0, speed, events);
            for at in [5.1, 5.3, 6.0, 6.5, 7.2, 7.4, 8.9] {
                let fastest = fastest_foreleg(settings, at, at, speed, events);
                assert!(fastest < usual + 1.5, "{at}: {fastest}, {settings:?}");
            }
        }
    }
}

#[test]
fn it_casts_a_shadow_to_the_lower_right() {
    let mut pet = Pet::new(Settings::default(), Vec2::ZERO);
    for i in 0..60 {
        pet.update(FRAME, Vec2::Y * i as f32 * 4.0, &[]);
    }
    let pixmap = picture(&pet, 1.0);
    let middle = pixmap.width() as i32 / 2;
    let shade = |x: i32, y: i32| {
        let pixel = pixmap.pixel((middle + x) as u32, (middle + y) as u32);
        let color = pixel.unwrap();
        (color.red() == 0 && color.green() == 0 && color.blue() == 0) as u8 * color.alpha()
    };
    assert!((80..200).contains(&shade(3, 6)), "{}", shade(3, 6));
    assert_eq!(shade(-8, 6), 0);
}

/// Clicks the wheel when the mouse has come to rest, heading that way, and calls
/// `check` for every frame until it is at rest again.
fn fall(settings: Settings, way: Vec2, mut check: impl FnMut(&Pet, f32)) {
    let mut pet = Pet::new(settings, Vec2::ZERO);
    for i in 0..90 {
        pet.update(FRAME, way * (i as f32).min(50.0) * 5.0, &[]);
    }
    for frame in 0..(pratfall::TIME * 60.0) as usize {
        let press = [Event::Press(Button::Middle)];
        let events = if frame == 0 { &press[..] } else { &[] };
        pet.update(FRAME, way * 250.0, events);
        check(&pet, (frame + 1) as f32 * FRAME.as_secs_f32());
    }
}

/// The distance between two lines.
fn gap(a: [Vec3; 2], b: [Vec3; 2]) -> f32 {
    let along = |line: [Vec3; 2]| (0..=10).map(move |i| line[0].lerp(line[1], i as f32 / 10.0));
    (along(a).flat_map(|p| along(b).map(move |q| p.distance(q)))).fold(f32::MAX, f32::min)
}

/// All builds, heading everywhere.
fn everywhere() -> impl Iterator<Item = (Settings, Vec2)> {
    builds().into_iter().flat_map(|settings| {
        (0..12).map(move |i| (settings, Vec2::from_angle(i as f32 / 12.0 * TAU)))
    })
}

/// The joints of the hind legs and of the forelegs.
fn legs(pet: &Pet) -> [[[Vec3; 4]; 2]; 2] {
    let pose = pet.pose();
    let model = Model::new(pet, &pose);
    [
        [-1.0, 1.0].map(|side| model.hind_leg_at(&pose, side).0),
        [-1.0, 1.0].map(|side| model.front_leg_at(&pose, side).0),
    ]
}

/// Compares the bones of the legs and of the tail to how long they were at first.
fn assert_bones_are_as_long(pet: &Pet, usual: &mut Option<Vec<f32>>, t: f32) {
    let model = Model::new(pet, &pet.pose());
    let mut bones: Vec<[Vec3; 2]> = (legs(pet).iter().flatten())
        .flat_map(|leg| leg.windows(2).map(|bone| [bone[0], bone[1]]))
        .collect();
    bones.extend(model.tail().windows(2).map(|link| [link[0], link[1]]));
    let lengths: Vec<f32> = bones.iter().map(|[a, b]| a.distance(*b)).collect();
    let usual = usual.get_or_insert(lengths.clone());
    for (i, (now, usual)) in lengths.iter().zip(usual).enumerate() {
        let off = (now / *usual - 1.0).abs();
        let settings = pet.settings();
        assert!(
            off < 0.075,
            "bone {i} is {now}, not {usual}, after {t} s, {settings:?}"
        );
    }
}

#[test]
fn its_bones_keep_their_lengths_when_it_falls() {
    for (settings, way) in everywhere() {
        let mut usual = None;
        fall(settings, way, |pet, t| {
            assert_bones_are_as_long(pet, &mut usual, t);
        });
    }
}

#[test]
fn its_feet_stand_still_while_they_are_on_the_ground() {
    for (settings, way) in everywhere() {
        let mut places = vec![];
        fall(settings, way, |pet, t| {
            // The toes stay when it is on tiptoe.
            places.push((t, legs(pet).map(|legs| legs.map(|leg| leg[3]))));
        });
        // For the hind feet and for the forefeet.
        let grounded: [&[Range<f32>]; 2] =
            [&[0.0..0.13, 0.78..0.89, 1.04..2.0], &[0.0..0.09, 1.07..2.0]];
        for (kind, times) in grounded.iter().enumerate() {
            for time in *times {
                let stands: Vec<_> = places.iter().filter(|(t, _)| time.contains(t)).collect();
                let (_, last) = stands[stands.len() - 1];
                for (t, feet) in &stands {
                    for i in 0..2 {
                        let slid = feet[kind][i].distance(last[kind][i]);
                        assert!(slid < 1.2, "{slid}, {kind}, {t} s, {way}, {settings:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn it_leaps_and_sits_down_on_the_ground() {
    for (settings, way) in everywhere() {
        let bottom = |pet: &Pet| Model::new(pet, &pet.pose()).bottom();
        let mut highest = 0.0_f32;
        fall(settings, way, |pet, t| {
            let bottom = bottom(pet);
            highest = highest.max(bottom);
            assert!(
                bottom > -2.2,
                "it sinks to {bottom} after {t} s, {settings:?}"
            );
            if (0.32..0.65).contains(&t) {
                assert!(
                    bottom < 0.5,
                    "it floats at {bottom} after {t} s, {settings:?}"
                );
            }
        });
        assert!((9.0..20.0).contains(&highest), "{highest}, {settings:?}");
    }
}

#[test]
fn it_sits_down_on_the_hot_spot_with_its_tail_between_its_legs() {
    for (settings, way) in everywhere() {
        fall(settings, way, |pet, t| {
            if !(0.37..0.62).contains(&t) {
                return;
            }
            let model = Model::new(pet, &pet.pose());
            let off = project(model.seat()).distance(project(model.nose));
            assert!(
                off < 2.0,
                "it is {off} off after {t} s, {way}, {settings:?}"
            );

            let [[left, right], _] = legs(pet);
            let tail = model.tail();
            // Seen from above, it passes the heels on the inside and gets far ahead.
            let aside = |at: Vec3| way.perp_dot(at.truncate());
            let ahead = |at: Vec3| way.dot(at.truncate());
            let heels = [left[2], right[2]];
            for joint in tail.iter().filter(|at| ahead(**at) < ahead(heels[0]) + 3.0) {
                let inside = aside(heels[0]) + 1.0..aside(heels[1]) - 1.0;
                assert!(
                    inside.contains(&aside(*joint)),
                    "{joint}, {way}, {settings:?}"
                );
            }
            let out = ahead(tail[tail.len() - 1]) - ahead(left[3]);
            assert!(out > 10.0, "{out} after {t} s, {way}, {settings:?}");
        });
    }
}

#[test]
fn its_tail_does_not_go_through_its_feet() {
    for (settings, way) in everywhere() {
        fall(settings, way, |pet, t| {
            let model = Model::new(pet, &pet.pose());
            let feet = legs(pet).into_iter().flatten().map(|leg| [leg[2], leg[3]]);
            for (i, foot) in feet.enumerate() {
                let links = model.tail().windows(2).map(|link| [link[0], link[1]]);
                let gap = links.map(|link| gap(link, foot)).fold(f32::MAX, f32::min);
                assert!(
                    gap > 3.0,
                    "{gap} from foot {i} after {t} s, {way}, {settings:?}"
                );
            }
        });
    }
}

#[test]
fn it_is_back_in_its_place_after_the_fall() {
    for (settings, way) in everywhere() {
        let mut marks = vec![];
        fall(settings, way, |pet, _| marks.push(landmarks(pet)));
        let (now, before) = (&marks[marks.len() - 1], &marks[0]);
        for ((part, now), (_, before)) in now.iter().zip(before) {
            let off = now.distance(*before);
            // The tip of the tail is never quite still.
            assert!(off < 1.5, "its {part} is {off} off, {way}, {settings:?}");
        }
    }
}

#[test]
fn the_ground_below_it_moves_with_the_page() {
    for settings in builds() {
        for way in [1, -1] {
            let mut pet = Pet::new(settings, Vec2::ZERO);
            // The feet, those on the left first, and whether they are on the ground.
            let mut feet = |frames: usize| {
                for i in 0..frames {
                    let scroll = [Event::Scroll(way)];
                    let events = if i % 15 == 0 { &scroll[..] } else { &[] };
                    pet.update(FRAME, Vec2::ZERO, events);
                }
                let [hind, fore] = legs(&pet).map(|[right, left]| [left[3], right[3]]);
                let up = pet.pose().feet.map(|foot| foot.up);
                std::array::from_fn(|i| ([hind, fore].as_flattened()[i], up[i] == 0.0))
            };
            let mut before: [(Vec3, bool); 4] = feet(90);
            let (mut stood, mut moved) = (0, 0.0);
            for _ in 0..60 {
                let after = feet(1);
                // Those that stay on the ground have to go where the page goes.
                for ((before, stands), (after, still)) in before.iter().zip(&after) {
                    if *stands && *still {
                        stood += 1;
                        moved += after.y - before.y;
                    }
                }
                before = after;
            }
            let mean = moved / stood as f32 / FRAME.as_secs_f32();
            let mean = mean * way as f32 / pet.build().trunk;
            // Scrolling down moves the page up, which is negative.
            let off = mean / -gallop::SPEED - 1.0;
            assert!(off.abs() < 0.05, "{way}: {mean}, {settings:?}");
        }
    }
}

#[test]
fn the_tip_of_the_cheese_is_at_the_cursor() {
    for (size, scale) in [(0.5, 1.0), (1.0, 1.0), (1.0, 1.333), (3.0, 2.0)] {
        let settings = Settings {
            size,
            ..Settings::default()
        };
        let pet = Pet::new(settings, Vec2::ZERO);
        let (cursor, reach) = (Vec2::new(321.5, 123.25), cheese_reach(&pet));
        let side = (2.0 * reach * scale) as u32;
        let mut pixmap = Pixmap::new(side, side).unwrap();
        let origin = cursor - Vec2::splat(reach);
        draw_cheese(&pet, cursor, &mut pixmap.as_mut(), origin, scale);
        assert_nothing_is_cut_off(&pixmap, "the cheese");

        // The outline is opaque, and the shadow is not.
        let solid: Vec<Vec2> = (0..side * side)
            .map(|i| (i % side, i / side))
            .filter(|(x, y)| alpha(&pixmap, *x, *y) > 200)
            .map(|(x, y)| Vec2::new(x as f32, y as f32) + 0.5)
            .collect();
        let tip = solid.iter().copied().min_by(|a, b| {
            let along = |p: &Vec2| p.x + p.y;
            along(a).total_cmp(&along(b))
        });
        let off = tip.unwrap().distance(Vec2::splat(reach * scale));
        assert!(off < 1.0 + 0.5 * size * scale, "{size}, {scale}: {off}");
    }
}

#[test]
fn its_bones_keep_their_lengths_when_it_runs() {
    for settings in builds() {
        let mut pet = Pet::new(settings, Vec2::ZERO);
        let girth = pet.build().girth;
        let usual = [HIND_LEG, FORELEG].map(|leg| leg.map(|length| length * girth));
        // Down the screen and up again.
        for i in 0..240 {
            let scroll = [Event::Scroll(if i < 120 { 1 } else { -1 })];
            pet.update(FRAME, Vec2::ZERO, if i % 15 == 0 { &scroll } else { &[] });
            if pet.pose().gallop < 0.999 {
                continue;
            }
            for (legs, usual) in legs(&pet).iter().zip(usual) {
                for (leg, bone) in legs.iter().flat_map(|leg| (0..3).map(move |i| (leg, i))) {
                    let off = leg[bone].distance(leg[bone + 1]) / usual[bone] - 1.0;
                    assert!(off.abs() < 0.03, "{bone}: {off}, {i}, {settings:?}");
                }
            }
        }
    }
}

#[test]
fn its_hind_legs_stay_below_it_when_the_pointer_moves_while_it_turns_round() {
    for (direction, later) in (0..8).flat_map(|i| (0..6).map(move |later| (i, later))) {
        let drift = Vec2::from_angle(direction as f32 / 8.0 * TAU) * 40.0;
        let mut pet = Pet::new(Settings::default(), Vec2::ZERO);
        for i in 0..120 + later {
            let back = i >= 60 + later;
            let scroll = [Event::Scroll(if back { -1 } else { 1 })];
            let events = if i % 6 == 0 { &scroll[..] } else { &[] };
            let time = (i as f32 - 48.0).max(0.0) * FRAME.as_secs_f32();
            pet.update(FRAME, drift * time, events);
            let (_, forward) = pet.spine().at(0.8 * pet.build().trunk);
            for leg in legs(&pet)[0] {
                let aside = forward.perp().dot((leg[3] - leg[0]).truncate()).abs();
                assert!(aside < 9.0, "{aside}, {i}, {later}, {drift}");
            }
        }
    }
}

#[test]
fn its_feet_do_not_slip_while_it_runs_whatever_the_frame_rate() {
    for settings in builds() {
        for rate in [30.0, 60.0, 144.0] {
            let frame = Duration::from_secs_f32(1.0 / rate);
            let page = gallop::SPEED / rate;
            let mut pet = Pet::new(settings, Vec2::ZERO);
            // Where each foot landed, or nothing while it is in the air.
            let mut landed: [Option<Vec3>; 4] = [None; 4];
            for i in 0..(3.0 * rate) as usize {
                pet.update(frame, Vec2::ZERO, &[Event::Scroll(1)]);
                let [hind, fore] = legs(&pet).map(|[right, left]| [left[3], right[3]]);
                let up = pet.pose().feet.map(|foot| foot.up);
                for (k, foot) in [hind, fore].as_flattened().iter().enumerate() {
                    if up[k] > 0.0 || (i as f32) < rate {
                        landed[k] = None;
                        continue;
                    }
                    let gone = Vec3::Y * page * pet.build().trunk;
                    let place = landed[k].map_or(*foot, |place| place - gone);
                    landed[k] = Some(place);
                    let slid = foot.distance(place);
                    assert!(slid < 3.0, "{k}: {slid}, {i}, {rate} Hz, {settings:?}");
                }
            }
        }
    }
}

#[test]
fn its_tail_keeps_its_length_when_it_runs() {
    for settings in builds() {
        let mut pet = Pet::new(settings, Vec2::ZERO);
        let length = |pet: &Pet| -> f32 {
            let model = Model::new(pet, &pet.pose());
            (model.tail().windows(2))
                .map(|link| link[0].distance(link[1]))
                .sum()
        };
        let usual = length(&pet);
        for i in 0..240 {
            let scroll = [Event::Scroll(1)];
            pet.update(FRAME, Vec2::ZERO, if i % 6 == 0 { &scroll } else { &[] });
            let off = length(&pet) / usual - 1.0;
            assert!(off.abs() < 0.1, "{off}, {i}, {settings:?}");
        }
    }
}

#[test]
fn a_contour_parts_two_limbs_but_not_the_pieces_of_one() {
    let flesh = sculpt::Flesh {
        id: 0,
        blend: 3.0,
        contour: Some(Vec3::X),
    };
    let ball = |x: f32, near: f32, r: f32| sculpt::Ball {
        at: Vec3::X * x + TO_VIEWER * near,
        r,
        color: Vec3::ONE,
    };
    // How many pixels are red, the colour of the contours, on the way across.
    let red = |limbs: &[&[sculpt::Ball]], across: Range<i32>| {
        const SCALE: f32 = 4.0;
        let mut sculpt = sculpt::Sculpt::default();
        for limb in limbs {
            sculpt.limb(limb, flesh);
        }
        let mut pixmap = Pixmap::new(200, 200).unwrap();
        let view = Transform::from_scale(SCALE, SCALE).post_translate(100.0, 100.0);
        sculpt.render(&mut pixmap.as_mut(), view);
        (across.start * 4..across.end * 4)
            .map(|x| pixmap.pixel((100 + x) as u32, 100).unwrap())
            .filter(|color| color.red() / 2 > color.green())
            .count()
    };
    // One is only a little in front of the other, less than they melt together.
    let (front, behind) = ([ball(0.0, 0.0, 12.0)], [ball(0.0, -18.4, 20.0)]);
    assert!(red(&[&front, &behind], -17..17) > 0);
    // A steep one that comes towards the viewer.
    let steep = [-6.0, -3.0, 0.0, 3.0, 6.0].map(|x| ball(x, 6.0 * x, 10.0));
    assert_eq!(red(&[&steep], -14..14), 0);
}

#[test]
fn a_z_is_drawn_where_it_is_however_far_the_nose_is_from_the_cursor() {
    const SCALE: f32 = 4.0;
    let mut pet = Pet::new(Settings::default(), Vec2::ZERO);
    let cursor = Vec2::X * -200.0;
    for i in 0..60 {
        pet.update(FRAME, cursor * i as f32 / 60.0, &[]);
    }
    while pet.particles().is_empty() {
        pet.update(FRAME, cursor, &[]);
    }
    assert!(pet.pose().aside.x.abs() > 8.0, "it is still at the cursor");
    for _ in 0..10 {
        let z = &pet.particles()[0];
        let picture = picture(&pet, SCALE);
        // Its rim is the only thing that is white.
        let white = |x: u32, y: u32| {
            let color = picture.pixel(x, y).unwrap().demultiply();
            let dark = color.red().min(color.green()).min(color.blue());
            color.alpha() > 200 && dark > 244
        };
        let side = picture.width();
        let mut columns = (0..side).filter(|x| (0..side).any(|y| white(*x, y)));
        let first = columns.next().expect("there is a Z");
        let middle = (first + columns.next_back().unwrap()) as f32 / 2.0;
        let off = middle / SCALE - pet.reach().ceil() + cursor.x - z.at.x;
        assert!(off.abs() < 1.0, "it is drawn {off} aside");
        pet.update(FRAME, cursor, &[]);
    }
}

/// Leaves every kind of mouse alone, looking every way, and lets it do something after
/// 5 s. Hands it over at every frame of some of the time since then, which is in seconds.
fn leave_alone(pastime: Pastime, during: Range<f32>, mut check: impl FnMut(&Pet, f32)) {
    for (settings, way) in everywhere() {
        let mut pet = Pet::new(settings, Vec2::ZERO);
        let mut cursor = Vec2::ZERO;
        for _ in 0..40 {
            cursor += way * 4.0;
            pet.update(FRAME, cursor, &[]);
        }
        for i in 0..(during.end / FRAME.as_secs_f32()) as usize {
            pet.update(FRAME, cursor, &[]);
            if i == 0 {
                pet.plan(pastime, 5.0);
            }
            let t = i as f32 * FRAME.as_secs_f32();
            if t > during.start {
                check(&pet, t);
            }
        }
    }
}

#[test]
fn it_stands_on_its_hind_feet_and_nothing_else() {
    let mut rest = None;
    let mut highest = 0.0_f32;
    leave_alone(Pastime::Stand, 4.8..9.0, |pet, t| {
        let pose = pet.pose();
        let girth = pet.build().girth;
        let model = Model::new(pet, &pose);
        let [hind_legs, forelegs] = legs(pet);
        let marks = model.landmarks(&pose);
        let nose = marks.iter().find(|mark| mark.0 == "nose").unwrap().1.z;
        if t < 4.9 {
            rest = Some((hind_legs, nose));
        }
        let (before, low) = rest.unwrap();
        for (before, now) in before.iter().zip(&hind_legs) {
            let moved = before[3].distance(now[3]);
            assert!(
                moved < 0.7 * girth,
                "a hind foot moves by {moved} after {t} s"
            );
        }
        // It is soft.
        assert!(model.bottom() > -girth, "{} below ground", model.bottom());
        if pose.stand == 1.0 {
            let paw = forelegs[0][3].z.min(forelegs[1][3].z);
            assert!(paw > 7.0 * girth, "a paw is only {paw} high");
            let up = nose - low;
            assert!(up > 0.7 * pet.build().trunk, "the nose is only {up} higher");
            highest = highest.max(up);
        }
        if t > 8.9 {
            assert_eq!(pose.stand, 0.0);
        }
    });
    assert!(highest > 0.0, "it never stands");
}

#[test]
fn its_bones_keep_their_lengths_when_it_stands_up() {
    let mut usual = None;
    leave_alone(Pastime::Stand, 4.8..9.0, |pet, t| {
        if t < 4.9 {
            usual = None;
        }
        assert_bones_are_as_long(pet, &mut usual, t);
    });
}

#[test]
fn it_is_not_cut_off_when_it_stands_up() {
    std::thread::scope(|threads| {
        for heading in 0..16 {
            let way = Vec2::from_angle(heading as f32 * std::f32::consts::TAU / 16.0);
            threads.spawn(move || {
                for settings in builds() {
                    let mut pet = Pet::new(settings, Vec2::ZERO);
                    let mut cursor = Vec2::ZERO;
                    for i in 0..560 {
                        cursor += way * if i < 40 { 4.0 } else { 0.0 };
                        pet.update(FRAME, cursor, &[]);
                        if i == 40 {
                            pet.plan(Pastime::Stand, 5.0);
                        }
                        if i > 340 && i % 8 == 0 {
                            assert_nothing_is_cut_off(&picture(&pet, 1.0), "standing");
                        }
                    }
                }
            });
        }
    });
}

/// From before it sits down to wash its face until after it has got up again.
const WASHES: Range<f32> = 4.8..9.8;

#[test]
fn it_sits_and_gets_its_paws_all_over_its_face() {
    let mut rest = None;
    let mut farthest = 0.0_f32;
    let mut washed = 0;
    leave_alone(Pastime::Wash, WASHES, |pet, t| {
        let pose = pet.pose();
        let girth = pet.build().girth;
        let model = Model::new(pet, &pose);
        let [hind_legs, forelegs] = legs(pet);
        if t < 4.9 {
            rest = Some(hind_legs);
        }
        for (before, now) in rest.unwrap().iter().zip(&hind_legs) {
            let moved = before[3].distance(now[3]);
            assert!(moved < 0.7 * girth, "a hind foot moves by {moved} at {t} s");
        }
        assert!(model.bottom() > -girth, "{} below ground", model.bottom());
        if pose.groom == 1.0 {
            washed += 1;
            assert!(model.bottom() < 0.0, "it does not sit at {t} s");
            for (side, leg) in [-1.0, 1.0].into_iter().zip(forelegs) {
                let missed = leg[3].distance(model.washed(&pose, side));
                farthest = farthest.max(missed);
            }
        }
        if t > 9.6 {
            assert_eq!(pose.groom, 0.0);
        }
    });
    assert!(washed > 0, "it never washes");
    assert!(
        farthest < 0.5,
        "a paw is {farthest} from where it should be"
    );
}

#[test]
fn its_bones_keep_their_lengths_when_it_washes() {
    let mut usual = None;
    leave_alone(Pastime::Wash, WASHES, |pet, t| {
        if t < 4.9 {
            usual = None;
        }
        assert_bones_are_as_long(pet, &mut usual, t);
    });
}

#[test]
fn it_closes_its_toes_only_in_the_air() {
    let lifted = |pet: &Pet| {
        let pose = pet.pose();
        let model = Model::new(pet, &pose);
        [-1.0, 1.0].map(|side| {
            let (fore, hind) = (
                model.front_leg_at(&pose, side),
                model.hind_leg_at(&pose, side),
            );
            [fore.1.lifted, hind.1.lifted]
        })
    };
    for settings in builds() {
        let mut pet = Pet::new(settings, Vec2::ZERO);
        let mut now = 0.0;
        pet.plan(Pastime::Stand, 5.0);
        // At rest, standing up, at rest again and washing its face.
        for (until, fore) in [(4.0, 0.0), (6.6, 1.0), (12.0, 0.0), (15.0, 1.0)] {
            while now < until {
                pet.update(FRAME, Vec2::ZERO, &[]);
                now += FRAME.as_secs_f32();
            }
            for [is_fore, is_hind] in lifted(&pet) {
                assert!((is_fore - fore).abs() < 0.05, "{is_fore} after {until} s");
                assert!(is_hind < 0.05, "{is_hind} after {until} s");
            }
            if until == 6.6 {
                pet.plan(Pastime::Wash, 14.0);
            }
        }
    }
}
