// The platform seam: the only thing game code knows about the outside
// world. Each entry point owns a Platform implementation (SdlPlatform in
// game_main.rs, ReplayPlatform in replay.rs) and snapshots one frame's
// input into a FrameInput before Game::frame runs; game code then reads
// held keys and joystick state from that snapshot mid-frame.

use crate::common::Key;
use crate::video::Video;
use sdl3::keyboard::{Keycode, Scancode};
use std::sync::LazyLock;

/// Joystick state for one frame: axis 0 beyond +/-255 is left/right, any
/// button is fire.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Joy {
    pub(crate) left: bool,
    pub(crate) right: bool,
    pub(crate) fire: bool,
}

impl Joy {
    pub(crate) const fn new() -> Self {
        Self {
            left: false,
            right: false,
            fire: false,
        }
    }
}

/// One frame's input, snapshotted by the platform before the frame runs.
pub(crate) struct FrameInput {
    // One-shot inputs (keydowns, joystick button presses) in arrival order,
    // drained in dispatch step 2. Key::None entries are non-input events and
    // are skipped there.
    events: Vec<Key>,
    next_event: usize,
    // Held keys, indexed by Key value 0..=35 (the range the poll tables
    // cover). Queries outside that range read false.
    held: [bool; 36],
    joy: Joy,
}

impl FrameInput {
    pub(crate) fn new(events: Vec<Key>, held: [bool; 36], joy: Joy) -> Self {
        Self {
            events,
            next_event: 0,
            held,
            joy,
        }
    }

    pub(crate) fn empty() -> Self {
        Self::new(Vec::new(), [false; 36], Joy::default())
    }

    pub(crate) fn next_event(&mut self) -> Option<Key> {
        let key = self.events.get(self.next_event).copied();
        if key.is_some() {
            self.next_event += 1;
        }
        key
    }

    pub(crate) fn is_held(&self, key: Key) -> bool {
        let slot = key as usize;
        slot < self.held.len() && self.held[slot]
    }

    pub(crate) fn joy_left(&self) -> bool {
        self.joy.left
    }

    pub(crate) fn joy_right(&self) -> bool {
        self.joy.right
    }

    pub(crate) fn joy_fire(&self) -> bool {
        self.joy.fire
    }
}

/// What the two entry points provide: per-frame input, a running flag, and
/// presenting the frame. SdlPlatform (game_main.rs) and ReplayPlatform
/// (replay.rs) implement it.
pub(crate) trait Platform {
    /// Drain all pending input events and snapshot the held keys and
    /// joystick state for this frame.
    fn poll_frame(&mut self) -> FrameInput;
    /// False once a quit was requested (SDL quit event or in-game Escape).
    fn running(&self) -> bool;
    /// Push the frame to the screen; a no-op under replay.
    fn present(&mut self, video: &Video);
}

// SDL3 keycodes are u32 (SDL_Keycode); the game's input mapping works in i32.
pub(crate) fn keycode_i32(k: Keycode) -> i32 {
    // SDL keycodes are < 2^31 (scancode-masked keys are < 0x4000_0200 and
    // unicode keycodes are <= 0x10_FFFF), so the conversion cannot fail.
    i32::try_from(sdl3::sys::keycode::SDL_Keycode::from(k).0).expect("SDL keycode < 2^31")
}

// SDL keycodes indexed by Key value 0..=35 (Key::Left=0 .. Key::T=35, the
// last letter with a poll slot).
pub(crate) static SDL_KEYS: LazyLock<[i32; 36]> = LazyLock::new(|| {
    [
        keycode_i32(Keycode::Left),
        keycode_i32(Keycode::Right),
        keycode_i32(Keycode::Space),
        keycode_i32(Keycode::Return),
        keycode_i32(Keycode::LShift),
        keycode_i32(Keycode::RShift),
        keycode_i32(Keycode::_1),
        keycode_i32(Keycode::_2),
        keycode_i32(Keycode::_3),
        keycode_i32(Keycode::_4),
        keycode_i32(Keycode::_5),
        keycode_i32(Keycode::_6),
        keycode_i32(Keycode::_7),
        keycode_i32(Keycode::_8),
        keycode_i32(Keycode::_9),
        keycode_i32(Keycode::_0),
        keycode_i32(Keycode::A),
        keycode_i32(Keycode::B),
        keycode_i32(Keycode::C),
        keycode_i32(Keycode::D),
        keycode_i32(Keycode::E),
        keycode_i32(Keycode::F),
        keycode_i32(Keycode::G),
        keycode_i32(Keycode::H),
        keycode_i32(Keycode::I),
        keycode_i32(Keycode::J),
        keycode_i32(Keycode::K),
        keycode_i32(Keycode::L),
        keycode_i32(Keycode::M),
        keycode_i32(Keycode::N),
        keycode_i32(Keycode::O),
        keycode_i32(Keycode::P),
        keycode_i32(Keycode::Q),
        keycode_i32(Keycode::R),
        keycode_i32(Keycode::S),
        keycode_i32(Keycode::T),
    ]
});

// Parallel scancode table for the same 36 keys: SDL3's keyboard state is
// scancode-indexed and the crate's keycode->scancode conversion is unsafe, so
// held-key polling uses this table directly instead.
pub(crate) static SDL_SCANCODES: LazyLock<[Scancode; 36]> = LazyLock::new(|| {
    [
        Scancode::Left,
        Scancode::Right,
        Scancode::Space,
        Scancode::Return,
        Scancode::LShift,
        Scancode::RShift,
        Scancode::_1,
        Scancode::_2,
        Scancode::_3,
        Scancode::_4,
        Scancode::_5,
        Scancode::_6,
        Scancode::_7,
        Scancode::_8,
        Scancode::_9,
        Scancode::_0,
        Scancode::A,
        Scancode::B,
        Scancode::C,
        Scancode::D,
        Scancode::E,
        Scancode::F,
        Scancode::G,
        Scancode::H,
        Scancode::I,
        Scancode::J,
        Scancode::K,
        Scancode::L,
        Scancode::M,
        Scancode::N,
        Scancode::O,
        Scancode::P,
        Scancode::Q,
        Scancode::R,
        Scancode::S,
        Scancode::T,
    ]
});

// The Key variants in poll-table order (Key::Left=0 .. Key::T=35), parallel
// to SDL_KEYS; the discriminants are pinned by common.rs's test.
const SLOT_KEYS: [Key; 36] = [
    Key::Left,
    Key::Right,
    Key::Jump,
    Key::Enter,
    Key::LShift,
    Key::RShift,
    Key::K1,
    Key::K2,
    Key::K3,
    Key::K4,
    Key::K5,
    Key::K6,
    Key::K7,
    Key::K8,
    Key::K9,
    Key::K0,
    Key::A,
    Key::B,
    Key::C,
    Key::D,
    Key::E,
    Key::F,
    Key::G,
    Key::H,
    Key::I,
    Key::J,
    Key::K,
    Key::L,
    Key::M,
    Key::N,
    Key::O,
    Key::P,
    Key::Q,
    Key::R,
    Key::S,
    Key::T,
];

/// The Key a held SDL keycode names, via the inverse of SDL_KEYS (injective
/// on 0..=35, so the inverse is well-defined). None for keycodes outside
/// the poll-table range.
pub(crate) fn key_for_sym(sym: i32) -> Option<Key> {
    (0..36)
        .find(|&slot| SDL_KEYS[slot] == sym)
        .map(|slot| SLOT_KEYS[slot])
}

// Map an SDL keycode to the game's one-shot input for a keydown. Shared by
// live play and replay, so scripted presses map exactly like real ones.
// Only Return/Escape/Pause/Tab/Alt, digits 1..4 and the seven code-word
// letters e i p r t w y are inputs; every other key maps to Key::Else
// (held keys are polled via FrameInput::is_held instead).
pub(crate) fn map_keycode(sym: i32) -> Key {
    const DIGITS: [Key; 4] = [Key::K1, Key::K2, Key::K3, Key::K4];
    const LETTER_INPUTS: [(Keycode, Key); 7] = [
        (Keycode::E, Key::E),
        (Keycode::I, Key::I),
        (Keycode::P, Key::P),
        (Keycode::R, Key::R),
        (Keycode::T, Key::T),
        (Keycode::W, Key::W),
        (Keycode::Y, Key::Y),
    ];

    if sym == keycode_i32(Keycode::Return) {
        Key::Enter
    } else if sym == keycode_i32(Keycode::Escape) {
        Key::Escape
    } else if sym == keycode_i32(Keycode::Pause) || sym == keycode_i32(Keycode::Tab) {
        Key::Pause
    } else if sym == keycode_i32(Keycode::LAlt) || sym == keycode_i32(Keycode::RAlt) {
        Key::Mute
    } else if (keycode_i32(Keycode::_1)..=keycode_i32(Keycode::_4)).contains(&sym) {
        DIGITS[usize::try_from(sym - keycode_i32(Keycode::_1)).expect("digit offset 0..=3")]
    } else {
        match LETTER_INPUTS
            .iter()
            .find(|&&(kc, _)| keycode_i32(kc) == sym)
        {
            Some(&(_, key)) => key,
            None => Key::Else,
        }
    }
}

/// A raw joystick event for the pure mapping below.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum JoyEvent {
    ButtonDown,
    ButtonUp,
    Axis0(i16),
}

/// Map a joystick event to (new joy state, one-shot game input). Any button
/// is "fire" (plus a one-shot Key::Else input); axis 0 beyond +/-255 is
/// left/right, inside the deadzone the reading is ignored. Kept pure so it
/// is unit-testable.
pub(crate) fn map_joy_event(state: Joy, ev: JoyEvent) -> (Joy, Key) {
    match ev {
        JoyEvent::ButtonDown => (
            Joy {
                fire: true,
                ..state
            },
            Key::Else,
        ),
        JoyEvent::ButtonUp => (
            Joy {
                fire: false,
                ..state
            },
            Key::None,
        ),
        JoyEvent::Axis0(value) => {
            let (left, right) = if value < -255 {
                (true, false)
            } else if value > 255 {
                (false, true)
            } else {
                (false, false)
            };
            (
                Joy {
                    left,
                    right,
                    ..state
                },
                Key::None,
            )
        }
    }
}
