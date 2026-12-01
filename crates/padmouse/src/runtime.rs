//! The poll thread. It sleeps until activated, then reads the pad about every
//! 8 ms and feeds the [`Engine`]. Edge handling (activation callback, release on
//! deactivate) lives in [`Runner`] so it can be tested without a thread.

use crate::{Config, Engine, Injector, PadSource};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const POLL: Duration = Duration::from_millis(8);
/// A stalled thread must not teleport the cursor when it resumes.
const MAX_DT: f32 = 0.1;

pub(crate) struct Runner<P, I> {
    pub(crate) source: P,
    pub(crate) injector: I,
    engine: Engine,
    active: bool,
    on_activate: Box<dyn FnMut() + Send>,
    last: Option<Instant>,
}

impl<P: PadSource, I: Injector> Runner<P, I> {
    pub(crate) fn new(
        source: P,
        injector: I,
        config: Config,
        on_activate: Box<dyn FnMut() + Send>,
    ) -> Self {
        Self {
            source,
            injector,
            engine: Engine::new(config),
            active: false,
            on_activate,
            last: None,
        }
    }

    pub(crate) fn is_active(&self) -> bool {
        self.active
    }

    /// One poll. `want_active` is the latest `set_active` value.
    pub(crate) fn step(&mut self, want_active: bool, now: Instant) {
        if want_active && !self.active {
            self.active = true;
            self.last = None;
            (self.on_activate)();
        } else if !want_active && self.active {
            self.deactivate();
        }
        if !self.active {
            return;
        }
        let dt = self
            .last
            .map_or(0.0, |last| now.saturating_duration_since(last).as_secs_f32())
            .min(MAX_DT);
        self.last = Some(now);
        let pad = self.source.read();
        self.engine.tick(pad, dt, &mut self.injector);
    }

    /// Releases anything held and goes idle.
    pub(crate) fn deactivate(&mut self) {
        if self.active {
            self.engine.release_all(&mut self.injector);
            self.active = false;
            self.last = None;
        }
    }
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    wake: Condvar,
}

#[derive(Default)]
struct State {
    active: bool,
    stop: bool,
}

/// Handle to the pad-mouse thread. Dropping it stops the thread and releases
/// anything still held.
pub struct PadMouse {
    shared: Arc<Shared>,
    handle: Option<JoinHandle<()>>,
}

impl PadMouse {
    /// Starts the thread, idle. `on_activate` runs on that thread each time the
    /// mode goes from inactive to active (use it to show the toast).
    pub fn spawn<P, I>(
        source: P,
        injector: I,
        config: Config,
        on_activate: impl FnMut() + Send + 'static,
    ) -> Self
    where
        P: PadSource + Send + 'static,
        I: Injector + Send + 'static,
    {
        let shared = Arc::new(Shared::default());
        let thread_shared = Arc::clone(&shared);
        let handle = thread::Builder::new()
            .name("padmouse".into())
            .spawn(move || {
                let mut runner = Runner::new(source, injector, config, Box::new(on_activate));
                run(&thread_shared, &mut runner);
            })
            .ok();
        Self { shared, handle }
    }

    /// The real XInput and `SendInput` implementations, with the cursor speed
    /// scaled to the primary monitor.
    #[cfg(windows)]
    pub fn spawn_windows(on_activate: impl FnMut() + Send + 'static) -> Self {
        use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN};
        let width = unsafe { GetSystemMetrics(SM_CXSCREEN) };
        let config = if width > 0 {
            Config::for_screen_width(width as f32)
        } else {
            Config::default()
        };
        Self::spawn(
            crate::xinput::XInputSource::new(),
            crate::sendinput::SendInputInjector::new(),
            config,
            on_activate,
        )
    }

    /// Turns the mode on or off. Cheap and safe to call repeatedly.
    pub fn set_active(&self, active: bool) {
        let mut state = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.active != active {
            state.active = active;
            self.shared.wake.notify_all();
        }
    }
}

impl Drop for PadMouse {
    fn drop(&mut self) {
        {
            let mut state = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
            state.stop = true;
            self.shared.wake.notify_all();
        }
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn run<P: PadSource, I: Injector>(shared: &Shared, runner: &mut Runner<P, I>) {
    loop {
        let (want, stop) = {
            let state = shared.state.lock().unwrap_or_else(|e| e.into_inner());
            (state.active, state.stop)
        };
        if stop {
            runner.deactivate();
            return;
        }
        runner.step(want, Instant::now());

        let state = shared.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.stop || state.active != want {
            continue;
        }
        if want {
            drop(shared.wake.wait_timeout(state, POLL));
        } else if !runner.is_active() {
            // Idle: no polling at all until set_active or drop wakes us.
            drop(shared.wake.wait(state));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Key, MouseButton, PadState};
    use std::sync::mpsc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[derive(Default)]
    struct FakePad {
        pad: Option<PadState>,
        reads: usize,
    }
    impl PadSource for FakePad {
        fn read(&mut self) -> Option<PadState> {
            self.reads += 1;
            self.pad
        }
    }

    #[derive(Debug, PartialEq)]
    enum Event {
        Button(MouseButton, bool),
        Key(Key, bool),
    }
    #[derive(Default)]
    struct Recorder(Vec<Event>);
    impl Injector for Recorder {
        fn move_relative(&mut self, _: i32, _: i32) {}
        fn button(&mut self, button: MouseButton, down: bool) {
            self.0.push(Event::Button(button, down));
        }
        fn wheel(&mut self, _: i32, _: i32) {}
        fn key(&mut self, key: Key, down: bool) {
            self.0.push(Event::Key(key, down));
        }
    }

    fn runner(counter: Arc<AtomicUsize>) -> Runner<FakePad, Recorder> {
        Runner::new(
            FakePad { pad: Some(PadState::default()), reads: 0 },
            Recorder::default(),
            Config::default(),
            Box::new(move || {
                counter.fetch_add(1, Ordering::SeqCst);
            }),
        )
    }

    #[test]
    fn inactive_never_reads_the_pad_or_injects() {
        let count = Arc::new(AtomicUsize::new(0));
        let mut r = runner(count.clone());
        for _ in 0..5 {
            r.step(false, Instant::now());
        }
        assert_eq!(r.source.reads, 0);
        assert!(r.injector.0.is_empty());
        assert_eq!(count.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn activation_callback_fires_once_per_entry() {
        let count = Arc::new(AtomicUsize::new(0));
        let mut r = runner(count.clone());
        r.step(true, Instant::now());
        r.step(true, Instant::now());
        assert_eq!(count.load(Ordering::SeqCst), 1);
        r.step(false, Instant::now());
        r.step(true, Instant::now());
        assert_eq!(count.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn deactivating_releases_what_is_held() {
        let mut r = runner(Arc::new(AtomicUsize::new(0)));
        r.source.pad = Some(PadState { a: true, ..PadState::default() });
        r.step(true, Instant::now());
        r.source.pad = Some(PadState { a: true, select: true, ..PadState::default() });
        r.step(true, Instant::now());
        r.injector.0.clear();
        r.step(false, Instant::now());
        assert!(r.injector.0.contains(&Event::Button(MouseButton::Left, false)));
        assert!(r.injector.0.contains(&Event::Key(Key::Alt, false)));
        assert!(!r.is_active());
    }

    #[test]
    fn losing_the_pad_while_active_releases_held_input() {
        let mut r = runner(Arc::new(AtomicUsize::new(0)));
        r.source.pad = Some(PadState { b: true, ..PadState::default() });
        r.step(true, Instant::now());
        r.source.pad = None;
        r.injector.0.clear();
        r.step(true, Instant::now());
        assert_eq!(r.injector.0, vec![Event::Button(MouseButton::Right, false)]);
    }

    #[test]
    fn thread_activates_on_set_active_and_stops_on_drop() {
        let (tx, rx) = mpsc::channel();
        let mouse = PadMouse::spawn(
            FakePad::default(),
            Recorder::default(),
            Config::default(),
            move || {
                let _ = tx.send(());
            },
        );
        assert!(rx.recv_timeout(Duration::from_millis(100)).is_err(), "idle until activated");
        mouse.set_active(true);
        assert!(rx.recv_timeout(Duration::from_secs(2)).is_ok());
        drop(mouse); // must join without hanging
    }
}
