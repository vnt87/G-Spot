//! Pointer hiding for hands-off input: the pointer disappears while a pad or the
//! keyboard drives the UI, and comes back on the next real mouse movement.

/// How far the OS pointer may move before it counts as reaching for the mouse
/// rather than as sensor jitter, in physical pixels.
const MOVEMENT_THRESHOLD: i32 = 2;

/// Where the pointer was and whether the app is hiding it.
#[derive(Default)]
pub struct PointerMode {
    hidden: bool,
    last_pos: Option<(i32, i32)>,
}

impl PointerMode {
    /// Feeds one active tick. `hands_off` is true when the tick carried pad or
    /// key input; `pos` is the cursor position sampled before any hide.
    /// Returns whether the pointer should stay hidden this tick.
    pub fn observe(&mut self, hands_off: bool, pos: Option<(i32, i32)>) -> bool {
        if let Some(pos) = pos {
            if let Some(last) = self.last_pos {
                let moved = (pos.0 - last.0).abs() + (pos.1 - last.1).abs();
                if moved >= MOVEMENT_THRESHOLD {
                    self.hidden = false;
                }
            }
            self.last_pos = Some(pos);
        }
        if hands_off {
            self.hidden = true;
        }
        self.hidden
    }

    /// Forgets the mode while another window has the screen.
    pub fn reset(&mut self) {
        self.hidden = false;
        self.last_pos = None;
    }
}

#[cfg(test)]
mod tests {
    use super::PointerMode;

    #[test]
    fn sees_no_hands_off_input_and_keeps_the_pointer() {
        let mut mode = PointerMode::default();
        assert!(!mode.observe(false, Some((100, 100))));
    }

    #[test]
    fn hides_for_pad_or_key_input() {
        let mut mode = PointerMode::default();
        assert!(mode.observe(true, Some((10, 10))));
    }

    #[test]
    fn stays_hidden_while_the_cursor_is_still() {
        let mut mode = PointerMode::default();
        assert!(mode.observe(true, Some((10, 10))));
        assert!(mode.observe(false, Some((10, 10))));
    }

    #[test]
    fn shows_again_after_real_movement() {
        let mut mode = PointerMode::default();
        assert!(mode.observe(true, Some((10, 10))));
        assert!(!mode.observe(false, Some((10, 12))));
    }

    #[test]
    fn ignores_one_pixel_of_jitter() {
        let mut mode = PointerMode::default();
        assert!(mode.observe(true, Some((10, 10))));
        assert!(mode.observe(false, Some((10, 11))));
    }

    #[test]
    fn a_reset_shows_the_pointer() {
        let mut mode = PointerMode::default();
        assert!(mode.observe(true, Some((10, 10))));
        mode.reset();
        assert!(!mode.observe(false, Some((10, 10))));
    }
}
