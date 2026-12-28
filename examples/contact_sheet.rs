//! Renders the mouse in all its moods to one PNG, for looking at the artwork
//! without a compositor: `cargo run --example contact_sheet -- sheet.png`

use cheese_pointer::pet::{Button, Event, Mood, Pet, Settings};
use cheese_pointer::render::{Look, draw};
use glam::Vec2;
use std::f32::consts::TAU;
use std::time::Duration;
use tiny_skia::{Color, IntRect, Pixmap, PixmapPaint, Transform};

const FRAME: Duration = Duration::from_micros(16_667);
const CELL: u32 = 260;
const COLUMNS: u32 = 5;
const SCALE: f32 = 2.4;

fn after(seconds: f32, path: impl Fn(f32) -> Vec2, events: &[(f32, Event)]) -> Pet {
    let settings = Settings {
        sleep_after: Duration::from_secs(19),
        ..Settings::default()
    };
    let mut pet = Pet::new(settings, path(0.0));
    let dt = FRAME.as_secs_f32();
    for i in 0..(seconds / dt) as usize {
        let t = i as f32 * dt;
        let due: Vec<_> = events
            .iter()
            .filter(|(at, _)| (t..t + dt).contains(at))
            .map(|(_, event)| *event)
            .collect();
        pet.update(FRAME, path(t), &due);
    }
    pet
}

/// A pet that has come from the right and been doing something by itself for so long.
fn doing(mood: Mood, seconds: f32, from: Vec2) -> Pet {
    let settings = Settings {
        sleep_after: Duration::from_secs(3600),
        ..Settings::default()
    };
    let mut pet = Pet::new(settings, from);
    let mut frames = 0;
    let mut left = (seconds / FRAME.as_secs_f32()) as usize;
    while left > 0 {
        let t = frames as f32 * FRAME.as_secs_f32();
        pet.update(FRAME, from * (1.0 - 4.0 * t).max(0.0), &[]);
        frames += 1;
        left -= usize::from(pet.mood() == mood);
    }
    pet
}

/// The picture of the pet without the empty space around it.
fn cut_out(pet: &Pet, coat: &str) -> Pixmap {
    let reach = pet.reach();
    let side = (2.0 * reach * SCALE) as u32;
    let mut picture = Pixmap::new(side, side).unwrap();
    let look = Look {
        coat: coat.parse().unwrap(),
    };
    let origin = pet.tip() - Vec2::splat(reach);
    draw(pet, &look, &mut picture.as_mut(), origin, SCALE);
    let inked = |i: &usize| picture.pixels()[*i].alpha() > 0;
    let all = 0..(side * side) as usize;
    let (xs, ys): (Vec<_>, Vec<_>) = all
        .filter(inked)
        .map(|i| (i as u32 % side, i as u32 / side))
        .unzip();
    let (left, right) = (*xs.iter().min().unwrap(), *xs.iter().max().unwrap());
    let (top, bottom) = (ys[0], ys[ys.len() - 1]);
    let part = IntRect::from_xywh(left as i32, top as i32, right - left + 1, bottom - top + 1);
    picture.clone_rect(part.unwrap()).unwrap()
}

fn main() {
    let out = std::env::args()
        .nth(1)
        .unwrap_or("contact_sheet.png".into());
    let run = |degrees: f32| {
        let way = Vec2::from_angle(degrees / 360.0 * TAU);
        after(1.0, move |t| way * 420.0 * t, &[])
    };
    let press = Event::Press(Button::Left);
    let scroll = [0.1, 0.4, 0.7, 1.0, 1.3, 1.6].map(|t| (t, Event::Scroll(1)));
    let moods = [
        doing(Mood::Grooming, 1.14, Vec2::new(90.0, -40.0)),
        after(1.0, |t| Vec2::new(260.0 * t, 110.0 * t), &[(0.2, press)]),
        after(1.9, |t| Vec2::new((400.0 * t).min(40.0), 0.0), &scroll),
        doing(Mood::Standing, 1.2, Vec2::new(90.0, -60.0)),
        after(
            25.0,
            |t| Vec2::new((-400.0 * t).max(-90.0), (200.0 * t).min(40.0)),
            &[],
        ),
        after(
            1.0,
            |t| Vec2::new((-400.0 * t).max(-90.0), 0.0),
            &[(0.77, press)],
        ),
        after(
            1.0,
            |t| Vec2::Y * (400.0 * t).min(90.0),
            &[(0.8, Event::Press(Button::Right))],
        ),
        after(
            1.0,
            |t| Vec2::new((-400.0 * t).max(-90.0), 0.0),
            &[(0.55, Event::Press(Button::Middle))],
        ),
        after(1.0, |t| Vec2::new(-2400.0 * t, 900.0 * t), &[]),
        after(24.7, |t| Vec2::X * if t > 24.6 { 4.0 } else { 0.0 }, &[]),
    ];
    let headings = [
        0.0, 35.0, 90.0, 145.0, 180.0, 215.0, 250.0, 270.0, 290.0, 325.0,
    ]
    .map(run);
    let coats = ["gray", "white", "brown", "black", "cream"];
    let model = run(30.0);

    let pictures = (moods.iter().map(|pet| (pet, "gray")))
        .chain(headings.iter().map(|pet| (pet, "gray")))
        .chain(coats.iter().map(|coat| (&model, *coat)));
    let mut sheet = Pixmap::new(CELL * COLUMNS, CELL * 5).unwrap();
    let light = Color::from_rgba8(238, 240, 244, 255);
    let dark = Color::from_rgba8(40, 42, 54, 255);
    for (i, (pet, coat)) in pictures.enumerate() {
        let (column, row) = (i as u32 % COLUMNS, i as u32 / COLUMNS);
        let mut cell = Pixmap::new(CELL, CELL).unwrap();
        cell.fill(if row < 3 || (row == 4 && column % 2 == 0) {
            light
        } else {
            dark
        });
        let picture = cut_out(pet, coat);
        let middle = |length: u32| (CELL as i32 - length as i32) / 2;
        let (paint, id) = (PixmapPaint::default(), Transform::identity());
        let (x, y) = (middle(picture.width()), middle(picture.height()));
        cell.draw_pixmap(x, y, picture.as_ref(), &paint, id, None);
        let (x, y) = ((column * CELL) as i32, (row * CELL) as i32);
        sheet.draw_pixmap(x, y, cell.as_ref(), &paint, id, None);
    }
    sheet.save_png(&out).unwrap();
    println!("{out}");
}
