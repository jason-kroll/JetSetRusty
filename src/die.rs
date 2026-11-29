use crate::audio::{AudioCommand, Sfx};
use crate::common::WIDTH;
use crate::dispatch::{DiePhase, GameOverPhase, GamePhase, Pending, Screen};
use crate::game::{Game, LIVES};

static DIE_BLANK: [u16; 16] = [0; 16];

impl Game {
    pub(crate) fn die_drawer(&mut self) {
        self.video
            .pixel_ink_fill(0, 128 * WIDTH, self.die_level >> 1);
    }

    pub(crate) fn die_ticker(&mut self) {
        // Upstream 7c1aed3: check before decrementing so dieLevel never falls
        // below zero (the old post-decrement left it at -1 on the final frame).
        let level = self.die_level;
        if level > 0 {
            self.die_level = level - 1;
            return;
        }

        // We decremented first thing in die_init, so we need this -1 sentinel
        if self.lives < 0 {
            self.dispatch
                .queue_pending(Pending::Enter(Screen::GameOver(GameOverPhase::Init)));
            return;
        }

        let lives = usize::try_from(self.lives).expect("lives should be non-negative here");
        let pos = LIVES + lives * 16;
        self.video.draw_sprite(
            i32::try_from(pos).expect("lives row position should fit i32, geez"),
            &DIE_BLANK,
            0x0,
            0x0,
        );
        self.miner_fx.restore(&mut self.miner);
        self.send_audio(AudioCommand::ReduceMusicSpeed);
        self.dispatch
            .queue_pending(Pending::Enter(Screen::Game(GamePhase::Init)));
    }

    pub(crate) fn die_init(&mut self) {
        self.lives -= 1;
        self.die_level = 15;
        self.video.set_border(0x0);
        self.video.pixel_paper_fill(0, 128 * WIDTH, 0x0);
        let pan = self.miner.x;
        self.send_audio(AudioCommand::Sfx(Sfx::Die, pan));
        self.dispatch.set_screen(Screen::Die(DiePhase::Anim));
    }
}
