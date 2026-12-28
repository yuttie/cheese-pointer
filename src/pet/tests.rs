use super::*;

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
    assert!((pet.neck.distance(pet.rump) - build.trunk).abs() < 0.01);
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
        run(&mut pet, GROOM_START + 1.0, here);
        assert_eq!(pet.pose().groom, 1.0);
        pet.update(FRAME, here, &[event]);
        if let Event::Press(button) = event {
            pet.update(FRAME, here, &[Event::Release(button)]);
        }
        run(&mut pet, GROOM_DROP, here);
        assert_eq!(pet.pose().groom, 0.0, "{event:?}");
    }
}

#[test]
fn grooming_is_a_smooth_motion() {
    let mut pet = pet(Role::Pointer);
    let here = Vec2::new(500.0, 500.0);
    let raised = |pet: &Pet| pet.pose().groom;
    run(&mut pet, GROOM_START - 0.1, here);
    assert_eq!(raised(&pet), 0.0);
    assert!(pet.frame_budget().is_some());
    run(&mut pet, 0.1 + GROOM_RAISE / 2.0, here);
    assert!((0.3..0.7).contains(&raised(&pet)));
    assert_eq!(pet.frame_budget(), None);
    run(&mut pet, GROOM_RAISE, here);
    assert_eq!(raised(&pet), 1.0);
    run(&mut pet, GROOM_LENGTH, here);
    assert_eq!(raised(&pet), 0.0);
    assert!(pet.frame_budget().is_some());
}

#[test]
fn scrolling_puts_it_into_a_wheel_for_a_while() {
    let mut pet = pet(Role::Pointer);
    let here = Vec2::new(500.0, 500.0);
    pet.update(FRAME, here, &[Event::Scroll(1)]);
    // Hyprland reports scrolling every 0.3 s at most.
    for _ in 0..3 {
        run(&mut pet, 0.3, here);
        pet.update(FRAME, here, &[Event::Scroll(1)]);
    }
    assert!(pet.wheel() > 0.95);
    assert!(pet.wheel_speed > WHEEL_SPEED * 0.9);
    assert_eq!(pet.tip(), here);
    assert_eq!(pet.frame_budget(), None);
    assert_intact(&pet);

    run(&mut pet, 2.0, here);
    assert_eq!(pet.wheel(), 0.0);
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
        let mut side = None;
        // Down, up, and down again, without leaving the wheel.
        for way in [1, -1, 1] {
            for _ in 0..2 {
                pet.update(FRAME, here, &[Event::Scroll(way)]);
                run(&mut pet, 0.3, here);
            }
            assert!(pet.wheel() > 0.9);
            let heading = (pet.nose - pet.neck).normalize();
            assert!(heading.y * way as f32 > 0.99, "{way}: {heading}");
            // The stand stays on the side where it is.
            let last = side.replace(heading.x.signum());
            assert!(last.is_none_or(|last| last == heading.x.signum()));
            assert_intact(&pet);
        }
    }
}

#[test]
fn it_leaves_the_wheel_when_the_pointer_moves_on() {
    let mut pet = pet(Role::Pointer);
    let here = Vec2::new(500.0, 500.0);
    pet.update(FRAME, here, &[Event::Scroll(1)]);
    run(&mut pet, 0.3, here);
    assert!(pet.wheel() > 0.9);
    for i in 0..25 {
        pet.update(FRAME, here + Vec2::X * 10.0 * i as f32, &[]);
    }
    assert!(pet.wheel() < 0.1);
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

/// Clicks the wheel at the start of each of the `presses` and runs until the mouse
/// is at rest. Calls `check` for every frame.
fn lash_tail(presses: &[usize], mut check: impl FnMut(&Pet, usize)) {
    let mut pet = pet(Role::Pointer);
    let here = Vec2::new(800.0, 500.0);
    for i in (0..60).rev() {
        pet.update(FRAME, here - Vec2::X * i as f32 * 5.0, &[]);
    }
    run(&mut pet, 0.3, here);
    let before = pet.spine(Vec3::ZERO);
    for frame in 0..presses[presses.len() - 1] + 100 {
        let press = [Event::Press(Button::Middle)];
        let events = presses.contains(&frame).then_some(&press[..]);
        pet.update(FRAME, here, events.unwrap_or_default());
        assert_eq!(pet.tip(), here);
        assert_intact(&pet);
        check(&pet, frame);
    }
    assert_eq!(pet.lash, 0.0);
    assert_eq!(pet.spine(pet.thrown()), before);
}

const STRIKE_FRAME: usize = (lash::TIME * lash::STRIKE * 60.0) as usize;

#[test]
fn it_throws_its_hips_around_to_lash_its_tail() {
    // Once, and again before it is back.
    for presses in [&[0][..], &[0, STRIKE_FRAME + 3]] {
        let mut last = None;
        let mut strikes = 0;
        lash_tail(presses, |pet, frame| {
            let [_, neck, rump] = pet.spine(pet.thrown());
            let step = rump.distance(last.unwrap_or(rump));
            assert!(step < 13.0, "it jumps by {step} in frame {frame}");
            last = Some(rump);
            // Towards the viewer.
            strikes += usize::from(rump.y > neck.y + 20.0 && pet.lash_progress() < lash::STRIKE);
        });
        assert!(strikes >= presses.len(), "{strikes}");
    }
}

#[test]
fn its_feet_do_not_slide_when_it_lashes_its_tail() {
    let mut last = [None; 4];
    let mut steps = [0; 4];
    lash_tail(&[0, STRIKE_FRAME + 3], |pet, frame| {
        let body = pet.spine(pet.thrown());
        let feet = pet.stance().concat();
        for (i, foot) in feet.iter().enumerate() {
            let stand = pet.spine(foot.thrown);
            let (stood, lift) = last[i].unwrap_or((stand, 0.0));
            if foot.lift == 0.0 && lift == 0.0 {
                assert_eq!(stand, stood, "foot {i} slides in frame {frame}");
            }
            steps[i] += usize::from(foot.lift > 0.0 && lift == 0.0);
            last[i] = Some((stand, foot.lift));
            // The forefeet are at the neck and the hind feet at the rump.
            let joint = if i < 2 { 1 } else { 2 };
            let away = stand[joint].distance(body[joint]);
            assert!(away < 16.0, "{away} is out of reach in frame {frame}");
        }
        let standing = feet.iter().filter(|foot| foot.lift == 0.0).count();
        assert!(standing >= 2, "{standing} feet stand in frame {frame}");
    });
    // The tail comes from the right.
    assert_eq!(steps, [4, 0, 6, 6]);
}
