//! Renders the mouse in all its moods to one PNG, for looking at the artwork
//! without a compositor: `cargo run --example contact_sheet -- sheet.png`

use cheese_pointer::pet::{Button, Event, Pet, Settings};
use cheese_pointer::render::{Coat, draw};
use glam::Vec2;
use std::time::Duration;
use tiny_skia::{Color, Pixmap, PixmapPaint, Transform};

const FRAME: Duration = Duration::from_micros(16_667);
const CELL: f32 = 130.0;
const SCALE: f32 = 2.0;

fn after(seconds: f32, path: impl Fn(f32) -> Vec2, events: &[(f32, Event)]) -> Pet {
    let settings = Settings {
        sleep_after: Duration::from_secs(12),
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

fn main() {
    let out = std::env::args()
        .nth(1)
        .unwrap_or("contact_sheet.png".into());
    let still = |_| Vec2::ZERO;
    let press = Event::Press(Button::Left);
    let poses = [
        after(1.0, still, &[]),
        after(1.0, |t| Vec2::new(500.0 * t, 0.0), &[]),
        after(1.6, |t| Vec2::from_angle(t * 4.0) * 90.0, &[]),
        after(1.0, |t| Vec2::new(-2400.0 * t, 900.0 * t), &[]),
        after(1.0, still, &[(0.9, press)]),
        after(1.0, |t| Vec2::new(200.0 * t, -90.0 * t), &[(0.2, press)]),
        after(1.0, still, &[(0.8, Event::Press(Button::Right))]),
        after(6.2, still, &[]),
        after(18.0, still, &[]),
        after(18.1, |t| Vec2::X * if t > 18.0 { 4.0 } else { 0.0 }, &[]),
    ];
    let coats = ["gray", "white", "brown", "black", "cream"];
    let backdrops = [(238, 240, 244), (40, 42, 54)];

    let cell = (CELL * SCALE) as u32;
    let columns = poses.len() as u32 / 2;
    let mut sheet = Pixmap::new(cell * columns, cell * 5).unwrap();
    let mut tile = Pixmap::new(cell, cell).unwrap();
    let mut put = |pet: &Pet, coat: &str, column: u32, row: u32, (r, g, b)| {
        // Centre on the body rather than on the nose.
        let origin = pet.nose() - Vec2::splat(CELL * 0.5) + pet.lean() * 32.0;
        draw(
            pet,
            &coat.parse::<Coat>().unwrap(),
            &mut tile.as_mut(),
            origin,
            SCALE,
        );
        let mut cell_map = Pixmap::new(cell, cell).unwrap();
        cell_map.fill(Color::from_rgba8(r, g, b, 255));
        let (paint, id) = (PixmapPaint::default(), Transform::identity());
        cell_map.draw_pixmap(0, 0, tile.as_ref(), &paint, id, None);
        let (x, y) = ((column * cell) as i32, (row * cell) as i32);
        sheet.draw_pixmap(x, y, cell_map.as_ref(), &paint, id, None);
    };
    for (i, pet) in poses.iter().enumerate() {
        let (column, row) = (i as u32 % columns, i as u32 / columns);
        put(pet, "gray", column, row, backdrops[0]);
        put(pet, "gray", column, row + 2, backdrops[1]);
    }
    for (i, coat) in coats.iter().enumerate() {
        put(&poses[2], coat, i as u32, 4, backdrops[i % 2]);
    }
    sheet.save_png(&out).unwrap();
    println!("{out}");
}
