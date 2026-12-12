//! The short entrance when the window opens: the sidebar slides in from the left, the
//! page rises a little, and the brand tile and the orb grow softly into place. It takes
//! about 600 ms, blocks nothing, and is skipped when the system asks for less motion.

use std::time::{Duration, Instant};

/// How long the whole entrance takes.
pub const LENGTH: Duration = Duration::from_millis(600);

/// Where each part starts and how long it moves, in milliseconds.
const SIDEBAR: (u64, u64) = (0, 420);
const PAGE: (u64, u64) = (90, 510);
const GROW: (u64, u64) = (140, 460);

/// How far the sidebar and the page travel, and how small the grown parts start.
const SIDEBAR_SHIFT: f32 = 14.0;
const PAGE_SHIFT: f32 = 12.0;
const GROW_FROM: f32 = 0.82;

/// Where every moving part is at one moment of the entrance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub sidebar_opacity: f32,
    pub sidebar_shift: f32,
    pub page_opacity: f32,
    pub page_shift: f32,
    /// Scale of the brand tile and the orb, up to 1.
    pub grow: f32,
}

impl Pose {
    /// Everything in place: what is drawn once the entrance is over.
    pub const AT_REST: Pose = Pose {
        sidebar_opacity: 1.0,
        sidebar_shift: 0.0,
        page_opacity: 1.0,
        page_shift: 0.0,
        grow: 1.0,
    };

    fn at(elapsed: Duration) -> Pose {
        let sidebar = progress(elapsed, SIDEBAR);
        let page = progress(elapsed, PAGE);
        let grow = progress(elapsed, GROW);
        Pose {
            sidebar_opacity: sidebar,
            sidebar_shift: -SIDEBAR_SHIFT * (1.0 - sidebar),
            page_opacity: page,
            page_shift: PAGE_SHIFT * (1.0 - page),
            grow: GROW_FROM + (1.0 - GROW_FROM) * grow,
        }
    }
}

/// A running entrance. Ask for the pose of each frame until it says it's over.
#[derive(Clone, Copy, Debug)]
pub struct Entrance {
    started: Instant,
}

impl Entrance {
    pub fn start() -> Entrance {
        Entrance {
            started: Instant::now(),
        }
    }

    /// The pose for now, or `None` once the entrance is over.
    pub fn pose(&self) -> Option<Pose> {
        let elapsed = self.started.elapsed();
        (elapsed < LENGTH).then(|| Pose::at(elapsed))
    }
}

/// 0 to 1 over `(delay, length)` milliseconds, easing out so the motion settles gently.
fn progress(elapsed: Duration, (delay, length): (u64, u64)) -> f32 {
    let t = elapsed.as_millis().saturating_sub(u128::from(delay)) as f32 / length as f32;
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_part_settles_within_the_entrance() {
        for (delay, length) in [SIDEBAR, PAGE, GROW] {
            assert!(Duration::from_millis(delay + length) <= LENGTH);
        }
        assert_eq!(Pose::at(LENGTH), Pose::AT_REST);
    }

    #[test]
    fn parts_start_hidden_and_small() {
        let first = Pose::at(Duration::ZERO);
        assert_eq!(first.sidebar_opacity, 0.0);
        assert_eq!(first.page_opacity, 0.0);
        assert!(first.sidebar_shift < 0.0 && first.page_shift > 0.0);
        assert_eq!(first.grow, GROW_FROM);
    }

    #[test]
    fn progress_only_moves_forward() {
        let mut last = 0.0;
        for ms in (0..=700).step_by(20) {
            let now = progress(Duration::from_millis(ms), PAGE);
            assert!(now >= last);
            last = now;
        }
    }
}
