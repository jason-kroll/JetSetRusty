// jetset willy

use crate::common::Key::{Enter, Escape, K1, K2, K3, K4};
use crate::common::{HEIGHT, Key, WIDTH};
use crate::dispatch::{Dispatch, Pending, Screen, TitlePhase};
use crate::game::Game;
use crate::rng::GlibcRand;

use crate::video::Video;

impl Game {
    pub(crate) fn do_codes_responder(&mut self, key: Key) {
        self.codes.do_codes_responder(
            key,
            &mut self.dispatch,
            &mut self.rng,
            &mut self.video,
            &mut self.quit_requested,
        );
    }

    pub(crate) fn do_codes_ticker(&mut self) {
        self.codes.do_codes_ticker(self.flash);
    }

    pub(crate) fn do_codes_drawer(&mut self) {
        self.codes.do_codes_drawer(&mut self.video);
    }

    /// The codes screen's enter work, run when Pending::Enter(Screen::Codes) is
    /// consumed; the screen itself is installed by the dispatcher.
    pub(crate) fn codes_enter(&mut self) {
        self.codes.codes_enter(&mut self.rng, &mut self.video);
    }
}

pub(crate) struct CodesState {
    pub(crate) attempt: Attempt,
    pub(crate) needed: i32,
    pub(crate) pos: u8,
    pub(crate) pos_last: u8,
    pub(crate) code: [u8; 4],
    pub(crate) key: CodesKey,
    pub(crate) cell: [u8; 7],
}

/// C's `codesAttempt` int: which try at the copy-protection card this is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Attempt {
    First,
    Second,
}

/// C's `codesKey` int had three states, not two: 0 = idle, -1 = the
/// one-shot cursor redraw `get_code` queues, 1..=4 = a pressed colour key
/// awaiting the ticker. A plain `Option` cannot carry the middle state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CodesKey {
    Idle,
    InitialRedraw,
    Digit(u8),
}

impl CodesState {
    pub(crate) const fn new() -> Self {
        Self {
            attempt: Attempt::First,
            needed: 0,
            pos: 0,
            pos_last: 0,
            code: [0; 4],
            key: CodesKey::Idle,
            cell: [0x01, 0x00, 0x02, 0x07, 0x14, 0x14, 0x00],
        }
    }

    fn code_val(&self, p: usize, s: i32) -> i32 {
        (i32::from(self.code[p]) - 1) << s
    }

    fn get_code(&mut self, rng: &mut GlibcRand, video: &mut Video) {
        let mut location: [u8; 5] = [0x02, 0x07, b' ', b' ', 0x00];

        self.needed = rng.rand() % 180;

        location[2] = u8::try_from(self.needed % 18).expect("needed < 180 so %18 < 18") + b'A';
        location[3] = u8::try_from(self.needed / 18).expect("needed < 180 so /18 < 10") + b'0';

        video.write_large(29 * 8, 8 * 8, &location[..]);

        self.needed = CODES_DIGIT[usize::try_from(self.needed).expect("needed 0..179")];

        self.code = [0; 4];
        self.key = CodesKey::InitialRedraw;
        self.pos = 0;
        self.pos_last = 0;

        self.cell[CELL_PAPER_CTRL] = 0x01;
        self.cell[CELL_INK_CTRL] = 0x02;

        draw_cursor(video, &self.code, &mut self.cell, 1);
        draw_cursor(video, &self.code, &mut self.cell, 2);
        draw_cursor(video, &self.code, &mut self.cell, 3);
    }

    fn do_codes_drawer(&mut self, video: &mut Video) {
        self.cell[CELL_INK_ARG] = 0x07;
        draw_cursor(video, &self.code, &mut self.cell, self.pos);

        if self.key == CodesKey::Idle {
            return;
        }

        self.cell[CELL_INK_ARG] = self.code[usize::from(self.pos_last)];
        draw_cursor(video, &self.code, &mut self.cell, self.pos_last);

        self.key = CodesKey::Idle;
    }

    fn do_codes_ticker(&mut self, flash: bool) {
        if flash {
            self.cell[CELL_PAPER_CTRL] = 0x02;
            self.cell[CELL_INK_CTRL] = 0x01;
        } else {
            self.cell[CELL_PAPER_CTRL] = 0x01;
            self.cell[CELL_INK_CTRL] = 0x02;
        }

        let digit = match self.key {
            CodesKey::Digit(digit) => digit,
            CodesKey::Idle | CodesKey::InitialRedraw => return,
        };

        self.pos_last = self.pos;
        self.code[usize::from(self.pos)] = digit;
        self.pos = (self.pos + 1) & 3;
    }

    // b"" byte-string literals carry the interior nul bytes these control strings need
    fn do_codes_responder(
        &mut self,
        key: Key,
        dispatch: &mut Dispatch,
        rng: &mut GlibcRand,
        video: &mut Video,
        quit_requested: &mut bool,
    ) {
        match key {
            K1 => self.key = CodesKey::Digit(1), // blue
            K2 => self.key = CodesKey::Digit(2), // red
            K3 => self.key = CodesKey::Digit(3), // magenta
            K4 => self.key = CodesKey::Digit(4), // green

            Enter => {
                if self.code[3] == 0 {
                    return;
                }

                let entered = self.code_val(0, 6)
                    | self.code_val(1, 4)
                    | self.code_val(2, 2)
                    | self.code_val(3, 0);

                if entered == self.needed {
                    dispatch.queue_pending(Pending::Enter(Screen::Title(TitlePhase::Init)));
                    return;
                }

                if self.attempt == Attempt::Second {
                    *quit_requested = true;
                    return;
                }

                video.write_large(
                    0,
                    8 * 8,
                    b"\x01\x00\x02\x05Sorry, try code at location     \x00",
                );
                self.attempt = Attempt::Second;
                self.get_code(rng, video);
            }

            Escape => *quit_requested = true,

            _ => {}
        }
    }

    // b"" byte-string literals carry the interior nul bytes these control strings need
    fn codes_enter(&mut self, rng: &mut GlibcRand, video: &mut Video) {
        video.set_border(0);
        video.pixel_fill(0, WIDTH * HEIGHT);
        video.write_large(
            0,
            8 * 8,
            b"\x01\x00\x02\x05Enter Code at grid location     \x00",
        );
        video.write(88 * WIDTH + 3 * 8 - 1, c"\x02\x07\x15".to_bytes_with_nul());
        video.draw_robot(88 * WIDTH + 2 * 8, &CODES_SPRITE[0], 1);
        video.write(88 * WIDTH + 6 * 8 - 1, c"\x15".to_bytes_with_nul());
        video.draw_robot(88 * WIDTH + 5 * 8, &CODES_SPRITE[1], 2);
        video.write(88 * WIDTH + 9 * 8 - 1, c"\x15".to_bytes_with_nul());
        video.draw_robot(88 * WIDTH + 8 * 8, &CODES_SPRITE[2], 3);
        video.write(88 * WIDTH + 12 * 8 - 1, c"\x15".to_bytes_with_nul());
        video.draw_robot(88 * WIDTH + 11 * 8, &CODES_SPRITE[3], 4);

        self.get_code(rng, video);
    }
}

// These are chars but original code is ints
// static not const for large arrays in case of multiple inlining
#[rustfmt::skip]
static CODES_DIGIT: [i32; 180] = [
    43, 76, 15, 123, 206, 101, 35, 212, 99, 39, 8, 55, 204, 37, 1, 32, 2, 81,
    44, 202, 222, 181, 47, 83, 74, 179, 90, 45, 154, 27, 165, 71, 44, 238, 124, 65,
    228, 159, 217, 233, 237, 71, 102, 67, 46, 4, 238, 89, 30, 113, 29, 93, 30, 117,
    88, 217, 120, 36, 250, 185, 243, 93, 66, 98, 99, 100, 101, 102, 190, 232, 130, 9,
    77, 104, 132, 40, 140, 138, 24, 13, 109, 20, 87, 114, 33, 113, 129, 23, 15, 35,
    164, 121, 153, 228, 189, 93, 141, 153, 100, 129, 138, 40, 8, 128, 121, 115, 106, 64,
    148, 132, 59, 190, 142, 92, 85, 155, 133, 96, 69, 163, 99, 163, 94, 187, 103, 165,
    132, 76, 218, 159, 68, 26, 157, 112, 2, 60, 82, 211, 168, 173, 112, 205, 192, 112,
    208, 114, 180, 117, 212, 86, 89, 202, 178, 102, 209, 190, 26, 155, 202, 107, 24, 190,
    160, 109, 112, 29, 195, 210, 141, 118, 62, 180, 141, 213, 181, 134, 138, 115, 208, 118
];

/// The copy-protection card sprites, verbatim from the C original
/// (`codesSprite`, reference/c-original/src/codes.c:38-44): u16 rows passed
/// straight to Video_DrawRobot, which draws all 16 words as 16 consecutive
/// raster rows (video.c:397-418). The port drew every other raster line
/// from the original transcription (the table was retyped to int[16] and
/// misread as interleaved low/high halves); corrected here to match C.
#[rustfmt::skip]
const CODES_SPRITE: [[u16; 16]; 4] = [
    [32766, 49923, 49149, 49149, 65533, 65533, 65533, 63997, 61951, 63999, 63999, 63999, 63997, 63997, 65531, 32766],
    [32766, 50947, 49149, 49149, 65533, 65533, 65533, 61951, 60671, 64767, 63999, 62463, 59391, 57597, 65523, 32766],
    [32766, 50691, 49149, 49149, 49149, 65533, 65535, 61951, 60671, 64767, 61951, 64767, 60671, 61949, 65511, 32766],
    [32766, 50691, 49149, 49149, 49149, 49151, 65535, 65023, 63999, 61951, 59903, 57599, 63999, 63997, 65435, 32766],
];

// Wire layout of `cell`, consumed by video_write's control-byte grammar:
// [paper ctrl, paper arg, ink ctrl, ink arg, block glyph, block glyph,
//  terminator]. The paper arg doubles as the entered code digit — the two
// block glyphs of a cursor cell are drawn in that paper colour, which is
// why draw_cursor rewrites it per cell.
const CELL_PAPER_CTRL: usize = 0;
const CELL_PAPER_ARG: usize = 1;
const CELL_INK_CTRL: usize = 2;
const CELL_INK_ARG: usize = 3;

fn draw_cursor(video: &mut Video, code: &[u8; 4], cell: &mut [u8; 7], pos: u8) {
    let pixel = 88 * WIDTH + 16 * 8;
    cell[CELL_PAPER_ARG] = code[usize::from(pos)];
    video.write(pixel + i32::from(pos) * 24, &cell[..]);
    video.write(pixel + 8 * WIDTH + i32::from(pos) * 24, &cell[..]);
}
