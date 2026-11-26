use crate::audio::{MusicScore, audio_music, audio_music_playing};
use crate::common::{HEIGHT, Key, WIDTH};
use crate::dispatch::{GamePhase, Pending, Screen, TitlePhase};
use crate::game::{GAME_STATE, Game, GameMode, game_draw_status, game_game_reset};
use crate::game_main::{do_quit, system_border, system_is_joy_fire};
use crate::levels::{level_item_count, level_restore_items};
use crate::miner::miner_init;
use crate::robots::robots_draw_cheat;
use crate::video::{
    tile_2_pixel, video_cycle_colours, video_pixel_fill, video_write, video_write_large,
};
use std::cell::RefCell;
use std::sync::atomic::Ordering;

const THEBATHROOM: i32 = 33;

static TITLE_JSW: [i32; 100] = [
    100, 101, 102, 104, 105, 106, 108, 109, 110, 113, 114, 115, 117, 118, 119, 121, 122, 123, 133,
    136, 141, 145, 149, 154, 165, 168, 169, 170, 173, 177, 178, 179, 181, 182, 183, 186, 197, 200,
    205, 211, 213, 218, 228, 229, 232, 233, 234, 237, 241, 242, 243, 245, 246, 247, 250, 326, 330,
    332, 334, 338, 341, 345, 358, 362, 364, 366, 370, 373, 377, 390, 392, 394, 396, 398, 402, 405,
    406, 407, 408, 409, 422, 424, 426, 428, 430, 434, 439, 454, 455, 456, 457, 458, 460, 462, 463,
    464, 466, 467, 468, 471,
];

// File-local title-screen state in one struct (private; thread-local).
struct TitleFx {
    text_jsw: [u8; 6],
    text_pos: i32,
    text_frame: i32,
    colour_cycle: u8,
}

thread_local! {
    static TITLE_FX: RefCell<TitleFx> = const {
        RefCell::new(TitleFx {
            text_jsw: [b'\x01', b'\x02', b'\x02', b'\x0b', b'\x14', 0],
            text_pos: 0,
            text_frame: 0,
            colour_cycle: 0,
        })
    };
}

static TEXT_TICKER: &[u8] = b"      Press ENTER to Start                                JET-SET WILLY by Matthew Smith   1984 SOFTWARE PROJECTS Ltd                                Guide Willy to collect all the items around the house before Midnight so Maria will let you get to your bed                                Press ENTER to Start      \0";

static TEXT_END: usize = TEXT_TICKER.len() - 33;

static COLOUR_CYCLE_ADJ: [u8; 6] = [1, 2, 3, 4, 5, 1];

// Offsets of the paper/ink control-pair arguments inside TitleFx::text_jsw.
const PAPER_ARG_SLOT: usize = 1;
const INK_ARG_SLOT: usize = 3;

pub(crate) fn game_start(game: &mut Game) {
    video_pixel_fill(128 * WIDTH, 64 * WIDTH);

    game_game_reset();
    game_draw_status();

    GAME_STATE.level.store(THEBATHROOM, Ordering::Relaxed);
    let debug_items = crate::game_main::DEBUG_ITEM_COUNT.load(Ordering::Relaxed);
    if debug_items >= 0 {
        GAME_STATE.item_count.store(debug_items, Ordering::Relaxed);
    } else {
        GAME_STATE
            .item_count
            .store(level_item_count(), Ordering::Relaxed);
    }
    level_restore_items();

    miner_init();

    if GAME_STATE.cheat_enabled.load(Ordering::Relaxed) {
        robots_draw_cheat();
    }

    GAME_STATE.set_mode(GameMode::Normal);
    // gamePaused = 0 (both halves of the old combined int, for the same
    // exact reset-state parity as game_game_reset)
    GAME_STATE.paused.store(false, Ordering::Relaxed);
    GAME_STATE.pause_anim.store(0, Ordering::Relaxed);

    game.dispatch.set_screen(Screen::Game(GamePhase::Init));
}

pub(crate) fn do_title_ticker(game: &mut Game) {
    if audio_music_playing() {
        TITLE_FX.with(|fx| {
            let mut fx = fx.borrow_mut();
            if GAME_STATE.flash.load(Ordering::Relaxed) {
                fx.text_jsw[PAPER_ARG_SLOT] = b'\x0b';
                fx.text_jsw[INK_ARG_SLOT] = b'\x02';
            } else {
                fx.text_jsw[PAPER_ARG_SLOT] = b'\x02';
                fx.text_jsw[INK_ARG_SLOT] = b'\x0b';
            }
        });
        return;
    }

    let reinit = TITLE_FX.with(|fx| {
        let mut fx = fx.borrow_mut();
        fx.colour_cycle = COLOUR_CYCLE_ADJ[usize::from(fx.colour_cycle)];
        if fx.text_pos < i32::try_from(TEXT_END).expect("TEXT_END fits i32") {
            if fx.text_frame < 6 {
                fx.text_frame += 2;
            } else {
                fx.text_pos += 1;
                fx.text_frame = 0;
            }
            false
        } else {
            true
        }
    });
    if reinit {
        game.dispatch
            .queue_pending(Pending::Enter(Screen::Title(TitlePhase::Init)));
    }
}

pub(crate) fn do_title_drawer() {
    if audio_music_playing() {
        TITLE_FX.with(|fx| {
            let text_jsw = &fx.borrow().text_jsw;
            for &tile in TITLE_JSW.iter() {
                video_write(tile_2_pixel(tile), &text_jsw[..]);
            }
        });
        return;
    }

    let (colour_cycle, text_frame, text_pos) = TITLE_FX.with(|fx| {
        let fx = fx.borrow();
        (fx.colour_cycle, fx.text_frame, fx.text_pos)
    });
    if colour_cycle == 1 {
        system_border(video_cycle_colours());
    }

    video_write_large(0, 0, c"\x01\x01\x02\x07".to_bytes_with_nul());
    video_write_large(
        -(text_frame & 6),
        19 * 8,
        &TEXT_TICKER[usize::try_from(text_pos).expect("text pos >= 0")..],
    );
}

pub(crate) fn do_title_responder(game: &mut Game, key: Key) {
    // Upstream 69070b9: joystick fire starts the game like Enter.
    if key == Key::Enter || system_is_joy_fire() {
        game.dispatch.queue_pending(Pending::StartGame);
    } else if key == Key::Escape {
        do_quit();
    }
}

// b"" byte-string literals carry the interior nul bytes these control strings need
pub(crate) fn do_title_init(game: &mut Game) {
    system_border(0x0);
    video_pixel_fill(0, WIDTH * HEIGHT);

    video_write(16 * WIDTH + 144, b"\x01\x00\x02\x05\x10\x11\x12\x13\0");
    video_write(
        24 * WIDTH + 128,
        c"\x10\x14\x01\x05\x14\x14\x02\x09\x10\x14".to_bytes_with_nul(),
    );
    video_write(
        32 * WIDTH + 112,
        b"\x01\x00\x02\x05\x10\x11\x01\x05\x14\x14\x02\x09\x10\x11\x01\x09\x14\x14\0",
    );
    video_write(
        40 * WIDTH + 96,
        b"\x01\x00\x02\x05\x10\x14\x01\x05\x14\x14\x02\x09\x10\x14\x01\x09\x14\x14\x14\x14\0",
    );
    video_write(
            48 * WIDTH + 80,
            b"\x01\x00\x02\x05\x10\x11\x01\x05\x14\x14\x02\x09\x10\x11\x01\x09\x14\x14\x02\x01\x10\x14\x14\x14\0",
        );
    video_write(
            56 * WIDTH + 64,
            b"\x01\x00\x02\x05\x14\x14\x01\x05\x14\x14\x02\x09\x10\x14\x01\x09\x14\x14\x02\x00\x10\x14\x01\x01\x14\x14\x01\x09\x14\x14\0",
        );
    video_write(
            64 * WIDTH + 64,
            b"\x01\x05\x02\x01\x12\x13\x14\x14\x01\x09\x02\x05\x12\x13\x02\x00\x10\x11\x01\x00\x14\x14\x01\x01\x14\x14\x01\x09\x14\x14\0",
        );
    video_write(
            72 * WIDTH + 64,
            b"\x01\x01\x14\x14\x01\x05\x02\x01\x12\x13\x14\x14\x01\x00\x02\x05\x12\x13\x14\x14\x01\x01\x14\x14\x01\x09\x14\x14\0",
        );
    video_write(
            80 * WIDTH + 64,
            b"\x01\x01\x02\x00\x12\x13\x14\x14\x01\x05\x02\x01\x14\x13\x14\x14\x01\x00\x02\x05\x12\x13\x01\x01\x14\x14\x01\x09\x14\x14\0",
        );
    video_write(
            88 * WIDTH + 80,
            b"\x01\x01\x02\x00\x14\x13\x14\x14\x01\x05\x02\x01\x14\x13\x14\x14\x01\x01\x14\x14\x01\x09\x14\x14\0",
        );
    video_write(
            96 * WIDTH + 96,
            b"\x01\x01\x02\x00\x14\x13\x14\x14\x01\x05\x02\x01\x12\x13\x01\x01\x14\x14\x01\x09\x14\x14\0",
        );
    video_write(
        104 * WIDTH + 112,
        b"\x01\x01\x02\x00\x14\x13\x14\x14\x14\x14\x01\x09\x14\x14\0",
    );
    video_write(
        112 * WIDTH + 128,
        c"\x01\x01\x14\x13\x14\x14\x01\x09\x14\x14".to_bytes_with_nul(),
    );
    video_write(
        120 * WIDTH + 144,
        c"\x01\x01\x12\x13\x01\x09\x10\x11".to_bytes_with_nul(),
    );

    video_write_large(0, 0, b"\x01\x00\x02\x04\0");
    video_write_large(0, 19 * 8, TEXT_TICKER);

    TITLE_FX.with(|fx| {
        let mut fx = fx.borrow_mut();
        fx.text_pos = 0;
        fx.text_frame = -1;
        fx.colour_cycle = 1;
    });

    audio_music(MusicScore::Title, true);

    game.dispatch.set_screen(Screen::Title(TitlePhase::Scroll));
}
