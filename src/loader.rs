use crate::audio::{MusicScore, audio_music, audio_music_playing};
use crate::common::{HEIGHT, WIDTH};
use crate::dispatch::{LoaderPhase, Pending, Screen, TitlePhase};
use crate::game::Game;
use crate::video::video_text_width;

// File-local loader state in one struct (private fields; held by Game
// since OWNED-GAME-STATE Phase 7b).
pub(crate) struct LoaderFx {
    ticks: u32,
    // \x01\x07 = set paper 7, \x02\x02 = set ink 2 (colors flip with videoFlash)
    text: [u8; 25],
}

impl LoaderFx {
    pub(crate) const fn new() -> Self {
        Self {
            ticks: 0,
            text: *b"\x01\x07\x02\x02JetSet Willy Loading\0",
        }
    }
}

// Offsets of the paper/ink control-pair arguments inside LoaderFx::text.
const PAPER_ARG_SLOT: usize = 1;
const INK_ARG_SLOT: usize = 3;

impl Game {
    pub(crate) fn do_loader_responder(&mut self) {
        self.dispatch
            .queue_pending(Pending::Enter(Screen::Title(TitlePhase::Init)))
    }

    pub(crate) fn do_loader_ticker(&mut self) {
        // Matches C's post-increment: transition when value was 256
        let ticks = {
            let fx = &mut self.loader_fx;
            if self.flash {
                fx.text[PAPER_ARG_SLOT] = 7;
                fx.text[INK_ARG_SLOT] = 2;
            } else {
                fx.text[PAPER_ARG_SLOT] = 2;
                fx.text[INK_ARG_SLOT] = 7;
            }
            let ticks = fx.ticks;
            fx.ticks += 1;
            ticks
        };
        if ticks == 256 {
            self.dispatch.queue_pending(Pending::Enter(Screen::Codes));
        }
    }

    pub(crate) fn do_loader_drawer3(&mut self) {
        self.video
            .write_large(6 * 8, 11 * 8, &self.loader_fx.text[..]);
    }

    pub(crate) fn do_loader_drawer2(&mut self) {
        if audio_music_playing() {
            return;
        }

        // First row of loading bar: set paper color then draw 22 block chars
        self.video.write(
            80 * WIDTH + 5 * 8,
            c"\x01\x06\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14".to_bytes_with_nul(),
        );
        // Three more identical rows
        for row in [88i32, 96, 104] {
            self.video.write(
                row * WIDTH + 5 * 8,
                c"\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14\x14".to_bytes_with_nul(),
            );
        }

        self.do_loader_drawer3();

        self.dispatch.set_screen(Screen::Loader(LoaderPhase::Ready));
    }

    pub(crate) fn do_loader_drawer1(&mut self) {
        self.video.set_border(0x1);
        self.video.pixel_paper_fill(0, WIDTH * HEIGHT, 0x1);

        // "fawtytoo" (paper=1, ink=7)
        self.video.write(
            23 * 8 * WIDTH,
            c"\x01\x01\x02\x07fawtytoo".to_bytes_with_nul(),
        );

        // BUILD string right-aligned on the same row
        // \x02\x00 = set ink to 0 (black); the embedded null is the ink arg, not a terminator
        let version = crate::game_main::build_version();
        let build = format!("{version}\0").into_bytes();
        let build_with_ink = format!("\x02\x00{version}\0").into_bytes();
        self.video.write(
            23 * 8 * WIDTH + WIDTH - video_text_width(&build[..]),
            &build_with_ink[..],
        );

        audio_music(MusicScore::Loader, true);
        self.dispatch.set_screen(Screen::Loader(LoaderPhase::Bar));
    }
}
