use crate::audio::{MusicScore, audio_music, audio_music_playing};
use crate::common::{HEIGHT, WIDTH};
use crate::dispatch::{LoaderPhase, Pending, Screen, TitlePhase};
use crate::game::{GAME_STATE, Game};
use crate::game_main::system_border;
use crate::video::{video_pixel_paper_fill, video_text_width, video_write, video_write_large};

use std::cell::RefCell;
use std::sync::atomic::Ordering::Relaxed;

// File-local loader state in one struct (private; thread-local).
struct LoaderFx {
    ticks: u32,
    // \x01\x07 = set paper 7, \x02\x02 = set ink 2 (colors flip with videoFlash)
    text: [u8; 25],
}

thread_local! {
    static LOADER_FX: RefCell<LoaderFx> = const {
        RefCell::new(LoaderFx {
            ticks: 0,
            text: *b"\x01\x07\x02\x02JetSet Willy Loading\0",
        })
    };
}

// Offsets of the paper/ink control-pair arguments inside LoaderFx::text.
const PAPER_ARG_SLOT: usize = 1;
const INK_ARG_SLOT: usize = 3;

pub(crate) fn do_loader_responder(game: &mut Game) {
    game.dispatch
        .queue_pending(Pending::Enter(Screen::Title(TitlePhase::Init)))
}

pub(crate) fn do_loader_ticker(game: &mut Game) {
    // Matches C's post-increment: transition when value was 256
    let ticks = LOADER_FX.with(|fx| {
        let mut fx = fx.borrow_mut();
        if GAME_STATE.flash.load(Relaxed) {
            fx.text[PAPER_ARG_SLOT] = 7;
            fx.text[INK_ARG_SLOT] = 2;
        } else {
            fx.text[PAPER_ARG_SLOT] = 2;
            fx.text[INK_ARG_SLOT] = 7;
        }
        let ticks = fx.ticks;
        fx.ticks += 1;
        ticks
    });
    if ticks == 256 {
        game.dispatch.queue_pending(Pending::Enter(Screen::Codes));
    }
}

pub(crate) fn do_loader_drawer3() {
    LOADER_FX.with(|fx| video_write_large(6 * 8, 11 * 8, &fx.borrow().text[..]));
}

pub(crate) fn do_loader_drawer2(game: &mut Game) {
    if audio_music_playing() {
        return;
    }

    // First row of loading bar: set paper color then draw 22 block chars
    video_write(
            80 * WIDTH + 5 * 8,
            c"\x01\x06\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14".to_bytes_with_nul(),
        );
    // Three more identical rows
    for row in [88i32, 96, 104] {
        video_write(
                row * WIDTH + 5 * 8,
                c"\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14".to_bytes_with_nul(),
            );
    }

    do_loader_drawer3();

    game.dispatch.set_screen(Screen::Loader(LoaderPhase::Ready));
}

pub(crate) fn do_loader_drawer1(game: &mut Game) {
    system_border(0x1);
    video_pixel_paper_fill(0, WIDTH * HEIGHT, 0x1);

    // "fawtytoo" (paper=1, ink=7)
    video_write(
        23 * 8 * WIDTH,
        c"\x01\x01\x02\x07fawtytoo".to_bytes_with_nul(),
    );

    // BUILD string right-aligned on the same row
    // \x02\x00 = set ink to 0 (black); the embedded null is the ink arg, not a terminator
    let version = crate::game_main::build_version();
    let build = format!("{version}\0").into_bytes();
    let build_with_ink = format!("\x02\x00{version}\0").into_bytes();
    video_write(
        23 * 8 * WIDTH + WIDTH - video_text_width(&build[..]),
        &build_with_ink[..],
    );

    audio_music(MusicScore::Loader, true);
    game.dispatch.set_screen(Screen::Loader(LoaderPhase::Bar));
}
