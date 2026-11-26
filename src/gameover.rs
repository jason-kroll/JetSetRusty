use crate::audio::{Sfx, audio_play, audio_sfx};
use crate::common::WIDTH;
use crate::dispatch::{GameOverPhase, Pending, Screen, TitlePhase};
use crate::game::Game;
use crate::game_main::system_border;
use crate::miner::miner_draw_sprite;
use crate::video::{
    video_draw_sprite, video_pixel_fill, video_pixel_paper_fill, video_write_large,
};
use std::cell::RefCell;

static PLINTH_SPRITE: [u16; 16] = [
    14316, 30702, 0, 28662, 61431, 61431, 54619, 56251, 54619, 57339, 60791, 61175, 28022, 0,
    30702, 14316,
];

static BOOT_SPRITE: [u16; 16] = [
    4224, 4224, 4224, 4224, 4224, 4224, 4224, 8320, 8320, 18498, 34869, 33801, 32769, 32770, 17293,
    15478,
];

// File-local game-over state in one struct (private; thread-local).
struct GameOverFx {
    boot_ticks: i32,
    text_game: [u8; 18],
    text_over: [u8; 18],
}

thread_local! {
    static GAMEOVER_FX: RefCell<GameOverFx> = const {
        RefCell::new(GameOverFx {
            boot_ticks: 0,
            text_game: [
                0x1, 0x0, 0x2, 0x0, b'G', b' ', 0x2, 0x0, b'a', b' ', 0x2, 0x0,
                b'm', b' ', 0x2, 0x0, b'e', 0,
            ],
            text_over: [
                0x1, 0x0, 0x2, 0x0, b'O', b' ', 0x2, 0x0, b'v', b' ', 0x2, 0x0,
                b'e', b' ', 0x2, 0x0, b'r', 0,
            ],
        })
    };
}

pub(crate) fn gameover_drawer() {
    let ticks = GAMEOVER_FX.with(|fx| fx.borrow().boot_ticks);
    if ticks <= 96 {
        video_draw_sprite((ticks & 126) * WIDTH + 15 * 8, &BOOT_SPRITE, 0x0, 0x7);
        video_pixel_paper_fill(
            0,
            128 * WIDTH,
            u8::try_from((ticks & 12) >> 2).expect("masked to 2 bits"),
        );
    }

    if ticks < 96 {
        return;
    }

    GAMEOVER_FX.with(|fx| {
        let fx = fx.borrow();
        video_write_large(7 * 8, 6 * 8, &fx.text_game[..]);
        video_write_large(18 * 8, 6 * 8, &fx.text_over[..]);
    });
}

// Each letter is preceded by a 0x02 ink-control byte, so letter i's colour
// argument sits at INK_ARG_BASE + INK_ARG_STRIDE * i; letter i gets
// (base + i) & 7, and base advances every 4 ticks (bootTicks >> 2) — C
// writes GAME's four slots first, then OVER's.
const INK_ARG_BASE: usize = 3;
const INK_ARG_STRIDE: usize = 4;

fn scroll_text_inks(text: &mut [u8; 18], base: i32) -> i32 {
    let mut next = base;
    for i in 0..4 {
        let slot = INK_ARG_BASE + INK_ARG_STRIDE * i;
        let colour = u8::try_from(next & 0x7).expect("3-bit mask");
        text[slot] = colour;
        next += 1;
    }
    next
}

pub(crate) fn gameover_ticker(game: &mut Game) {
    let reinit = GAMEOVER_FX.with(|fx| {
        let mut fx = fx.borrow_mut();
        let ticks = fx.boot_ticks;
        let c = scroll_text_inks(&mut fx.text_game, ticks >> 2);
        scroll_text_inks(&mut fx.text_over, c);
        fx.boot_ticks += 1;
        fx.boot_ticks >= 256
    });

    if reinit {
        game.dispatch
            .queue_pending(Pending::Enter(Screen::Title(TitlePhase::Init)));
    }
}

pub(crate) fn gameover_init(game: &mut Game) {
    system_border(0x0);
    video_pixel_fill(0, 128 * WIDTH);
    // Upstream 783d7c1: draw Willy via Miner_DrawSprite with index 2.
    miner_draw_sprite(96 * WIDTH + 15 * 8, 0x0, 0x7, 2);
    video_draw_sprite(112 * WIDTH + 15 * 8, &PLINTH_SPRITE, 0x0, 0x2);
    GAMEOVER_FX.with(|fx| fx.borrow_mut().boot_ticks = 0);

    audio_play(false);
    // Gameover is hard-panned stereo and ignores the pan argument.
    audio_sfx(Sfx::Gameover, 0);

    game.dispatch
        .set_screen(Screen::GameOver(GameOverPhase::Run));
}
