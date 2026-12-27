//! How the mouse throws its tail at the point that was clicked.
//!
//! As with a whip, the movement starts in the body: the hips draw back to the
//! other side, are thrown around with a hop of the hind legs, and stop. The tail
//! follows late and strikes. The nose stays where it is all the time.

/// How long all of it takes, in seconds.
pub const TIME: f32 = 0.65;
/// The tip of the tail strikes when this much of it is over.
pub const STRIKE: f32 = 0.4;

/// How far the body is turned around the nose, in radians, towards the side that
/// the tail comes from.
pub fn turn(progress: f32) -> f32 {
    const KEYS: [(f32, f32); 5] = [
        (0.0, 0.0),
        (0.16, -0.25),
        (0.36, 0.4),
        (0.5, 0.4),
        (1.0, 0.0),
    ];
    between(&KEYS, progress)
}

/// How far the trunk is bent to that side, in radians.
pub fn bend(progress: f32) -> f32 {
    const KEYS: [(f32, f32); 5] = [
        (0.0, 0.0),
        (0.18, -0.35),
        (0.4, 0.8),
        (0.5, 0.8),
        (1.0, 0.0),
    ];
    between(&KEYS, progress)
}

/// How much is left of the posture that it was in when it began, which is that of
/// the time before if it is asked to strike twice in a row.
pub fn left_over(progress: f32) -> f32 {
    between(&[(0.0, 1.0), (0.28, 0.0)], progress)
}

/// How high the hind legs are off the ground, 1.0 being the most. A smaller hop
/// takes them back.
pub fn hop(progress: f32) -> f32 {
    const KEYS: [(f32, f32); 7] = [
        (0.0, 0.0),
        (0.14, 0.0),
        (0.28, 1.0),
        (0.4, 0.0),
        (0.58, 0.0),
        (0.74, 0.5),
        (0.9, 0.0),
    ];
    between(&KEYS, progress)
}

/// Moves smoothly from key to key, each being a time and a value.
fn between(keys: &[(f32, f32)], time: f32) -> f32 {
    let last = keys[keys.len() - 1].1;
    let pair = keys.windows(2).find(|pair| time < pair[1].0);
    pair.map_or(last, |pair| {
        let [(from, a), (to, b)] = [pair[0], pair[1]];
        let t = ((time - from) / (to - from)).max(0.0);
        a + (b - a) * t * t * (3.0 - 2.0 * t)
    })
}
