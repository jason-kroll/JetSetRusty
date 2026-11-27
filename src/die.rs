use crate::audio::{Sfx, audio_reduce_music_speed, audio_sfx};
use crate::common::WIDTH;
use crate::dispatch::{DiePhase, GameOverPhase, GamePhase, Pending, Screen};
use crate::game::{Game, LIVES};
use crate::game_main::system_border;
use crate::video::{video_draw_sprite, video_pixel_ink_fill, video_pixel_paper_fill};

use crate::miner::miner_restore;

static DIE_BLANK: [u16; 16] = [0; 16];

pub(crate) fn die_drawer(game: &Game) {
    video_pixel_ink_fill(
        0,
        128 * WIDTH,
        u8::try_from(game.die_level >> 1).expect("die level 0..=15"),
    );
}

pub(crate) fn die_ticker(game: &mut Game) {
    // Upstream 7c1aed3: check before decrementing so dieLevel never falls
    // below zero (the old post-decrement left it at -1 on the final frame).
    let level = game.die_level;
    if level > 0 {
        game.die_level = level - 1;
        return;
    }

    if game.lives < 0 {
        game.dispatch
            .queue_pending(Pending::Enter(Screen::GameOver(GameOverPhase::Init)));
        return;
    }

    video_draw_sprite(
        i32::try_from(LIVES).expect("LIVES fits i32") + game.lives * 16,
        &DIE_BLANK,
        0x0,
        0x0,
    );
    miner_restore(game);
    audio_reduce_music_speed();
    game.dispatch
        .queue_pending(Pending::Enter(Screen::Game(GamePhase::Init)));
}

pub(crate) fn die_init(game: &mut Game) {
    game.lives -= 1;
    game.die_level = 15;
    system_border(0x0);
    video_pixel_paper_fill(0, 128 * WIDTH, 0x0);
    let pan = game.miner.x;
    audio_sfx(Sfx::Die, pan);
    game.dispatch.set_screen(Screen::Die(DiePhase::Anim));
}
