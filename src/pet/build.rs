//! The proportions of the animal.

/// The parts of the body that depend on its proportions, in logical pixels at
/// size 1.0.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Build {
    /// From the tip of the nose to where the skull sits on the spine.
    pub head: f32,
    /// From there to the root of the tail.
    pub trunk: f32,
    /// Between two joints of the tail.
    pub tail_segment: f32,
    /// How stout the trunk and the legs are, 1.0 being a cub's.
    pub girth: f32,
    /// How much fat there is on them, as a share of their thickness.
    pub fat: f32,
}

impl Build {
    /// `head` is its share of the length without the tail.
    pub fn new(head: f32, plumpness: f32) -> Self {
        // The smaller the head, the more grown and so the longer the mouse. The
        // numbers were found by looking at the result.
        let length = 53.1 - 47.4 * head;
        Self {
            head: head * length,
            trunk: (1.0 - head) * length,
            // The tail is about as long as the rest.
            tail_segment: length / (super::TAIL_JOINTS - 1) as f32,
            girth: 1.08 - 8.0 * (head - 0.32).powi(2),
            fat: 0.32 * plumpness,
        }
    }
}
