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
    let heading = (pet.nose - pet.neck).normalize();
    assert!(heading.x.abs() > 0.9, "not seen from the side: {heading}");
    assert_eq!(pet.frame_budget(), None);
    assert_intact(&pet);

    run(&mut pet, 2.0, here);
    assert_eq!(pet.wheel(), 0.0);
    assert!(pet.frame_budget().is_some());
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

#[test]
fn a_middle_click_makes_it_whirl_around_its_nose_once() {
    for speed in [0.0, 5.0, 40.0] {
        let mut pet = pet(Role::Pointer);
        let mut cursor = Vec2::new(500.0, 500.0);
        for _ in 0..60 {
            cursor.x += 5.0;
            pet.update(FRAME, cursor, &[]);
        }
        let heading = |pet: &Pet| pet.nose - pet.neck;
        let before = heading(&pet);
        let (mut last, mut turned, mut events) = (before, 0.0, &[Event::Press(Button::Middle)][..]);
        while pet.whirl > 0.0 || !events.is_empty() {
            // Across the way it faces, which would turn it otherwise.
            cursor.y += speed;
            pet.update(FRAME, cursor, events);
            events = &[];
            assert_eq!(pet.tip(), cursor);
            assert_intact(&pet);
            turned += last.angle_to(heading(&pet));
            last = heading(&pet);
        }
        assert!((turned - TAU).abs() < 0.01, "at {speed}: {turned}");
        assert!(before.angle_to(last).abs() < 0.01);
    }
}

#[test]
fn a_middle_click_takes_it_out_of_the_wheel() {
    let mut pet = pet(Role::Pointer);
    let here = Vec2::new(500.0, 500.0);
    pet.update(FRAME, here, &[Event::Scroll(1)]);
    run(&mut pet, 0.4, here);
    assert!(pet.wheel > 0.9);
    pet.update(FRAME, here, &[Event::Press(Button::Middle)]);
    run(&mut pet, 0.15, here);
    assert!(pet.wheel < 0.02, "{}", pet.wheel);
    assert!(pet.whirl > 0.0);
}
