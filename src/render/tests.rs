use super::mouse::Model;
use super::wheel::HALF_WIDTH;
use super::*;
use crate::camera::project;
use crate::pet::{Button, Event, Settings, pratfall};
use glam::Vec3;
use std::f32::consts::{PI, TAU};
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

#[test]
fn every_wheel_has_a_stand_that_stands_out() {
    let names = [
        "orange", "blue", "yellow", "mint", "pink", "purple", "red", "teal", "cream", "white",
    ];
    for name in names {
        let colors = WheelColors::new(Some(name), None).unwrap();
        assert_ne!(colors, WheelColors::new(Some(name), Some(name)).unwrap());
        assert!(WheelColors::new(None, Some(name)).is_ok());
    }
    let orange = WheelColors::new(Some("orange"), Some("teal")).unwrap();
    assert_eq!(WheelColors::default(), orange);
    assert!(WheelColors::new(Some("#5dade2"), None).is_ok());
    for bad in ["", "beige", "#fff", "5dade2", "#gggggg"] {
        assert!(WheelColors::new(Some(bad), None).is_err(), "{bad}");
        assert!(WheelColors::new(None, Some(bad)).is_err(), "{bad}");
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
    check("the wheel", 45, 0.0, &[Event::Scroll(1)]);
    check("the wheel turning round", 60, 0.0, &[Event::Scroll(-1)]);
    check(
        "falling in the wheel",
        75,
        0.0,
        &[Event::Press(Button::Middle)],
    );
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
        let seen = is_nose_in_the_middle(&picture(&pet, 2.0));
        assert!(seen, "the nose is hidden, heading {heading}");
    }
}

fn is_nose_in_the_middle(pixmap: &Pixmap) -> bool {
    let middle = pixmap.width() as i32 / 2;
    (-6..=6).any(|x| {
        (-6..=6).any(|y| {
            let pixel = pixmap.pixel((middle + x) as u32, (middle + y) as u32);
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
/// things. In so short a time, nothing gets far, unless it jumps.
fn fastest_part(way: Vec2, acts: [(f32, Act); 2]) -> (f32, &'static str) {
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
    for _ in 0..waiting {
        pet.update(FRAME, cursor, &[]);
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
        // Awake, about to curl up, and asleep.
        for (start, gaps) in [
            (1.0, &[0.05, 0.13, 0.3, 0.6, 1.1][..]),
            (20.5, &[0.05, 0.3]),
            (26.0, &[0.05]),
        ] {
            for (first, second, gap) in acts.iter().flat_map(|a| {
                (acts.iter()).flat_map(move |b| gaps.iter().map(move |gap| (*a, *b, gap)))
            }) {
                cases.push((way, [(start, first), (start + gap, second)]));
            }
        }
    }
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(4, usize::from);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while let Some(&(way, acts)) = cases.get(next.fetch_add(1, Relaxed)) {
                    let (far, part) = fastest_part(way, acts);
                    assert!(far < 4.5, "its {part} jumps by {far}, {way}, {acts:?}");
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
/// nose at size 1.0. It is left alone, but for moving on at `speed` pixels a frame
/// and for `events`, both `at` a time.
fn fastest_foreleg(settings: Settings, at: f32, speed: f32, events: &[Event]) -> f32 {
    let mut pet = Pet::new(settings, Vec2::ZERO);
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
        for (before, now) in before.iter().flatten().zip(now.iter().flatten()) {
            fastest = fastest.max(before.distance(*now));
        }
        before = now;
    }
    fastest
}

#[test]
fn its_forepaws_do_not_jump_to_its_face_and_back() {
    let click = [Event::Press(Button::Left), Event::Release(Button::Left)];
    for settings in builds() {
        // Long enough to groom twice and to fall asleep.
        let alone = fastest_foreleg(settings, 21.0, 0.0, &[]);
        assert!(alone < 1.2, "{alone}, {settings:?}");

        // Whatever makes it stop is no faster than when it was not grooming.
        for (speed, events) in [(1.0, &[][..]), (0.0, &click)] {
            let usual = fastest_foreleg(settings, 4.0, speed, events);
            for at in [5.1, 5.3, 6.4, 7.5] {
                let fastest = fastest_foreleg(settings, at, speed, events);
                assert!(fastest < usual + 0.5, "{at}: {fastest}, {settings:?}");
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
fn fall(settings: Settings, way: Vec2, scroll: i32, mut check: impl FnMut(&Pet, f32)) {
    let mut pet = Pet::new(settings, Vec2::ZERO);
    for i in 0..90 {
        let turn = [Event::Scroll(scroll)];
        let turns = scroll != 0 && i % 20 == 0;
        let events = if turns { &turn[..] } else { &[] };
        pet.update(FRAME, way * (i as f32).min(50.0) * 5.0, events);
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

#[test]
fn its_bones_keep_their_lengths_when_it_falls() {
    for (settings, way) in everywhere() {
        let mut usual = None;
        fall(settings, way, 0, |pet, t| {
            let model = Model::new(pet, &pet.pose());
            let mut bones: Vec<[Vec3; 2]> = (legs(pet).iter().flatten())
                .flat_map(|leg| leg.windows(2).map(|bone| [bone[0], bone[1]]))
                .collect();
            bones.extend(model.tail().windows(2).map(|link| [link[0], link[1]]));
            let lengths: Vec<f32> = bones.iter().map(|[a, b]| a.distance(*b)).collect();
            let usual = usual.get_or_insert(lengths.clone());
            for (i, (now, usual)) in lengths.iter().zip(usual).enumerate() {
                let off = (now / *usual - 1.0).abs();
                assert!(
                    off < 0.07,
                    "bone {i} is {now}, not {usual}, after {t} s, {way}, {settings:?}"
                );
            }
        });
    }
}

#[test]
fn its_feet_stand_still_before_it_leaps_and_when_it_gets_up() {
    for (settings, way) in everywhere() {
        let mut places = vec![];
        fall(settings, way, 0, |pet, t| {
            // The toes stay when it is on tiptoe.
            let [hind, fore] = legs(pet).map(|legs| legs.map(|leg| leg[3]));
            places.push((t, hind, fore, pet.pose().tail_side));
        });
        let (_, hind_at, fore_at, _) = places[places.len() - 1];
        for (t, hind, fore, tail_side) in places {
            for i in 0..2 {
                // The feet on one side step over the tail.
                let steps = (i == 1) == (tail_side < 0.0);
                let up = if steps { 0.88..1.09 } else { 0.0..0.0 };
                let still = t < 0.13 || t > 0.78 && !up.contains(&t);
                let slid = hind[i].distance(hind_at[i]);
                assert!(
                    !still || slid < 0.5,
                    "hind {slid}, {t} s, {way}, {settings:?}"
                );
                let still = t < 0.09 || t > if steps { 1.02 } else { 0.97 };
                let slid = fore[i].distance(fore_at[i]);
                assert!(
                    !still || slid < 1.2,
                    "fore {slid}, {t} s, {way}, {settings:?}"
                );
            }
        }
    }
}

#[test]
fn it_leaps_and_sits_down_on_the_ground() {
    for (settings, way) in everywhere() {
        let bottom = |pet: &Pet| Model::new(pet, &pet.pose()).bottom();
        let mut highest = 0.0_f32;
        fall(settings, way, 0, |pet, t| {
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
fn its_tail_comes_out_between_its_legs_and_points_at_the_hot_spot() {
    for (settings, way) in everywhere() {
        fall(settings, way, 0, |pet, t| {
            if !(0.32..0.65).contains(&t) {
                return;
            }
            let model = Model::new(pet, &pet.pose());
            let [[left, right], _] = legs(pet);
            let tail = model.tail();
            // Seen from above, it passes the heels on the inside.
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
            let off = project(tail[tail.len() - 1]).distance(project(model.nose));
            assert!(
                off < 5.0,
                "it is {off} off after {t} s, {way}, {settings:?}"
            );
        });
    }
}

#[test]
fn its_tail_does_not_go_through_its_feet() {
    for (settings, way) in everywhere() {
        fall(settings, way, 0, |pet, t| {
            let model = Model::new(pet, &pet.pose());
            let feet = legs(pet).into_iter().flatten().map(|leg| [leg[2], leg[3]]);
            for (i, foot) in feet.enumerate() {
                let links = model.tail().windows(2).map(|link| [link[0], link[1]]);
                let gap = links.map(|link| gap(link, foot)).fold(f32::MAX, f32::min);
                assert!(
                    gap > 1.6,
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
        fall(settings, way, 0, |pet, _| marks.push(landmarks(pet)));
        let (now, before) = (&marks[marks.len() - 1], &marks[0]);
        for ((part, now), (_, before)) in now.iter().zip(before) {
            let off = now.distance(*before);
            // The tip of the tail is never quite still.
            assert!(off < 1.5, "its {part} is {off} off, {way}, {settings:?}");
        }
    }
}

#[test]
fn the_floor_of_the_wheel_moves_with_the_page() {
    for way in [1, -1] {
        let mut pet = Pet::new(Settings::default(), Vec2::ZERO);
        let mut wheel = |frames: usize| {
            for i in 0..frames {
                let scroll = [Event::Scroll(way)];
                let events = if i % 15 == 0 { &scroll[..] } else { &[] };
                pet.update(FRAME, Vec2::ZERO, events);
            }
            Model::new(&pet, &pet.pose()).wheel
        };
        let (before, after) = (wheel(60), wheel(1));
        let hub = (before.on_rim(0.0, 0.0) + before.on_rim(PI, 0.0)) / 2.0;
        // Only the lower half, which the mouse runs on.
        let moved: Vec<f32> = (0..100)
            .map(|i| i as f32 / 100.0 * TAU)
            .filter(|angle| before.on_rim(*angle, 0.0).z < hub.z)
            .map(|angle| [&before, &after].map(|wheel| project(wheel.on_rim(angle, 0.0)).y))
            .map(|[before, after]| after - before)
            .collect();
        let mean = moved.iter().sum::<f32>() / moved.len() as f32;
        // Scrolling down moves the page up, which is negative.
        assert!(mean * (way as f32) < -1.0, "{way}: {mean}");
    }
}

#[test]
fn the_rim_of_the_wheel_has_no_gaps() {
    const SCALE: f32 = 2.0;
    // Far from the corner of the screen, where numbers are less exact.
    let here = Vec2::new(3800.0, 2100.0);
    // How far the pointer moves in a frame, where it scrolls, and since when to look.
    for (step, way, from) in [
        (Vec2::ZERO, 1, 69),
        (Vec2::ZERO, -1, 69),
        (Vec2::new(-2.0, 2.6), 1, 20),
    ] {
        let mut pet = Pet::new(Settings::default(), here - Vec2::X * 60.0);
        for i in 0..60 {
            pet.update(FRAME, here - Vec2::X * (60 - i) as f32, &[]);
        }
        for i in 0..70 {
            let scroll = [Event::Scroll(way)];
            let events = if i % 15 == 0 { &scroll[..] } else { &[] };
            pet.update(FRAME, here + step * i as f32, events);
            if i < from {
                continue;
            }
            let model = Model::new(&pet, &pet.pose());
            let pixmap = picture(&pet, SCALE);
            let middle = Vec2::splat(pet.reach().ceil());
            for (side, k) in [-HALF_WIDTH, HALF_WIDTH]
                .iter()
                .flat_map(|side| (0..200).map(move |k| (*side, k)))
            {
                let point = model.wheel.on_rim(k as f32 / 200.0 * TAU, side);
                let at = (project(point) - project(model.nose) + middle) * SCALE;
                let alpha = alpha(&pixmap, at.x as u32, at.y as u32);
                assert!(alpha > 200, "{way}, {side}, frame {i}: {alpha} at {at}");
            }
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
