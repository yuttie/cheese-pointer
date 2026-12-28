use super::*;
use std::f32::consts::TAU;

const FRAME: Duration = Duration::from_micros(16_667);

fn pet(role: Role) -> Pet {
    let settings = Settings {
        role,
        ..Settings::default()
    };
    Pet::new(settings, Vec2::new(500.0, 500.0))
}

fn run(pet: &mut Pet, seconds: f32, cursor: Vec2) {
    for _ in 0..(seconds / FRAME.as_secs_f32()) as usize {
        pet.update(FRAME, cursor, &[]);
    }
}

fn assert_intact(pet: &Pet) {
    let build = pet.build;
    assert!((pet.nose.distance(pet.neck) - build.head).abs() < 0.01);
    let mut joint = pet.neck;
    for next in pet.back.into_iter().chain([pet.rump]) {
        let link = build.trunk / LINKS as f32;
        assert!((joint.distance(next) - link).abs() < 0.01);
        joint = next;
    }
    for pair in pet.tail.windows(2) {
        assert!((pair[0].distance(pair[1]) - build.tail_segment).abs() < 0.01);
    }
    for joint in pet.tail.windows(3) {
        let turn = (joint[1] - joint[0]).angle_to(joint[2] - joint[1]);
        assert!(
            turn.abs() < TAIL_BEND + 0.01,
            "the tail is kinked by {turn}"
        );
    }
    let reach = pet.reach();
    assert!(pet.tail.iter().all(|p| p.distance(pet.nose) < reach));
}

#[test]
fn the_nose_is_always_exactly_at_the_cursor() {
    let mut pet = pet(Role::Pointer);
    for i in 0..600 {
        let t = i as f32 * 0.05;
        let cursor = Vec2::new(500.0 + 400.0 * t.cos(), 500.0 + 300.0 * (t * 1.7).sin());
        pet.update(FRAME, cursor, &[]);
        assert_eq!(pet.tip(), cursor);
        assert_intact(&pet);
    }
}

#[test]
fn a_warp_across_monitors_does_not_tear_it_apart() {
    let mut pet = pet(Role::Pointer);
    for cursor in [
        Vec2::new(5700.0, 3.0),
        Vec2::ZERO,
        Vec2::new(-1920.0, 1079.0),
    ] {
        run(&mut pet, 0.1, cursor);
        assert_intact(&pet);
    }
}

#[test]
fn a_shift_changes_nothing_but_the_place() {
    let by = Vec2::new(-640.0, 256.0);
    // Everything that has a place: a chase, a drag and crumbs.
    let play = |shifted: bool| {
        let mut pet = pet(Role::Companion);
        let mut offset = Vec2::ZERO;
        for i in 0..60 {
            if i == 45 && shifted {
                pet.shift(by);
                offset = by;
            }
            let events: &[Event] = match i {
                5 | 41 => &[Event::Press(Button::Left)],
                38 => &[Event::Release(Button::Left)],
                _ => &[],
            };
            let cursor = Vec2::new(500.0 + 8.0 * i as f32, 500.0 + 3.0 * i as f32);
            pet.update(FRAME, cursor + offset, events);
        }
        pet
    };
    let (stayed, shifted) = (play(false), play(true));
    assert!(stayed.is_carrying() && !stayed.particles().is_empty());
    assert_eq!(shifted.is_carrying(), stayed.is_carrying());
    assert!((shifted.speed - stayed.speed).abs() < 0.1);

    let near = |a: Vec2, b: Vec2| assert!(a.distance(b) < 0.05, "{a} is not at {b}");
    let on_ground = camera::to_ground(by);
    near(shifted.tip(), stayed.tip() + by);
    near(shifted.neck, stayed.neck + on_ground);
    near(shifted.rump, stayed.rump + on_ground);
    for (a, b) in shifted.tail.iter().zip(&stayed.tail) {
        near(*a, *b + on_ground);
    }
    assert_eq!(shifted.particles().len(), stayed.particles().len());
    for (a, b) in shifted.particles().iter().zip(stayed.particles()) {
        near(a.at.truncate(), b.at.truncate() + on_ground);
    }
}

#[test]
fn the_body_trails_behind_the_direction_of_travel() {
    let mut pet = pet(Role::Pointer);
    for i in 0..120 {
        pet.update(FRAME, Vec2::new(500.0 + i as f32 * 5.0, 500.0), &[]);
    }
    assert!(pet.neck.x < pet.nose.x - 0.95 * pet.build.head);
    assert!(pet.rump.x < pet.neck.x - 0.95 * pet.build.trunk);
}

#[test]
fn it_falls_asleep_and_wakes_with_a_start() {
    let mut pet = pet(Role::Pointer);
    let here = Vec2::new(500.0, 500.0);
    run(&mut pet, 19.0, here);
    assert_ne!(pet.mood(), Mood::Asleep);
    run(&mut pet, 6.0, here);
    assert_eq!(pet.mood(), Mood::Asleep);
    assert!(pet.bend().abs() > 1.4, "curled up, but bent {}", pet.bend());
    assert!(pet.particles().iter().any(|p| p.kind == ParticleKind::Z));
    assert_eq!(pet.tip(), here);
    assert_intact(&pet);

    pet.update(FRAME, here + Vec2::X * 3.0, &[]);
    assert_eq!(pet.mood(), Mood::Awake);
    assert!(pet.startle > 0.0);
}

#[test]
fn it_does_not_doze_off_while_a_button_is_held() {
    let mut pet = pet(Role::Pointer);
    let here = Vec2::new(500.0, 500.0);
    pet.update(FRAME, here, &[Event::Press(Button::Left)]);
    run(&mut pet, 30.0, here);
    assert_eq!(pet.mood(), Mood::Awake);
}

#[test]
fn only_a_drag_makes_it_carry_cheese() {
    let mut pet = pet(Role::Pointer);
    let here = Vec2::new(500.0, 500.0);
    pet.update(FRAME, here, &[Event::Press(Button::Left)]);
    pet.update(FRAME, here + Vec2::X * 2.0, &[]);
    assert!(!pet.is_carrying());
    pet.update(FRAME, here + Vec2::X * 20.0, &[]);
    assert!(pet.is_carrying());
    pet.update(
        FRAME,
        here + Vec2::X * 20.0,
        &[Event::Release(Button::Left)],
    );
    assert!(!pet.is_carrying());
}

#[test]
fn the_cheese_comes_and_goes_gradually() {
    let mut pet = pet(Role::Pointer);
    let there = Vec2::new(530.0, 500.0);
    let bite = |pet: &Pet| pet.pose().bite;
    pet.update(FRAME, there, &[Event::Press(Button::Left)]);
    run(&mut pet, BITE / 2.0, there + Vec2::X * 20.0);
    assert!((0.2..0.8).contains(&bite(&pet)));
    run(&mut pet, BITE, there + Vec2::X * 20.0);
    assert_eq!(bite(&pet), 1.0);

    let release = [Event::Release(Button::Left)];
    pet.update(FRAME, there + Vec2::X * 20.0, &release);
    run(&mut pet, BITE / 2.0, there + Vec2::X * 20.0);
    assert!((0.2..0.8).contains(&bite(&pet)));
    assert_eq!(pet.frame_budget(), None);
    run(&mut pet, BITE, there + Vec2::X * 20.0);
    assert_eq!(bite(&pet), 0.0);
}

#[test]
fn a_companion_runs_up_to_the_cursor_and_stops_short() {
    let mut pet = pet(Role::Companion);
    let cursor = Vec2::new(1500.0, 200.0);
    run(&mut pet, 4.0, cursor);
    let distance = pet.tip().distance(cursor);
    assert!((12.0..=COMPANION_START).contains(&distance), "{distance}");
    let rested = pet.tip();
    run(&mut pet, 1.0, cursor);
    assert_eq!(pet.tip(), rested);
}

#[test]
fn it_runs_up_to_the_cheese_but_not_onto_it() {
    let start = Vec2::new(500.0, 500.0);
    for way in (0..8).map(|i| Vec2::from_angle(i as f32 / 8.0 * TAU)) {
        let mut pet = Pet::new(
            Settings {
                role: Role::CheeseHunter,
                ..Settings::default()
            },
            start,
        );
        let middle = camera::to_ground(start) + CHEESE_MIDDLE;
        assert!(pet.nose.distance(middle) > 14.0);
        run(&mut pet, 0.5, start);
        let cursor = start + way * 400.0;
        run(&mut pet, 3.0, cursor);
        assert_eq!(pet.cheese(), Some(cursor));
        let middle = camera::to_ground(cursor) + CHEESE_MIDDLE;
        let distance = pet.nose.distance(middle);
        assert!((14.0..=CHEESE_STOP).contains(&distance), "{distance}");
    }
}

#[test]
fn the_cheese_follows_the_cursor_at_once_while_the_mouse_rests() {
    let mut pet = pet(Role::CheeseHunter);
    let cursor = Vec2::new(500.0, 500.0);
    run(&mut pet, 4.0, cursor);
    assert!(pet.frame_budget().is_some());
    let nose = pet.nose;
    pet.update(FRAME, cursor + Vec2::X, &[]);
    assert_eq!(pet.nose, nose);
    assert_eq!(pet.cheese(), Some(cursor + Vec2::X));
    assert_eq!(pet.frame_budget(), None);

    // Holding a button does not give it a second piece.
    pet.update(FRAME, cursor, &[Event::Press(Button::Left)]);
    run(&mut pet, 1.0, cursor + Vec2::X * 300.0);
    assert!(!pet.is_carrying());
}

#[test]
fn it_only_asks_for_every_frame_while_something_moves() {
    let mut pet = pet(Role::Pointer);
    pet.update(FRAME, Vec2::new(560.0, 500.0), &[]);
    assert_eq!(pet.frame_budget(), None);
    run(&mut pet, 2.0, Vec2::new(560.0, 500.0));
    assert!(pet.frame_budget() >= Some(Duration::from_millis(33)));
    run(&mut pet, 30.0, Vec2::new(560.0, 500.0));
    assert!(pet.frame_budget() >= Some(Duration::from_millis(100)));
}

#[test]
fn its_legs_are_soon_at_rest_after_a_warp() {
    for far in [100.0, 3000.0] {
        let mut pet = Pet::new(Settings::default(), Vec2::ZERO);
        run(&mut pet, 0.7, Vec2::X * far);
        assert!(pet.gait.going < 0.02, "{far}: {}", pet.gait.going);
    }
}

#[test]
fn whatever_interrupts_the_grooming_puts_the_forepaws_down_quickly() {
    let here = Vec2::ZERO;
    for event in [
        Event::Press(Button::Left),
        Event::Press(Button::Right),
        Event::Press(Button::Middle),
        Event::Scroll(1),
    ] {
        let mut pet = Pet::new(Settings::default(), here);
        pet.plan(Pastime::Wash, 5.0);
        run(&mut pet, 6.0, here);
        assert_eq!(pet.pose().groom, 1.0);
        pet.update(FRAME, here, &[event]);
        if let Event::Press(button) = event {
            pet.update(FRAME, here, &[Event::Release(button)]);
        }
        run(&mut pet, wash::HURRY, here);
        assert_eq!(pet.pose().groom, 0.0, "{event:?}");
    }
}

#[test]
fn grooming_is_a_smooth_motion() {
    let mut pet = pet(Role::Pointer);
    let here = Vec2::new(500.0, 500.0);
    let raised = |pet: &Pet| pet.pose().groom;
    pet.plan(Pastime::Wash, 5.0);
    run(&mut pet, 4.9, here);
    assert_eq!(raised(&pet), 0.0);
    assert!(pet.frame_budget().is_some());
    run(&mut pet, 0.1 + wash::RAISE / 2.0, here);
    assert!((0.3..0.7).contains(&raised(&pet)));
    assert_eq!(pet.frame_budget(), None);
    run(&mut pet, wash::RAISE, here);
    assert_eq!(raised(&pet), 1.0);
    run(&mut pet, wash::LENGTH, here);
    assert_eq!(raised(&pet), 0.0);
    assert!(pet.frame_budget().is_some());
}

#[test]
fn scrolling_makes_it_run_on_the_spot_for_a_while() {
    let mut pet = pet(Role::Pointer);
    let here = Vec2::new(500.0, 500.0);
    pet.update(FRAME, here, &[Event::Scroll(1)]);
    // Hyprland reports scrolling every 0.3 s at most.
    for i in 0..6 {
        for _ in 0..18 {
            pet.update(FRAME, here, &[]);
            // It has to turn round first.
            assert!(i < 4 || pet.run > gallop::SPEED * 0.9, "{}", pet.run);
            assert_eq!(pet.tip(), here);
            assert_eq!(pet.frame_budget(), None);
            assert_intact(&pet);
        }
        pet.update(FRAME, here, &[Event::Scroll(1)]);
    }
    assert!(pet.gait.going > 0.95);

    run(&mut pet, 1.5, here);
    assert_eq!(pet.run, 0.0);
    assert!(pet.gait.going < 0.02);
    assert!(pet.frame_budget().is_some());
}

#[test]
fn it_runs_to_where_the_user_scrolls() {
    let here = Vec2::new(500.0, 500.0);
    for start in [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y] {
        let mut pet = pet(Role::Pointer);
        for i in (0..60).rev() {
            pet.update(FRAME, here - start * i as f32 * 5.0, &[]);
        }
        // Down, up, and down again, without a rest.
        for way in [1, -1, 1] {
            for time in [0.3, 0.3, 0.2] {
                pet.update(FRAME, here, &[Event::Scroll(way)]);
                run(&mut pet, time, here);
            }
            for (from, to) in [(pet.neck, pet.nose), (pet.rump, pet.neck)] {
                let heading = (to - from).normalize();
                // It may have to get back to the cursor yet.
                assert!(heading.y * way as f32 > 0.9, "{way}: {heading}");
            }
            assert_intact(&pet);
        }
    }
}

/// Runs down the screen and turns round after a second. Calls `check` for every frame
/// since, with the time and with how far the feet that stand went on the ground. The
/// page only moves up and down.
fn turn_round(settings: Settings, mut check: impl FnMut(&Pet, f32, &[Vec2])) {
    let here = Vec2::new(500.0, 500.0);
    let dt = Duration::from_secs_f32(1.0 / 240.0);
    let mut pet = Pet::new(settings, here);
    for i in 0..480 {
        let scroll = [Event::Scroll(if i < 240 { 1 } else { -1 })];
        let (feet, aside) = (pet.feet, pet.aside.x);
        pet.update(dt, here, if i % 60 == 0 { &scroll } else { &[] });
        if i >= 240 {
            let aside = Vec2::X * (pet.aside.x - aside);
            let went: Vec<_> = (feet.iter().zip(&pet.feet))
                .filter(|(a, b)| a.up == 0.0 && b.up == 0.0)
                .map(|(a, b)| b.at - a.at + aside)
                .collect();
            check(&pet, (i - 239) as f32 * dt.as_secs_f32(), &went);
        }
    }
}

#[test]
fn it_turns_round_on_feet_that_stand_still() {
    for (head, plumpness) in [
        (0.32, 0.5),
        (0.28, 0.0),
        (0.28, 1.0),
        (0.45, 0.0),
        (0.45, 1.0),
    ] {
        let settings = Settings {
            head,
            plumpness,
            ..Settings::default()
        };
        let mut pairs = 0;
        turn_round(settings, |_, time, slid| {
            for slid in slid {
                assert!(slid.x.abs() < 0.05, "{time}: {slid}, {settings:?}");
            }
            for two in slid.windows(2) {
                pairs += 1;
                assert!(
                    two[0].distance(two[1]) < 0.05,
                    "{time}: {two:?}, {settings:?}"
                );
            }
        });
        assert!(pairs > 50, "{pairs}");
    }
}

#[test]
fn its_head_turns_round_first_and_its_rump_last() {
    let mut round = [0.0; 3];
    let (mut farthest, mut back) = (0.0f32, 0.0);
    turn_round(Settings::default(), |pet, time, _| {
        let parts = [
            pet.nose - pet.neck,
            pet.neck - pet.back[0],
            pet.back[LINKS - 2] - pet.rump,
        ];
        for (round, part) in round.iter_mut().zip(parts) {
            if part.y > 0.0 {
                *round = time;
            }
        }
        farthest = farthest.max(pet.aside.x.abs());
        if pet.aside.x.abs() > 4.0 {
            back = time;
        }
    });
    assert!(round.is_sorted(), "{round:?}");
    // About three strides.
    assert!((0.4..0.7).contains(&round[2]), "{round:?}");
    // It cannot turn within its own length without leaving the cursor.
    assert!(farthest < 24.0, "{farthest}");
    assert!(back < 0.8, "{back}");
}

#[test]
fn its_nose_does_not_stay_behind_when_the_pointer_moves_while_it_runs() {
    let mut pet = pet(Role::Pointer);
    let mut at = Vec2::new(500.0, 500.0);
    let mut before = 0.0;
    for i in 0..150 {
        at.x += 2.5;
        let scroll = [Event::Scroll(-1)];
        let events = if i % 18 == 0 && i < 54 {
            &scroll[..]
        } else {
            &[]
        };
        pet.update(FRAME, at, events);
        assert!((pet.aside.x - before).abs() < 4.0, "it jumps");
        before = pet.aside.x;
        assert!(i < 20 || before.abs() < 6.0, "{i}: {before}");
    }
    assert_eq!(before, 0.0);
}

#[test]
fn it_stops_running_on_the_spot_when_the_pointer_moves_on() {
    let mut pet = pet(Role::Pointer);
    let here = Vec2::new(500.0, 500.0);
    // This is about where it looks to.
    pet.update(FRAME, here, &[Event::Scroll(-1)]);
    run(&mut pet, 0.3, here);
    assert!(pet.run > gallop::SPEED * 0.9);
    for i in 0..20 {
        pet.update(FRAME, here + Vec2::X * 10.0 * i as f32, &[]);
    }
    assert!(pet.run < gallop::SPEED * 0.1, "{}", pet.run);
    let heading = (pet.nose - pet.neck).normalize();
    assert!(heading.x > 0.98, "{heading}");
}

#[test]
fn the_tail_trails_calmly() {
    let mut pet = pet(Role::Pointer);
    let tip = |pet: &Pet| pet.tail[TAIL_JOINTS - 1];
    let mut cursor = Vec2::new(500.0, 500.0);
    for i in 0..240 {
        cursor.x += 7.0;
        pet.update(FRAME, cursor, &[]);
        let aside = (tip(&pet).y - pet.nose.y).abs();
        assert!(i < 120 || aside < 0.5, "it swings {aside} aside");
    }
    let mut travelled = 0.0;
    for _ in 0..180 {
        let before = tip(&pet);
        pet.update(FRAME, cursor, &[]);
        travelled += before.distance(tip(&pet));
    }
    assert!(
        travelled < 3.0,
        "it moves by {travelled} while the mouse rests"
    );
}

/// Clicks the wheel at the start of each of the `presses`, given in seconds, and says
/// when the mouse lands and when it is back on its feet.
fn falls(presses: &[f32], speed: f32) -> (Vec<f32>, f32) {
    let mut pet = pet(Role::Pointer);
    let mut cursor = Vec2::new(500.0, 500.0);
    let mut landings = vec![];
    for i in 0..400 {
        let now = i as f32 * FRAME.as_secs_f32();
        let due = |at: &f32| (now..now + FRAME.as_secs_f32()).contains(at);
        let press = [Event::Press(Button::Middle)];
        let events = presses.iter().any(due).then_some(&press[..]);
        let before = pet.pratfall_progress();
        cursor.x += speed * FRAME.as_secs_f32();
        pet.update(FRAME, cursor, events.unwrap_or_default());
        assert_eq!(pet.tip(), cursor);
        assert_intact(&pet);
        if before < pratfall::LANDED && pet.pratfall_progress() >= pratfall::LANDED {
            landings.push(now);
        }
        if now > 0.0 && pet.pratfall == 0.0 {
            return (landings, now);
        }
        assert_eq!(pet.frame_budget(), None);
    }
    panic!("it never gets up");
}

#[test]
fn it_falls_on_its_bottom_once_for_every_click_but_not_forever() {
    let (once, up) = falls(&[0.0], 0.0);
    assert_eq!(once.len(), 1);
    assert!((0.25..0.35).contains(&once[0]), "{once:?}");
    assert!((up - pratfall::TIME).abs() < 0.05, "{up}");

    // It hurries for another one.
    let (twice, _) = falls(&[0.0, 0.2], 0.0);
    assert_eq!(twice.len(), 2);
    assert!(twice[1] - twice[0] < 0.8, "{twice:?}");
    // Before it is back on its feet, any more are one.
    assert_eq!(falls(&[0.0, 0.2, 0.3, 0.4], 0.0).0.len(), 2);
}

#[test]
fn it_gets_up_faster_when_the_pointer_moves_on() {
    let (landings, up) = falls(&[0.0], 800.0);
    assert_eq!(landings.len(), 1);
    assert!(up < 0.75, "{up}");
}

#[test]
fn it_does_not_run_while_it_sits_but_gets_up_faster_to_do_so() {
    let here = Vec2::new(500.0, 500.0);
    // How long it takes to get up after a click while it runs, if the user scrolls on.
    let fall = |scrolls: bool| {
        let mut pet = pet(Role::Pointer);
        for _ in 0..2 {
            pet.update(FRAME, here, &[Event::Scroll(1)]);
            run(&mut pet, 0.3, here);
        }
        pet.update(FRAME, here, &[Event::Press(Button::Middle)]);
        let mut frames = 1;
        while pet.pratfall > 0.0 {
            let scroll = [Event::Scroll(1)];
            let events = if scrolls && frames % 18 == 0 {
                &scroll[..]
            } else {
                &[]
            };
            pet.update(FRAME, here, events);
            frames += 1;
            let sits = pet.pratfall_progress() > pratfall::LANDED;
            assert!(!sits || pet.run < 0.1 * gallop::SPEED, "{}", pet.run);
        }
        run(&mut pet, 0.2, here);
        assert_eq!(pet.run > 0.8 * gallop::SPEED, scrolls, "{}", pet.run);
        frames as f32 * FRAME.as_secs_f32()
    };
    let (usual, hurried) = (fall(false), fall(true));
    assert!((usual - pratfall::TIME).abs() < 0.05, "{usual}");
    assert!(hurried < 0.75, "{hurried}");
}

#[test]
fn it_turns_round_the_way_that_the_pointer_already_pulls_it() {
    for drift in [-100.0, -40.0, 40.0, 100.0] {
        let mut pet = pet(Role::Pointer);
        for i in 0..150 {
            // Down for a second, and then up while the pointer drifts to the side.
            let scroll = [Event::Scroll(if i < 60 { -1 } else { 1 })];
            let events = if i % 6 == 0 { &scroll[..] } else { &[] };
            let aside = drift * (i as f32 - 48.0).max(0.0) * FRAME.as_secs_f32();
            pet.update(FRAME, Vec2::new(aside, 0.0), events);
            let chest = (pet.neck - pet.back[0]).normalize();
            let round = chest.y * pet.run_down;
            assert!(i < 95 || round > 0.7, "{drift}: {round}, {i}");
        }
    }
}

#[test]
fn its_nose_stays_near_the_cursor_however_often_the_user_scrolls_back() {
    for heading in [0.0, 180.0] {
        let mut pet = pet(Role::Pointer);
        let way = Vec2::from_angle(f32::to_radians(heading)) * 5.0;
        for i in 0..60 {
            pet.update(FRAME, way * i as f32, &[]);
        }
        for i in 0..300 {
            let scroll = [Event::Scroll(if i % 2 == 0 { 1 } else { -1 })];
            pet.update(FRAME, way * 59.0, &scroll);
            let aside = pet.pose().aside.x;
            assert!(aside.abs() < 50.1, "{aside}, {i}, {heading}");
        }
    }
}

#[test]
fn its_feet_and_its_back_are_at_the_same_point_of_the_stride() {
    let mut pet = pet(Role::Pointer);
    let (mut landings, mut swung) = (0, false);
    for i in 0..240 {
        let scroll = [Event::Scroll(1)];
        pet.update(FRAME, Vec2::ZERO, if i % 6 == 0 { &scroll } else { &[] });
        let pose = pet.pose();
        let swings = pose.feet[0].up > 0.0;
        if i > 60 && swung && !swings {
            // This foot lands when the stride begins, which was less than a frame ago.
            let late = pose.gait.done / gallop::STRIDES_PER_SECOND / FRAME.as_secs_f32();
            assert!(late < 1.01, "{late} frames");
            landings += 1;
        }
        swung = swings;
    }
    assert!(landings > 10, "{landings}");
}

#[test]
fn no_foot_stays_behind_when_the_pointer_leaps() {
    for later in 0..12 {
        let mut pet = pet(Role::Pointer);
        for i in 0..60 + later {
            let scroll = [Event::Scroll(1)];
            pet.update(FRAME, Vec2::ZERO, if i % 6 == 0 { &scroll } else { &[] });
        }
        for _ in 0..30 {
            pet.update(FRAME, Vec2::X * 3000.0, &[]);
            for foot in &pet.feet {
                assert!(foot.at.length() < 60.0, "{}, {later}", foot.at);
            }
        }
    }
}

/// Where a part of it looks to be. Its nose need not be at the cursor.
fn seen(pet: &Pet, place: Vec2) -> Vec2 {
    place + pet.aside
}

#[test]
fn it_goes_to_sleep_by_laying_its_head_to_its_flank() {
    for (heading, head) in (0..16).flat_map(|i| [0.28, 0.32, 0.45].map(|head| (i, head))) {
        let settings = Settings {
            head,
            sleep_after: Duration::from_secs(1),
            role: [Role::Pointer, Role::Companion][heading % 2],
            ..Settings::default()
        };
        let mut pet = Pet::new(settings, Vec2::ZERO);
        let way = Vec2::from_angle(heading as f32 * TAU / 16.0);
        let mut cursor = Vec2::ZERO;
        while pet.mood() != Mood::Asleep {
            // The last bit is to the side, which leaves the neck bent.
            let step = if pet.clock > 0.9 { way.perp() } else { way };
            cursor += step * if pet.clock > 1.0 { 0.0 } else { 4.0 };
            pet.update(FRAME, cursor, &[]);
        }
        let place = |pet: &Pet| {
            let hips = (pet.back[LINKS - 2] - pet.rump).normalize();
            (seen(pet, pet.rump), hips, seen(pet, pet.nose))
        };
        let (rump, hips, nose) = place(&pet);
        let check = |pet: &Pet, what: &str| {
            let (now, facing, _) = place(pet);
            let far = rump.distance(now);
            assert!(far < 0.1, "{what}: the rump moves by {far}");
            let turn = hips.angle_to(facing);
            assert!(turn.abs() < 0.01, "{what}: the hips turn by {turn}");
            assert_intact(pet);
        };
        for _ in 0..240 {
            pet.update(FRAME, cursor, &[]);
            check(&pet, "lying down");
        }
        let far = nose.distance(seen(&pet, pet.nose));
        assert!(far > 0.5 * pet.build.trunk, "the head only moves by {far}");
        // The nose and the tip of the tail are on the same side of the body.
        let face = hips.perp_dot(pet.nose - pet.rump);
        let tail = hips.perp_dot(pet.tail[TAIL_JOINTS - 1] - pet.rump);
        assert!(face * tail > 0.0, "{face}, {tail}, {heading}, {head}");

        // Waking up, it only moves its head back.
        pet.update(FRAME, cursor, &[Event::Press(Button::Right)]);
        for _ in 0..42 {
            check(&pet, "getting up");
            pet.update(FRAME, cursor, &[]);
        }
        let far = nose.distance(seen(&pet, pet.nose));
        assert!(far < 0.2, "the nose is {far} away from where it was");
        assert!(
            pet.aside.length() < 0.2,
            "and {} from the cursor",
            pet.aside
        );
    }
}

#[test]
fn its_nose_is_back_at_the_cursor_as_soon_as_that_moves() {
    for heading in 0..8 {
        let mut pet = pet(Role::Pointer);
        let mut cursor = Vec2::new(500.0, 500.0);
        run(&mut pet, 26.0, cursor);
        assert!(pet.aside.length() > 0.5 * pet.build.trunk);
        for _ in 0..12 {
            cursor += Vec2::from_angle(heading as f32 * TAU / 8.0) * 5.0;
            pet.update(FRAME, cursor, &[]);
            assert_intact(&pet);
        }
        let far = pet.aside.length();
        assert!(far < 1.0, "it is still {far} away, {heading}");
    }
}

/// A mouse that has its own mind about what to do, and falls asleep after so long.
fn one_of_many(seed: u32, sleep_after: f32) -> Pet {
    let settings = Settings {
        sleep_after: Duration::from_secs_f32(sleep_after),
        // The first numbers of similar seeds are similar.
        seed: seed.wrapping_mul(0x9e37_79b9),
        ..Settings::default()
    };
    Pet::new(settings, Vec2::ZERO)
}

/// What it does from now on until it falls asleep, and when it begins.
fn pastimes(pet: &mut Pet) -> Vec<(Pastime, f32)> {
    let mut seen = vec![];
    let mut before = pet.mood();
    while before != Mood::Asleep {
        pet.update(FRAME, Vec2::ZERO, &[]);
        assert!(pet.stand == 0.0 || pet.groom == 0.0, "it does both at once");
        assert_eq!(pet.tip(), Vec2::ZERO);
        let mood = pet.mood();
        match mood {
            Mood::Standing if mood != before => seen.push((Pastime::Stand, pet.still_for)),
            Mood::Grooming if mood != before => seen.push((Pastime::Wash, pet.still_for)),
            _ => {},
        }
        before = mood;
    }
    seen
}

#[test]
fn chance_decides_what_it_does_and_when() {
    const MICE: usize = 200;
    let (mut washes, mut first, mut two) = (0, vec![], 0);
    for seed in 1..=MICE as u32 {
        let seen = pastimes(&mut one_of_many(seed, 20.0));
        assert!((1..=2).contains(&seen.len()), "{seen:?}");
        washes += usize::from(seen[0].0 == Pastime::Wash);
        first.push(seen[0].1);
        two += seen.len() - 1;
    }
    assert!((MICE / 3..MICE * 2 / 3).contains(&washes), "{washes}");
    assert!(two > MICE * 3 / 4, "only {two} do something twice");
    first.sort_by(f32::total_cmp);
    let (earliest, latest) = (first[0], first[MICE - 1]);
    assert!((4.0..4.3).contains(&earliest), "{earliest}");
    assert!((6.7..7.1).contains(&latest), "{latest}");
}

#[test]
fn it_does_the_same_twice_but_never_three_times_in_a_row() {
    let mut twice = 0;
    for seed in 1..=20 {
        // One is left alone for long, the other one again and again.
        let long = pastimes(&mut one_of_many(seed, 200.0));
        let mut pet = one_of_many(seed, 20.0);
        let mut often = vec![];
        for _ in 0..10 {
            often.extend(pastimes(&mut pet));
            pet.update(FRAME, Vec2::ZERO, &[Event::Press(Button::Right)]);
        }
        for seen in [long, often] {
            assert!(seen.len() > 10, "{seen:?}");
            for three in seen.windows(3) {
                let same = [three[1].0, three[2].0].map(|other| other == three[0].0);
                assert_ne!(same, [true, true], "{seen:?}");
                twice += usize::from(same[0]);
            }
        }
    }
    assert!(twice > 0, "it always takes turns");
}

#[test]
fn it_is_back_on_all_fours_when_it_is_time_to_sleep() {
    for (seed, sleep_after) in (1..=120).map(|i| (i, 4.0 + i as f32 / 10.0)) {
        let mut pet = one_of_many(seed, sleep_after);
        let seen = pastimes(&mut pet);
        assert!(!seen.is_empty() || sleep_after < 12.0, "{sleep_after}");
        pet.update(FRAME, Vec2::ZERO, &[]);
        assert_eq!((pet.stand, pet.groom), (0.0, 0.0), "{sleep_after}");
        assert!(pet.nap.is_some(), "{sleep_after}");
    }
}

#[test]
fn whatever_comes_up_gets_it_back_on_all_fours() {
    let here = Vec2::ZERO;
    for (event, step) in [
        (Some(Event::Press(Button::Left)), 0.0),
        (Some(Event::Press(Button::Middle)), 0.0),
        (Some(Event::Scroll(1)), 0.0),
        (None, 5.0),
    ] {
        let mut pet = Pet::new(Settings::default(), here);
        pet.plan(Pastime::Stand, 5.0);
        run(&mut pet, 6.5, here);
        assert_eq!(pet.pose().stand, 1.0);
        assert_eq!(pet.frame_budget(), None);
        let mut cursor = here;
        for i in 0..(rear::HURRY / FRAME.as_secs_f32()) as usize + 1 {
            cursor.x += step;
            let events = if i == 0 { event.as_slice() } else { &[] };
            pet.update(FRAME, cursor, events);
        }
        assert_eq!(pet.pose().stand, 0.0, "{event:?}");
    }
}
