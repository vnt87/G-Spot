//! Real [`Injector`]: synthesizes input with `SendInput`.

use crate::{Injector, Key, MouseButton};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP,
    MOUSE_EVENT_FLAGS, MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_WHEEL, MOUSEINPUT,
    SendInput, VIRTUAL_KEY, VK_LSHIFT, VK_MENU, VK_TAB,
};

#[derive(Default)]
pub struct SendInputInjector;

impl SendInputInjector {
    pub fn new() -> Self {
        Self
    }
}

fn send(input: INPUT) {
    unsafe {
        SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
    }
}

fn mouse(dx: i32, dy: i32, data: i32, flags: MOUSE_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: data as u32,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn keyboard(vk: VIRTUAL_KEY, down: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if down { KEYBD_EVENT_FLAGS(0) } else { KEYEVENTF_KEYUP },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

impl Injector for SendInputInjector {
    fn move_relative(&mut self, dx: i32, dy: i32) {
        if dx != 0 || dy != 0 {
            send(mouse(dx, dy, 0, MOUSEEVENTF_MOVE));
        }
    }

    fn button(&mut self, button: MouseButton, down: bool) {
        let flags = match (button, down) {
            (MouseButton::Left, true) => MOUSEEVENTF_LEFTDOWN,
            (MouseButton::Left, false) => MOUSEEVENTF_LEFTUP,
            (MouseButton::Right, true) => MOUSEEVENTF_RIGHTDOWN,
            (MouseButton::Right, false) => MOUSEEVENTF_RIGHTUP,
        };
        send(mouse(0, 0, 0, flags));
    }

    fn wheel(&mut self, vertical: i32, horizontal: i32) {
        if vertical != 0 {
            send(mouse(0, 0, vertical, MOUSEEVENTF_WHEEL));
        }
        if horizontal != 0 {
            send(mouse(0, 0, horizontal, MOUSEEVENTF_HWHEEL));
        }
    }

    fn key(&mut self, key: Key, down: bool) {
        let vk = match key {
            Key::Alt => VK_MENU,
            Key::Tab => VK_TAB,
            Key::Shift => VK_LSHIFT,
        };
        send(keyboard(vk, down));
    }
}
