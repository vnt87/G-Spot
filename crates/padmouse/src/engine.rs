//! The pad-to-desktop logic: turns pad snapshots into injector calls. No I/O, so
//! it is fully testable with a fake [`Injector`].

use crate::{Injector, Key, MouseButton, PadState, Stick};

/// Tunables. `max_cursor_speed` is in pixels per second at full deflection;
/// callers scale it to the monitor (see [`Config::for_screen_width`]).
#[derive(Clone, Copy, Debug)]
pub struct Config {
    pub dead_zone: f32,
    pub max_cursor_speed: f32,
    /// Wheel notches per second at full deflection.
    pub max_scroll_notches: f32,
    /// A stick must pass this to count as a switcher step.
    pub step_threshold: f32,
    pub repeat_delay: f32,
    pub repeat_interval: f32,
}

impl Config {
    pub fn for_screen_width(width_px: f32) -> Self {
        Self { max_cursor_speed: width_px * 0.6, ..Self::default() }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            dead_zone: 0.2,
            max_cursor_speed: 1150.0,
            max_scroll_notches: 10.0,
            step_threshold: 0.5,
            repeat_delay: 0.38,
            repeat_interval: 0.16,
        }
    }
}

const WHEEL_DELTA: f32 = 120.0;

pub struct Engine {
    config: Config,
    clock: f32,
    carry_x: f32,
    carry_y: f32,
    scroll_v: f32,
    scroll_h: f32,
    left_down: bool,
    right_down: bool,
    alt_down: bool,
    /// -1 left, 1 right, 0 none: the switcher direction currently held.
    step_dir: i8,
    next_step_at: f32,
}

impl Engine {
    pub fn new(config: Config) -> Self {
        Self {
            config,
            clock: 0.0,
            carry_x: 0.0,
            carry_y: 0.0,
            scroll_v: 0.0,
            scroll_h: 0.0,
            left_down: false,
            right_down: false,
            alt_down: false,
            step_dir: 0,
            next_step_at: 0.0,
        }
    }

    /// Advances by `dt` seconds. `pad` is `None` when no controller is connected,
    /// which releases anything still held.
    pub fn tick(&mut self, pad: Option<PadState>, dt: f32, out: &mut impl Injector) {
        let Some(pad) = pad else {
            self.release_all(out);
            return;
        };
        self.clock += dt;

        self.update_switcher(&pad, out);
        self.update_buttons(&pad, out);
        self.update_cursor(pad.right, dt, out);
        if !pad.select {
            self.update_scroll(pad.left, dt, out);
        }
    }

    /// Releases every key and button this engine holds and clears motion state.
    /// Safe to call at any time, including when nothing is held.
    pub fn release_all(&mut self, out: &mut impl Injector) {
        if self.left_down {
            out.button(MouseButton::Left, false);
            self.left_down = false;
        }
        if self.right_down {
            out.button(MouseButton::Right, false);
            self.right_down = false;
        }
        if self.alt_down {
            out.key(Key::Alt, false);
            self.alt_down = false;
        }
        self.step_dir = 0;
        self.carry_x = 0.0;
        self.carry_y = 0.0;
        self.scroll_v = 0.0;
        self.scroll_h = 0.0;
    }

    fn update_switcher(&mut self, pad: &PadState, out: &mut impl Injector) {
        if !pad.select {
            if self.alt_down {
                out.key(Key::Alt, false);
                self.alt_down = false;
            }
            self.step_dir = 0;
            return;
        }
        if !self.alt_down {
            out.key(Key::Alt, true);
            self.alt_down = true;
            tap(out, Key::Tab);
            // A step already held when Select goes down waits for a fresh press.
            self.step_dir = direction(pad, self.config.step_threshold);
            self.next_step_at = self.clock + self.config.repeat_delay;
            return;
        }
        let dir = direction(pad, self.config.step_threshold);
        if dir == 0 {
            self.step_dir = 0;
            return;
        }
        if dir != self.step_dir {
            self.step_dir = dir;
            self.fire_step(dir, out);
            self.next_step_at = self.clock + self.config.repeat_delay;
        } else if self.clock >= self.next_step_at {
            self.fire_step(dir, out);
            self.next_step_at += self.config.repeat_interval;
        }
    }

    fn fire_step(&mut self, dir: i8, out: &mut impl Injector) {
        if dir < 0 {
            out.key(Key::Shift, true);
            tap(out, Key::Tab);
            out.key(Key::Shift, false);
        } else {
            tap(out, Key::Tab);
        }
    }

    fn update_buttons(&mut self, pad: &PadState, out: &mut impl Injector) {
        // The switcher owns the pad while Select is held: no new clicks start.
        let allow_new = !pad.select;
        if pad.a && !self.left_down && allow_new {
            out.button(MouseButton::Left, true);
            self.left_down = true;
        } else if !pad.a && self.left_down {
            out.button(MouseButton::Left, false);
            self.left_down = false;
        }
        if pad.b && !self.right_down && allow_new {
            out.button(MouseButton::Right, true);
            self.right_down = true;
        } else if !pad.b && self.right_down {
            out.button(MouseButton::Right, false);
            self.right_down = false;
        }
    }

    fn update_cursor(&mut self, stick: Stick, dt: f32, out: &mut impl Injector) {
        let (x, y) = self.shape(stick);
        // Screen y grows downward, stick y grows upward.
        self.carry_x += x * self.config.max_cursor_speed * dt;
        self.carry_y -= y * self.config.max_cursor_speed * dt;
        let dx = self.carry_x.trunc();
        let dy = self.carry_y.trunc();
        self.carry_x -= dx;
        self.carry_y -= dy;
        out.move_relative(dx as i32, dy as i32);
    }

    fn update_scroll(&mut self, stick: Stick, dt: f32, out: &mut impl Injector) {
        let (x, y) = self.shape(stick);
        let rate = self.config.max_scroll_notches * WHEEL_DELTA * dt;
        self.scroll_v += y * rate;
        self.scroll_h += x * rate;
        let v = self.scroll_v.trunc();
        let h = self.scroll_h.trunc();
        self.scroll_v -= v;
        self.scroll_h -= h;
        out.wheel(v as i32, h as i32);
    }

    /// Radial dead zone, rescaled so output starts at zero, then squared for
    /// precision near the centre. Keeps the stick's direction.
    fn shape(&self, stick: Stick) -> (f32, f32) {
        let magnitude = (stick.x * stick.x + stick.y * stick.y).sqrt();
        if magnitude <= self.config.dead_zone {
            return (0.0, 0.0);
        }
        let scaled = ((magnitude - self.config.dead_zone) / (1.0 - self.config.dead_zone)).min(1.0);
        let gain = scaled * scaled / magnitude;
        (stick.x * gain, stick.y * gain)
    }
}

fn tap(out: &mut impl Injector, key: Key) {
    out.key(key, true);
    out.key(key, false);
}

/// -1 for a left step, 1 for right, 0 for none (or both at once).
fn direction(pad: &PadState, threshold: f32) -> i8 {
    let left = pad.dpad_left || pad.left_bumper || pad.left.x < -threshold;
    let right = pad.dpad_right || pad.right_bumper || pad.left.x > threshold;
    match (left, right) {
        (true, false) => -1,
        (false, true) => 1,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq)]
    enum Event {
        Move(i32, i32),
        Button(MouseButton, bool),
        Wheel(i32, i32),
        Key(Key, bool),
    }

    #[derive(Default)]
    struct Recorder(Vec<Event>);

    impl Injector for Recorder {
        fn move_relative(&mut self, dx: i32, dy: i32) {
            if dx != 0 || dy != 0 {
                self.0.push(Event::Move(dx, dy));
            }
        }
        fn button(&mut self, button: MouseButton, down: bool) {
            self.0.push(Event::Button(button, down));
        }
        fn wheel(&mut self, vertical: i32, horizontal: i32) {
            if vertical != 0 || horizontal != 0 {
                self.0.push(Event::Wheel(vertical, horizontal));
            }
        }
        fn key(&mut self, key: Key, down: bool) {
            self.0.push(Event::Key(key, down));
        }
    }

    fn engine() -> Engine {
        Engine::new(Config::default())
    }

    fn step(engine: &mut Engine, pad: PadState, dt: f32) -> Vec<Event> {
        let mut rec = Recorder::default();
        engine.tick(Some(pad), dt, &mut rec);
        rec.0
    }

    fn pad() -> PadState {
        PadState::default()
    }

    #[test]
    fn stick_inside_dead_zone_does_not_move() {
        let mut e = engine();
        let p = PadState { right: Stick { x: 0.15, y: 0.1 }, ..pad() };
        assert!(step(&mut e, p, 0.1).is_empty());
    }

    #[test]
    fn full_right_moves_right_at_max_speed() {
        let mut e = engine();
        let p = PadState { right: Stick { x: 1.0, y: 0.0 }, ..pad() };
        assert_eq!(step(&mut e, p, 0.1), vec![Event::Move(115, 0)]);
    }

    #[test]
    fn stick_up_moves_cursor_up_the_screen() {
        let mut e = engine();
        let p = PadState { right: Stick { x: 0.0, y: 1.0 }, ..pad() };
        match step(&mut e, p, 0.1).as_slice() {
            [Event::Move(0, dy)] => assert!(*dy < 0),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn small_deflection_is_slower_than_large() {
        let slow = {
            let mut e = engine();
            let p = PadState { right: Stick { x: 0.5, y: 0.0 }, ..pad() };
            step(&mut e, p, 0.5)
        };
        match slow.as_slice() {
            [Event::Move(dx, 0)] => assert!(*dx > 0 && *dx < 575 / 2, "dx {dx}"),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn sub_pixel_motion_accumulates_across_ticks() {
        let mut e = engine();
        let p = PadState { right: Stick { x: 0.3, y: 0.0 }, ..pad() };
        let mut total = 0;
        for _ in 0..200 {
            for event in step(&mut e, p, 0.008) {
                if let Event::Move(dx, _) = event {
                    total += dx;
                }
            }
        }
        assert!(total > 0, "tiny steps must still add up, got {total}");
    }

    #[test]
    fn a_presses_and_releases_left_button_once() {
        let mut e = engine();
        let down = PadState { a: true, ..pad() };
        assert_eq!(step(&mut e, down, 0.01), vec![Event::Button(MouseButton::Left, true)]);
        assert!(step(&mut e, down, 0.01).is_empty(), "no repeat while held");
        assert_eq!(step(&mut e, pad(), 0.01), vec![Event::Button(MouseButton::Left, false)]);
    }

    #[test]
    fn b_is_right_click() {
        let mut e = engine();
        let down = PadState { b: true, ..pad() };
        assert_eq!(step(&mut e, down, 0.01), vec![Event::Button(MouseButton::Right, true)]);
        assert_eq!(step(&mut e, pad(), 0.01), vec![Event::Button(MouseButton::Right, false)]);
    }

    #[test]
    fn left_stick_up_scrolls_up_and_right_scrolls_right() {
        let mut e = engine();
        let p = PadState { left: Stick { x: 1.0, y: 1.0 }, ..pad() };
        let events = step(&mut e, p, 0.1);
        match events.as_slice() {
            [Event::Wheel(v, h)] => assert!(*v > 0 && *h > 0, "{v} {h}"),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn select_opens_switcher_and_release_commits() {
        let mut e = engine();
        let held = PadState { select: true, ..pad() };
        assert_eq!(
            step(&mut e, held, 0.01),
            vec![
                Event::Key(Key::Alt, true),
                Event::Key(Key::Tab, true),
                Event::Key(Key::Tab, false),
            ]
        );
        assert!(step(&mut e, held, 0.01).is_empty());
        assert_eq!(step(&mut e, pad(), 0.01), vec![Event::Key(Key::Alt, false)]);
    }

    #[test]
    fn dpad_right_steps_forward_and_left_steps_back() {
        let mut e = engine();
        step(&mut e, PadState { select: true, ..pad() }, 0.01);
        let right = PadState { select: true, dpad_right: true, ..pad() };
        assert_eq!(
            step(&mut e, right, 0.01),
            vec![Event::Key(Key::Tab, true), Event::Key(Key::Tab, false)]
        );
        let left = PadState { select: true, dpad_left: true, ..pad() };
        assert_eq!(
            step(&mut e, left, 0.01),
            vec![
                Event::Key(Key::Shift, true),
                Event::Key(Key::Tab, true),
                Event::Key(Key::Tab, false),
                Event::Key(Key::Shift, false),
            ]
        );
    }

    #[test]
    fn held_direction_repeats_after_the_delay() {
        let mut e = engine();
        step(&mut e, PadState { select: true, ..pad() }, 0.01);
        let right = PadState { select: true, dpad_right: true, ..pad() };
        assert_eq!(step(&mut e, right, 0.01).len(), 2); // first step
        assert!(step(&mut e, right, 0.2).is_empty()); // inside the 380 ms delay
        assert_eq!(step(&mut e, right, 0.2).len(), 2); // delay passed
        assert!(step(&mut e, right, 0.05).is_empty());
        assert_eq!(step(&mut e, right, 0.12).len(), 2); // 160 ms repeat
    }

    #[test]
    fn bumpers_and_left_stick_also_step() {
        let mut e = engine();
        step(&mut e, PadState { select: true, ..pad() }, 0.01);
        let rb = PadState { select: true, right_bumper: true, ..pad() };
        assert_eq!(step(&mut e, rb, 0.01).len(), 2);
        step(&mut e, PadState { select: true, ..pad() }, 0.01);
        let stick = PadState { select: true, left: Stick { x: -0.9, y: 0.0 }, ..pad() };
        assert_eq!(step(&mut e, stick, 0.01).len(), 4);
    }

    #[test]
    fn scroll_and_new_clicks_are_suspended_while_select_is_held() {
        let mut e = engine();
        let p = PadState { select: true, a: true, left: Stick { x: 0.0, y: 1.0 }, ..pad() };
        let events = step(&mut e, p, 0.1);
        assert!(!events.iter().any(|ev| matches!(ev, Event::Wheel(..))));
        assert!(!events.iter().any(|ev| matches!(ev, Event::Button(..))));
    }

    #[test]
    fn an_already_held_click_still_releases_when_select_goes_down() {
        let mut e = engine();
        step(&mut e, PadState { a: true, ..pad() }, 0.01);
        let events = step(&mut e, PadState { select: true, ..pad() }, 0.01);
        assert!(events.contains(&Event::Button(MouseButton::Left, false)));
    }

    #[test]
    fn disconnect_releases_everything_held() {
        let mut e = engine();
        step(&mut e, PadState { a: true, b: true, ..pad() }, 0.01);
        step(&mut e, PadState { a: true, b: true, select: true, ..pad() }, 0.01);
        let mut rec = Recorder::default();
        e.tick(None, 0.01, &mut rec);
        assert!(rec.0.contains(&Event::Button(MouseButton::Left, false)));
        assert!(rec.0.contains(&Event::Button(MouseButton::Right, false)));
        assert!(rec.0.contains(&Event::Key(Key::Alt, false)));
    }

    #[test]
    fn release_all_is_idempotent() {
        let mut e = engine();
        step(&mut e, PadState { select: true, ..pad() }, 0.01);
        let mut first = Recorder::default();
        e.release_all(&mut first);
        assert_eq!(first.0, vec![Event::Key(Key::Alt, false)]);
        let mut second = Recorder::default();
        e.release_all(&mut second);
        assert!(second.0.is_empty());
    }
}
