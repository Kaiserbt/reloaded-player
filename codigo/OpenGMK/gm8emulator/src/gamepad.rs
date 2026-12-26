//! Reloaded Player: XInput gamepad. Its buttons act as keyboard keys.

use std::time::{Duration, Instant};

/// Keys for A, B, X, Y, LB, RB, LT, RT, Back, Start, L3, R3 (0 = none).
pub type Map = [u8; 12];
pub const DEFAULT_MAP: Map = [0x5A, 0x58, 0x56, 0x43, 0x4F, 0x57, 0x21, 0x22, 0x20, 0x0D, 0x47, 0x72];

const BUTTONS: [u16; 12] = [0x1000, 0x2000, 0x4000, 0x8000, 0x100, 0x200, 0, 0, 0x20, 0x10, 0x40, 0x80];
const REPEAT_DELAY: Duration = Duration::from_millis(400);
const REPEAT_EVERY: Duration = Duration::from_millis(40);

pub struct Gamepad {
    pub map: Map,
    pub focused: bool,
    held: Vec<(u8, Instant)>,
    retry: Instant,
}

#[repr(C)]
#[derive(Default)]
struct State {
    packet: u32,
    buttons: u16,
    triggers: [u8; 2],
    lx: i16,
    ly: i16,
    rx: i16,
    ry: i16,
}

#[cfg(windows)]
// in 32 bits the name would be looked up as `_XInputGetState@8`, which the DLL does not have, and nothing would start
#[cfg_attr(target_arch = "x86", link(name = "xinput9_1_0", kind = "raw-dylib", import_name_type = "undecorated"))]
#[cfg_attr(not(target_arch = "x86"), link(name = "xinput9_1_0", kind = "raw-dylib"))]
extern "system" {
    fn XInputGetState(index: u32, state: *mut State) -> u32;
}

impl Gamepad {
    pub fn new(map: Map) -> Self {
        Self { map, focused: true, held: Vec::new(), retry: Instant::now() }
    }

    #[cfg(not(windows))]
    fn read(&mut self) -> Option<State> {
        None
    }

    #[cfg(windows)]
    fn read(&mut self) -> Option<State> {
        // asking for a gamepad that isn't there is slow, so look for a new one only every 2 seconds
        let now = Instant::now();
        if now < self.retry {
            return None
        }
        for i in 0..4 {
            let mut state = State::default();
            if unsafe { XInputGetState(i, &mut state) } == 0 {
                return Some(state)
            }
        }
        self.retry = now + Duration::from_secs(2);
        None
    }

    /// Key changes since the last call: (key, pressed). Held keys repeat like on a keyboard.
    pub fn poll(&mut self) -> Vec<(u8, bool)> {
        let mut want: Vec<u8> = Vec::new();
        if self.focused {
            if let Some(s) = self.read() {
                for (i, (&vk, &mask)) in self.map.iter().zip(&BUTTONS).enumerate() {
                    let on = if mask == 0 { s.triggers[i - 6] > 60 } else { s.buttons & mask != 0 };
                    if on && vk != 0 {
                        want.push(vk);
                    }
                }
                // the stick counts as one direction: the one it leans to the most
                let (x, y) = (i32::from(s.lx), i32::from(s.ly));
                let far = x.abs().max(y.abs()) > 14000;
                let side = x.abs() > y.abs();
                for (mask, vk, stick) in [
                    (1, 0x26, !side && y > 0),
                    (2, 0x28, !side && y < 0),
                    (4, 0x25, side && x < 0),
                    (8, 0x27, side && x > 0),
                ] {
                    if s.buttons & mask != 0 || (far && stick) {
                        want.push(vk);
                    }
                }
            }
        }
        let now = Instant::now();
        let mut changes = Vec::new();
        self.held.retain(|(vk, _)| {
            let keep = want.contains(vk);
            if !keep {
                changes.push((*vk, false));
            }
            keep
        });
        for vk in want {
            match self.held.iter_mut().find(|h| h.0 == vk) {
                Some((_, next)) if now >= *next => {
                    *next = now + REPEAT_EVERY;
                    changes.push((vk, true));
                },
                Some(_) => (),
                None => {
                    self.held.push((vk, now + REPEAT_DELAY));
                    changes.push((vk, true));
                },
            }
        }
        changes
    }
}
