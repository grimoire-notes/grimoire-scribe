//! liveink.rs: what a stroke goes through while the pen draws it, the same on a notebook's page (editor.rs) and in an ink
//! box (inkbox.rs): a sample taken into the stroke as the page file keeps it, the mode the panel is in under the pen, the
//! refresh that puts its grays right once the pen rests, and the hand that holds the pen, which taps nothing.
//!
//! What makes it fast is that nothing waits under the pen (docs/INK-PERFORMANCE.md): a sample's dabs go on the canvas, and
//! their box alone on the screen in a Fast refresh, which the main loop sends when it has caught up with the pen. No other
//! refresh, and none that waits, before the lift.

use crate::prelude::*;

/// A sample of the pen for the stroke under way: smoothed where the stroke is, from the beginning again after a `gap` (the
/// samples before it were lost: a straight line to where the pen is, not one eased from where the smoothing had got to),
/// then as the page file will keep it, so that what is drawn now is what opening it again draws. `zoom` is how many px of
/// the sample's a px of the stroke's is: 1 on a page, whose samples come in its own px.
pub fn ink_sample(sm: &mut Smoother, smoothing: f32, p: &mut PenSample, gap: bool, zoom: f32) {
    if gap {
        smoother_reset(sm);
    }
    smoother_apply(sm, smoothing, p);
    if zoom != 1.0 {
        p.x /= zoom;
        p.y /= zoom;
    }
    sample_as_stored(p);
}

/// The panel made ready for a stroke that begins. Ink asks for the pen mode (where it is on); an erase stroke is live ink
/// without it, as the stroke eraser is (the driver's pen path is for ink going down).
pub fn ink_live(erase: bool) {
    #[cfg(test)]
    LIVE.with(|l| l.set(Some(erase)));
    if erase {
        display_live_ink(true);
    } else {
        display_pen_mode(true);
    }
}
/// The pen has lifted, whatever it drew.
pub fn ink_lifted() {
    #[cfg(test)]
    LIVE.with(|l| l.set(None));
    display_pen_mode(false);
}
#[cfg(test)]
thread_local!(static LIVE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) });
/// Tests: what ink_live was last asked for (whether the stroke erases), None since the lift.
#[cfg(test)]
pub(crate) fn ink_live_now() -> Option<bool> {
    LIVE.with(|l| l.get())
}

/// Whether the writing has paused, for the refresh that puts right what the fast ones left: the pen gone from the screen
/// for SETTLE_LEFT_MS (not just lifted high for a moment), or near for too long since the last stroke, at `from`.
pub fn ink_paused(now: u32, from: u32, pen_near: bool, pen_left: u32) -> bool {
    now.wrapping_sub(from) >= SETTLE_NEAR_MS || (!pen_near && now.wrapping_sub(pen_left) >= SETTLE_LEFT_MS)
}
/// The pen's last stroke is settled this long after the pen has left its range, or, while it stays near, this long after
/// the stroke.
pub const SETTLE_LEFT_MS: u32 = 150;
pub const SETTLE_NEAR_MS: u32 = 1500;

/// Whether the settle of r (screen px) has to wait for the next flush: where it is judged by what the panel shows, a fast
/// frame of r that is still to be sent would be sent twice (editor.rs settle_waits_for_flush has the whole of it).
pub fn ink_settle_waits(a: &App, r: Rect) -> bool {
    ink_black_or_none() && !rect_is_empty(a.dirty) && rect_overlaps(a.dirty, r)
}

/// The settle of r, which the screen holds as it is to be: a refresh in grays, with Ink edges at Solid (or Gray ink at Dots)
/// only of the part the panel shows otherwise. False when it shows all of it already.
pub fn ink_settle(a: &mut App, r: Rect) -> bool {
    let d = if ink_black_or_none() { display_settle_area(&a.screen, r) } else { r };
    if rect_is_empty(d) {
        return false;
    }
    app_invalidate(a, d, RefreshMode::Ui);
    true
}

/// How long after the pen's last sign a finger is still the hand that holds it (pixelart.rs PEN_HAND_MS), by its comings,
/// its goings and its lifts (now_ms).
#[derive(Clone, Copy, Debug, Default)]
pub struct PenHand {
    /// in range: it draws, or hovers
    pub near: bool,
    /// when it left, and when its last contact lifted; 0: never
    pub left: u32,
    pub up: u32,
}
impl PenHand {
    /// The pen seen near the screen, or leaving its range.
    pub fn hover(&mut self, near: bool, now: u32) {
        if self.near && !near {
            self.left = now;
        }
        self.near = near;
    }
    /// A finger's contact now is the hand's, and taps nothing.
    pub fn holds(&self, now: u32) -> bool {
        let recent = |t: u32| t != 0 && now.wrapping_sub(t) < PEN_HAND_MS;
        self.near || recent(self.up) || recent(self.left)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page's sample is what the smoothing gives, as the file keeps it; a gap begins the smoothing again; and in a box the
    /// smoothing is the hand's own, whatever the box is shown at.
    #[test]
    fn a_sample_is_smoothed_on_the_glass_and_kept_as_the_file_keeps_it() {
        let at = |x: f32| PenSample { x, y: 40.0, pressure: 0.123_456, tilt_x: 12.345_6, ..PenSample::default() };
        let run = |zoom: f32, gap: bool| {
            let mut sm = Smoother::default();
            let (mut p, mut q) = (at(10.0), at(20.0));
            ink_sample(&mut sm, 0.8, &mut p, false, zoom);
            ink_sample(&mut sm, 0.8, &mut q, gap, zoom);
            (p, q)
        };
        let (p, q) = run(1.0, false);
        assert_eq!(p.x, 10.0);
        assert!(q.x > 10.0 && q.x < 20.0, "eased: {}", q.x);
        let mut again = q;
        sample_as_stored(&mut again);
        assert_eq!((again.pressure.to_bits(), again.tilt_x.to_bits()), (q.pressure.to_bits(), q.tilt_x.to_bits()));
        assert_eq!(run(1.0, true).1.x, 20.0, "after a gap, where the pen is");
        assert_eq!(run(2.0, false).1.x, q.x / 2.0);
    }

    #[test]
    fn writing_has_paused_once_the_pen_is_gone_or_has_waited() {
        let from = 10_000;
        assert!(!ink_paused(from + 100, from, true, 0));
        assert!(!ink_paused(from + SETTLE_NEAR_MS - 1, from, true, 0));
        assert!(ink_paused(from + SETTLE_NEAR_MS, from, true, 0));
        assert!(!ink_paused(from + 100, from, false, from + 20));
        assert!(ink_paused(from + 20 + SETTLE_LEFT_MS, from, false, from + 20));
        // (across the clock's turn too)
        assert!(ink_paused(40, u32::MAX - 200, false, u32::MAX - 180));
    }

    #[test]
    fn the_hand_that_holds_the_pen_taps_nothing() {
        let mut h = PenHand::default();
        assert!(!h.holds(5), "no pen yet");
        h.hover(true, 100);
        assert!(h.holds(100_000));
        h.hover(false, 1000);
        assert!(h.holds(1000 + PEN_HAND_MS - 1) && !h.holds(1000 + PEN_HAND_MS));
        h.up = 1500;
        assert!(h.holds(1500 + PEN_HAND_MS - 1) && !h.holds(1500 + PEN_HAND_MS));
    }
}
