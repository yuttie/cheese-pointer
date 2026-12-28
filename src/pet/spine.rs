//! The line from the nose over the neck to the rump, as seen from above.

use glam::Vec2;

/// How many links the trunk has, which can bend to the side between them.
pub(crate) const LINKS: usize = 4;

/// Lengths are in logical pixels at size 1.0, and places are seen from the tip of the
/// nose.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Spine {
    head: Vec2,
    /// From the neck to the rump, and how long a link is.
    joints: [Vec2; LINKS + 1],
    link: f32,
}

impl Spine {
    /// `head` is where the head points, and `joints` go from the neck to the rump.
    pub fn new(head: Vec2, joints: [Vec2; LINKS + 1], trunk: f32) -> Self {
        Self {
            head,
            joints,
            link: trunk / LINKS as f32,
        }
    }

    /// Where the skeleton is that far `back` from the neck, which is negative ahead of
    /// it, and where it points there.
    pub fn at(&self, back: f32) -> (Vec2, Vec2) {
        /// It is not angular but curved: it is the mean of what is so near.
        const CURVE: f32 = 7.0;
        let (from, to) = (back - CURVE, back + CURVE);
        let (mut at, mut forward) = (Vec2::ZERO, Vec2::ZERO);
        // The head goes on beyond the nose, and the last link beyond the rump.
        for i in 0..=LINKS {
            let (start, end) = match i {
                0 => (f32::MIN, 0.0),
                LINKS => ((LINKS - 1) as f32 * self.link, f32::MAX),
                _ => ((i - 1) as f32 * self.link, i as f32 * self.link),
            };
            let (from, to) = (from.max(start), to.min(end));
            if from >= to {
                continue;
            }
            let (joint, way, place) = if i == 0 {
                (self.joints[0], self.head, 0.0)
            } else {
                let (a, b) = (self.joints[i - 1], self.joints[i]);
                (a, (a - b).normalize_or(self.head), start)
            };
            let share = (to - from) / (2.0 * CURVE);
            at += (joint - way * (from.midpoint(to) - place)) * share;
            forward += way * share;
        }
        (at, forward.normalize_or(self.head))
    }

    /// The same for something that is to the side of it.
    pub fn point(&self, back: f32, side: f32) -> Vec2 {
        let (at, forward) = self.at(back);
        at + forward.perp() * side
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_straight_except_where_it_bends() {
        let straight = std::array::from_fn(|i| Vec2::X * (-12.0 - 6.0 * i as f32));
        let spine = Spine::new(Vec2::X, straight, 24.0);
        for back in [-12.0, -3.0, 0.0, 8.0, 15.0, 24.0, 40.0] {
            let (at, forward) = spine.at(back);
            assert!((at - Vec2::X * (-12.0 - back)).length() < 1e-4, "{at}");
            assert!((forward - Vec2::X).length() < 1e-5);
        }
        // The head looks to the side.
        let neck = Vec2::Y * -12.0;
        let bent = straight.map(|at| at - straight[0] + neck);
        let spine = Spine::new(Vec2::Y, bent, 24.0);
        assert!((spine.at(-12.0).0).length() < 1e-4);
        assert!((spine.at(20.0).0 - (neck - Vec2::X * 20.0)).length() < 1e-4);
        let (_, forward) = spine.at(0.0);
        assert!((forward - Vec2::ONE.normalize()).length() < 1e-4);
    }
}
