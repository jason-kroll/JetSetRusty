// Screen dimensions, i32 as per original C
pub(crate) const WIDTH: i32 = 256;
pub(crate) const HEIGHT: i32 = 192;

// Key codes enum. The discriminants mirror the C original's KEY enum
// (reference/c-original/src/common.h) wherever the game can observe them,
// because the SDL poll tables in game_main.rs are indexed by these values:
// 0..5 the game keys, 6..15 the digits 1..9,0, 16..35 the letters a..t.
// C's KEY_U, KEY_V, KEY_X, KEY_Z (36, 37, 39, 41) and KEY_QUIT (45) are
// unused in the original (its key mapping never produces them and nothing
// polls them), so the port has no variant for them; the letters that are
// real inputs (a..t in the poll table, plus W and Y for the writetyper
// code word) keep their C values, so Escape is pinned at C's KEY_ESCAPE
// value and Else/None sit at 45/46.
// The mapping is pinned by the discriminants_match_the_c_original test.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Key {
    Left,
    Right,
    Jump,
    Enter,
    LShift,
    RShift,
    K1,
    K2,
    K3,
    K4,
    K5,
    K6,
    K7,
    K8,
    K9,
    K0,
    A,
    B,
    C,
    D,
    E,
    F,
    G,
    H,
    I,
    J,
    K,
    L,
    M,
    N,
    O,
    P,
    Q,
    R,
    S,
    T,
    // Only the writetyper letters W and Y ever arrive as input, so the
    // unused C constants KEY_U/V/X/Z (36, 37, 39, 41) are not ported as
    // variants; W and Y keep their C values, and Escape is pinned at C's
    // KEY_ESCAPE (42).
    W = 38,
    Y = 40,
    Escape = 42,
    Pause,
    Mute,
    Else,
    None,
}

impl Key {
    /// The C KEY_* numeric value, for GAME_STATE.input's AtomicU8.
    pub(crate) fn to_u8(self) -> u8 {
        self as u8
    }

    /// Inverse of `to_u8`. GAME_STATE.input is written only via
    /// `GameState::set_input` with a real Key, so a foreign byte means the
    /// setter was bypassed; fail loudly like GameMode::from_u8.
    pub(crate) fn from_u8(v: u8) -> Key {
        const KEYS_0_TO_35: [Key; 36] = [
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
        match v {
            0..=35 => KEYS_0_TO_35[usize::from(v)],
            38 => Key::W,
            40 => Key::Y,
            42 => Key::Escape,
            43 => Key::Pause,
            44 => Key::Mute,
            45 => Key::Else,
            46 => Key::None,
            // 36/37/39/41 are C's KEY_U/V/X/Z: never produced by the C
            // original's key mapping, so the port has no variant for them.
            _ => unreachable!("GAME_STATE.input stores Key discriminants only"),
        }
    }

    /// The lowercase ASCII byte this letter key names, or `None` for every
    /// non-letter key. Cheat code-word matching goes through this.
    pub(crate) fn letter(self) -> Option<u8> {
        let offset = self as i32 - Key::A as i32;
        (0..=25)
            .contains(&offset)
            .then(|| b'a' + u8::try_from(offset).expect("letter offset 0..=25"))
    }

    /// The letter key naming this lowercase ASCII byte — the inverse of
    /// `letter()` over the letters that exist (the level-select a..t plus
    /// the code-word w and y). Panics for other bytes: map_keycode only
    /// ever produces the seven code-word letters, so this constructor
    /// exists for tests (C's cheat.c spelled inputs as KEY_A + offset).
    #[cfg(test)]
    pub(crate) fn from_letter(c: u8) -> Key {
        assert!(c.is_ascii_lowercase(), "{c} is not a letter key");
        const LEVEL_LETTERS: [Key; 20] = [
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
        match c {
            b'a'..=b't' => LEVEL_LETTERS[usize::from(c - b'a')],
            b'w' => Key::W,
            b'y' => Key::Y,
            _ => panic!("no Key variant names {}", c as char),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Key;

    // The SDL poll tables in game_main.rs are indexed by Key value, so the
    // numbering must stay pinned to the C original's KEY enum (the enum's
    // doc comment explains why). Drift here would desync letters' slot in
    // the tables — the exact fragility this numbering removed.
    #[test]
    fn discriminants_match_the_c_original() {
        assert_eq!(Key::Left as i32, 0);
        assert_eq!(Key::RShift as i32, 5);
        assert_eq!(Key::K1 as i32, 6);
        assert_eq!(Key::K0 as i32, 15);
        assert_eq!(Key::A as i32, 16);
        assert_eq!(Key::T as i32, 35); // last letter with a poll-table slot
        assert_eq!(Key::W as i32, 38); // C: KEY_W (writetyper)
        assert_eq!(Key::Y as i32, 40); // C: KEY_Y (writetyper)
        // C's KEY_U/V/X/Z (36, 37, 39, 41) are unused in the original, so
        // the port has no variants for them; Escape is pinned at C's
        // KEY_ESCAPE value instead of sitting at 36.
        assert_eq!(Key::Escape as i32, 42);
        // C's KEY_QUIT (45) is likewise unused, so None sits at 46.
        assert_eq!(Key::None as i32, 46);
    }

    #[test]
    fn key_u8_round_trips_every_variant() {
        const ALL: [Key; 43] = [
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
            Key::W,
            Key::Y,
            Key::Escape,
            Key::Pause,
            Key::Mute,
            Key::Else,
            Key::None,
        ];
        for k in ALL {
            assert_eq!(Key::from_u8(k.to_u8()), k);
        }
    }

    #[test]
    fn letter_keys_round_trip_and_others_name_no_letter() {
        // The port has Key variants for a..t plus the code-word w and y —
        // u, v, x, z never arise as input (see the Key enum comment).
        for &c in b"abcdefghijklmnopqrstwy" {
            assert_eq!(Key::from_letter(c).letter(), Some(c));
        }
        const OTHERS: [Key; 21] = [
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
            Key::Escape,
            Key::Pause,
            Key::Mute,
            Key::Else,
            Key::None,
        ];
        for k in OTHERS {
            assert_eq!(k.letter(), None);
        }
    }
}
