use crate::audio::{AudioCommand, Sfx};
use crate::common::WIDTH;
use crate::dispatch::{DiePhase, GameOverPhase, GamePhase, Pending, Screen};
use crate::game::{Game, LIFE_SPRITE_WIDTH, LIVES};

const DIE_TICKS: u8 = 15; // 15..=0 so 16 fade states (for Shay to play on?)

/// Blank sprite is used to erase the walking Willy for the life just lost.
static BLANK_SPRITE: [u16; 16] = [0; 16];

impl Game {
    /// Draw the death fade at the intensity represented by `die_level`.
    pub(crate) fn die_drawer(&mut self) {
        self.video
            .pixel_ink_fill(0, 128 * WIDTH, self.die_level >> 1);
    }

    /// Advance the fade, then either enter game over or prepare the next life.
    pub(crate) fn die_ticker(&mut self) {
        if self.die_level > 0 {
            self.die_level -= 1;
            return;
        }

        // This -1 sentinel is driving me nuts but I don't know if it's worth changing
        if self.lives < 0 {
            self.dispatch
                .queue_pending(Pending::Enter(Screen::GameOver(GameOverPhase::Init)));
            return;
        }

        // `life` is the 0-based index of the sprite for the life we just lost and
        // have to clear using our `BLANK_SPRITE`
        let life = usize::try_from(self.lives).expect("lives is non-negative here");
        let pos = i32::try_from(LIVES + life * LIFE_SPRITE_WIDTH)
            .expect("life sprite position fits in i32");
        self.video.draw_sprite(pos, &BLANK_SPRITE, 0x0, 0x0);

        self.miner_fx.restore(&mut self.miner);
        self.send_audio(AudioCommand::ReduceMusicSpeed);
        self.dispatch
            .queue_pending(Pending::Enter(Screen::Game(GamePhase::Init)));
    }

    /// Consume a life and start the death fade.
    pub(crate) fn die_init(&mut self) {
        self.lives -= 1;
        self.die_level = DIE_TICKS;
        self.video.set_border(0x0);
        self.video.pixel_paper_fill(0, 128 * WIDTH, 0x0);
        let pan = self.miner.x;
        self.send_audio(AudioCommand::Sfx(Sfx::Die, pan));
        self.dispatch.set_screen(Screen::Die(DiePhase::Anim));
    }
}
