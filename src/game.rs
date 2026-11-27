use crate::audio::{MusicScore, Sfx, audio_music, audio_music_clock, audio_play, audio_sfx};
use crate::levels::{LevelsFx, level_dir, level_drawer, level_set_border, level_ticker};
use crate::misc::Timer;
use crate::rng::GlibcRand;
use crate::video::Video;

use crate::common::{Key, WIDTH};

use crate::cheat::{CheatHandler, cheat_code_entry, cheat_handler, cheat_level_select};
use crate::codes::CodesState;
use crate::dispatch::{Dispatch, GameOverPhase, GamePhase, Pending, Screen, TitlePhase};
use crate::game_main::TICKRATE;
use crate::gameover::GameOverFx;
use crate::levels::level_init;
use crate::loader::LoaderFx;
use crate::miner::{
    MinerFx, miner_draw_sprite, miner_drawer, miner_inc_seq, miner_save, miner_set_seq,
    miner_ticker,
};
use crate::misc::{timer_set, timer_update};
use crate::robots::RobotsState;
use crate::rope::RopeState;
use crate::title::TitleFx;

// Public constants (from state.h)
pub(crate) const LIVES: usize = (18 * 8 + 4) * WIDTH as usize + 4;
pub(crate) const STATUS: usize = 21 * 8 + 4;

// Level constants
pub(crate) const THEDRIVE: i32 = 4;
pub(crate) const QUIRKAFLEEG: i32 = 16;
pub(crate) const ONTHEROOF: i32 = 18;
pub(crate) const COLDSTORE: i32 = 25;
pub(crate) const FIRSTLANDING: i32 = 28;
pub(crate) const NIGHTMAREROOM: i32 = 29;
pub(crate) const SWIMMINGPOOL: i32 = 31;
pub(crate) const THEBATHROOM: i32 = 33;
pub(crate) const MASTERBEDROOM: i32 = 35;
pub(crate) const THEBEACH: i32 = 57;

// life ink colors for drawing lives
const LIFE_INK: [u8; 7] = [0x2, 0x4, 0x6, 0x1, 0x3, 0x5, 0x7];

// Probably a lot of functions go here!
// Enums (from state.h)
//
// The derived PartialOrd is the C enum's declaration order
// (GM_NORMAL < GM_MARIA < GM_RUNNING < GM_TOILET) — what the original's
// `gameMode < GM_RUNNING` integer comparisons meant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd)]
pub(crate) enum GameMode {
    Normal = 0,
    Maria,
    Running,
    Toilet,
}

// GameMode is now a plain field on Game (Phase 4a); the u8 encoding and its
// from_u8 guard went with the atomic.

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Direction {
    Above = 0,
    Right,
    Below,
    Left,
}

// Willy's facing (C's D_RIGHT/D_LEFT). The #[default] lands on Right so
// Miner's derived Default stays zero-diff (D_RIGHT was 0). Not Direction:
// that enum's Right/Left are 1/3, while the sprite packing needs 0/1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Facing {
    #[default]
    Right,
    Left,
}

impl Facing {
    // Offset into the 8-row facing half of MINER_SPRITE for a walk frame:
    // reproduces the old (dir << 2) packing with D_RIGHT=0/D_LEFT=1.
    pub(crate) fn sprite_row(self, frame: usize) -> usize {
        match self {
            Facing::Right => frame,
            Facing::Left => 4 + frame,
        }
    }
}

// miner struct (from state.h). Clone but NOT Copy since OWNED-GAME-STATE
// Phase 5: a by-value read of game.miner used to compile silently (Miner
// was Copy) and fork the source of truth; without Copy it is a compile
// error, and the two deliberate copies (miner_save/miner_restore) are
// explicit .clone() calls.
#[derive(Clone, Debug, Default)]
pub(crate) struct Miner {
    // Initialize to all zeros w/ Default
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) tile: i32,
    pub(crate) align: i32,
    pub(crate) frame: i32,
    pub(crate) dir: Facing,
    pub(crate) moving: bool,
    pub(crate) air: i32,
    pub(crate) jump: i32,
}

/// The owned world (plans/OWNED-GAME-STATE.md). Phases 2-5 moved every
/// piece of GAME_STATE's shared state in (rng, dispatch, scalars, clocks,
/// the Willy-adjacent atomics, and finally the miner); Part 2 (Phases
/// 7-8) folds in the remaining per-module thread-locals and the video
/// buffer.
pub(crate) struct Game {
    pub(crate) rng: GlibcRand,
    pub(crate) dispatch: Dispatch,
    // Scalar game flow (Phase 4a): plain types, same widths as the old
    // atomics; initial values reproduce the old global initializer.
    pub(crate) level: i32,
    pub(crate) mode: GameMode,
    pub(crate) lives: i32,
    pub(crate) item_count: i32,
    pub(crate) cheat_enabled: bool,
    pub(crate) music: bool,
    pub(crate) paused: bool,
    pub(crate) pause_anim: u8,
    pub(crate) inactivity_timer: i32,
    pub(crate) frame: bool,
    pub(crate) flash: bool,
    pub(crate) score_items: u8,
    // Clocks (Phase 4b): plain values now, the Mutex wrappers are gone.
    pub(crate) clock_ticks: i32,
    pub(crate) score_clock: ClockTime,
    pub(crate) timer: Timer,
    // Willy-adjacent (Phase 4c).
    pub(crate) miner_willy_rope: i32,
    pub(crate) miner_attr_split: i32,
    // Willy himself (Phase 5): a plain field now, the Mutex is gone.
    pub(crate) miner: Miner,
    // Phase 7a: the former scalar thread-locals and fn-local static.
    // clock_redraw was the DO_CLOCK_UPDATE fn-pointer slot: set when the
    // clock display needs a redraw, cleared by do_draw_clock after drawing.
    pub(crate) clock_redraw: bool,
    // The death-animation dim level (C's dieLevel): die_init re-seeds 15,
    // die_drawer draws level >> 1, die_ticker decrements.
    pub(crate) die_level: i32,
    // Cheat-code progress (C's cheatPos): a process-lifetime static in C,
    // never reset per game, so it lives on Game and game_game_reset must
    // not touch it. The `cheat` golden pins cheat_enabled's persistence
    // across games; it never re-reads cheat_pos once the word completes.
    pub(crate) cheat_pos: usize,
    // Phase 7b: the per-screen thread-locals. Each type stays in its own
    // module with private fields; Game just holds the value.
    pub(crate) loader_fx: LoaderFx,
    pub(crate) codes: CodesState,
    pub(crate) title_fx: TitleFx,
    pub(crate) gameover_fx: GameOverFx,
    // Phase 7c: the gameplay thread-locals, types still owned by their
    // modules with private fields.
    pub(crate) miner_fx: MinerFx,
    pub(crate) robots: RobotsState,
    pub(crate) rope: RopeState,
    // Phase 7d: the level state (a full copy of all 60 rooms), boxed so a
    // by-value Game on a test thread's 2 MiB stack stays safe.
    pub(crate) levels: Box<LevelsFx>,
    // Phase 8: the video state (pixel buffer, text ink, palette-index
    // framebuffer, border) - formerly the VIDEO_PIXEL/TEXT_INK statics in
    // video.rs and FRAMEBUFFER/BORDER_INDEX in game_main.rs.
    pub(crate) video: Video,
}

impl Game {
    pub(crate) fn new(seed: u32) -> Self {
        // GlibcRand::new() seeds itself to 1 (glibc's rand-before-srand
        // rule); reseed exactly as the old seed_rng did, so a given seed
        // lands the generator in the same state as before.
        let mut rng = GlibcRand::new();
        rng.srand(seed);
        Self {
            rng,
            // The boot queue: the queued loader enter is what starts the game.
            dispatch: Dispatch::new(),
            level: 0,
            mode: GameMode::Normal,
            lives: 7,
            item_count: 0,
            cheat_enabled: false,
            // C: `int gameMusic = MUS_PLAY;` (music on by default).
            music: true,
            paused: false,
            pause_anim: 0,
            inactivity_timer: 0,
            frame: false,
            flash: false,
            score_items: 0,
            clock_ticks: 0,
            score_clock: ClockTime::default(), // 7:00 AM
            timer: Timer::default(),
            miner_willy_rope: 0,
            miner_attr_split: 6,
            miner: Miner::default(),
            clock_redraw: false,
            die_level: 0,
            cheat_pos: 0,
            loader_fx: LoaderFx::new(),
            codes: CodesState::new(),
            title_fx: TitleFx::new(),
            gameover_fx: GameOverFx::new(),
            miner_fx: MinerFx::new(),
            robots: RobotsState::new(),
            rope: RopeState::new(),
            levels: Box::new(LevelsFx::new()),
            video: Video::new(),
        }
    }
}

/// The status-bar clock — C's `gameScoreClock[3]` (minutes, hours, am/pm)
/// with named fields. Defaults to 7:00 AM.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ClockTime {
    minute: u8,
    hour: u8,
    pm: bool,
}

impl Default for ClockTime {
    fn default() -> Self {
        Self {
            minute: 0,
            hour: 7,
            pm: false, // 7:00 AM
        }
    }
}

impl ClockTime {
    /// Advance one game minute, C's ClockTicker inner logic. Returns true on
    /// the pm→am flip (12 hours elapsed) — the caller queues game over from
    /// it while still below Maria mode.
    fn tick_minute(&mut self) -> bool {
        self.minute += 1;
        let mut flipped_to_am = false;
        if self.minute == 60 {
            self.minute = 0;
            self.hour += 1;
            if self.hour == 12 {
                self.pm = !self.pm;
                flipped_to_am = !self.pm;
            } else if self.hour == 13 {
                self.hour = 1;
            }
        }
        flipped_to_am
    }
}

// Per-room border colour, indexed by level. Was the `levelBorder` C global (in
// state.c, then cglobals.rs); now a plain const — never mutated at runtime.
const LEVEL_BORDER: [i32; 60] = [
    5, 4, 6, 2, 3, 1, 2, 1, 4, 2, //
    2, 4, 6, 5, 1, 3, 2, 1, 2, 1, //
    2, 1, 4, 4, 1, 1, 5, 2, 3, 2, //
    2, 2, 2, 2, 1, 1, 5, 6, 2, 2, //
    1, 1, 2, 5, 3, 4, 1, 2, 4, 5, //
    5, 2, 1, 2, 5, 1, 2, 2, 5, 5, //
];

// Game functions
//
// Runs exactly once as the Game(Init) phase's ticker: it sets up the room,
// then moves the phase to Play (or PausedDrawOnce when paused).
pub(crate) fn game_init_room(game: &mut Game) {
    level_init(game);
    game.robots.init(game.level, game.mode == GameMode::Maria);
    game.rope.init(game.level);

    let current_level = game.level;

    // game.video.set_border(levelBorder[gameLevel])
    let border_value = LEVEL_BORDER[usize::try_from(current_level).expect("level 0..59")];
    game.video
        .set_border(u8::try_from(border_value).expect("border palette index"));

    miner_save(game);

    game.miner_attr_split = 6;
    if game.level == SWIMMINGPOOL {
        game.miner_attr_split = 5; // willy goes blue when underwater
    }

    // Timer
    timer_set(&mut game.timer, 12, TICKRATE);
    game.frame = true;
    game.inactivity_timer = 0;
    game.miner_willy_rope = 0;

    // Phase: PausedDrawOnce when paused (the drawer runs once, then clears),
    // Play otherwise.
    if game.paused {
        game.dispatch
            .set_screen(Screen::Game(GamePhase::PausedDrawOnce));
    } else {
        game.dispatch.set_screen(Screen::Game(GamePhase::Play));
    }
}

/// The pause screen's attract animation wraps every 16*5 frames — C's
/// `gamePaused == 16 * 5` test on the old triple-duty counter.
const PAUSE_ANIM_WRAP: u8 = 16 * 5;

pub(crate) fn game_pause(game: &mut Game, paused: bool) {
    if game.paused == paused || game.mode >= GameMode::Running {
        return;
    }

    game.paused = paused;
    // The anim counter mirrors the old single int: 1 when pausing, cleared
    // on unpause (only the Pause-phase ticker advances it).
    game.pause_anim = u8::from(paused);

    if game.paused {
        if game.cheat_enabled {
            game.dispatch
                .set_screen(Screen::Game(GamePhase::PauseCheat));
        } else {
            game.dispatch.set_screen(Screen::Game(GamePhase::Pause));
        }
        audio_play(false);
    } else {
        game.dispatch.set_screen(Screen::Game(GamePhase::Play));
        audio_play(game.music);

        game.inactivity_timer = 0;
        // Original: `if (cheatEnabled == 0)`. Redraw the status band on unpause
        // when NOT cheating — do_pause_drawer's video_cycle_colours has been
        // cycling the ink of every pixel in the buffer, and the level playfield
        // recovers because it's repainted every frame, but the status/lives band
        // is only painted here. Without this redraw it keeps the last cycled
        // colour. (The condition was inverted, so it never fired in normal play.)
        if !game.cheat_enabled {
            game_draw_status(game);
            let level = game.level;
            let border_value = LEVEL_BORDER[usize::try_from(level).expect("level 0..59")];
            game.video
                .set_border(u8::try_from(border_value).expect("border palette index"));
        }
    }
}

pub(crate) fn do_game_responder(game: &mut Game, key: Key) {
    game.inactivity_timer = 0;

    match key {
        Key::Pause => game_pause(game, !game.paused),
        Key::Mute => {
            let new_music = !game.music;
            game.music = new_music;
            audio_play(new_music);
        }
        Key::Escape => game
            .dispatch
            .queue_pending(Pending::Enter(Screen::Title(TitlePhase::Init))),
        _ => match cheat_handler(game) {
            CheatHandler::LevelSelect => cheat_level_select(game),
            CheatHandler::CodeEntry => cheat_code_entry(game, key),
        },
    }
}

pub(crate) fn do_game_drawer(game: &mut Game) {
    if !game.frame {
        return;
    }

    // Matches the C original's DoGameDrawer order: level and robots (including
    // the flushing toilet) are drawn in GM_TOILET mode; only miner/rope/clock
    // are skipped, so Willy visibly disappears into the toilet during the flush.
    level_drawer(game);
    game.robots.drawer(&mut game.video);

    if game.music {
        game_draw_lives(game);
    }

    if game.mode == GameMode::Toilet {
        return;
    }

    // Miner and rope draw passes read game.miner directly now (Phase 5:
    // the miner is a plain field, no lock).
    miner_drawer(game);
    game.rope.draw(
        &mut game.miner,
        &mut game.miner_willy_rope,
        &mut game.video,
        game.level,
    );

    if game.clock_redraw {
        do_draw_clock(game);
    }
}

// Slot offsets inside the clock status string — each paper/ink control
// pair costs two bytes, so the glyph slots the ticker rewrites sit at fixed
// offsets: [4/7] hour tens/ones, [13/16] minute tens/ones, [19] the am/pm
// marker.
const CLOCK_HOUR_TENS_SLOT: usize = 4;
const CLOCK_HOUR_ONES_SLOT: usize = 7;
const CLOCK_MINUTE_TENS_SLOT: usize = 13;
const CLOCK_MINUTE_ONES_SLOT: usize = 16;
const CLOCK_AM_PM_SLOT: usize = 19;

pub(crate) fn do_draw_clock(game: &mut Game) {
    let mut text: Vec<u8> = vec![
        0x1, 0x0, 0x2, 0x7, b' ', 0x2, 0x6, b' ', 0x2, 0x5, b':', 0x2, 0x4, b' ', 0x2, 0x3, b' ',
        0x2, 0x2, b' ', 0x2, 0x1, b'm', 0,
    ];

    let score_clock = game.score_clock;

    text[CLOCK_AM_PM_SLOT] = if score_clock.pm { b'p' } else { b'a' };
    text[CLOCK_MINUTE_ONES_SLOT] = (score_clock.minute % 10) + b'0';
    text[CLOCK_MINUTE_TENS_SLOT] = (score_clock.minute / 10) + b'0';
    text[CLOCK_HOUR_ONES_SLOT] = (score_clock.hour % 10) + b'0';
    if score_clock.hour > 9 {
        text[CLOCK_HOUR_TENS_SLOT] = (score_clock.hour / 10) + b'0';
    }

    game.video.write_large(
        WIDTH - 60,
        i32::try_from(STATUS).expect("STATUS row fits i32"),
        &text[..],
    );
    game.clock_redraw = false;
}

pub(crate) fn do_pause_ticker(game: &mut Game) {
    // Plain RMW: read the old value, increment, compare the old (atomic
    // fetch_add returned the pre-increment value too).
    let old_anim = game.pause_anim;
    game.pause_anim += 1;
    if old_anim == PAUSE_ANIM_WRAP {
        game.pause_anim = 1;
    }
}

pub(crate) fn do_pause_drawer(game: &mut Game) {
    if game.pause_anim == PAUSE_ANIM_WRAP {
        level_set_border(game);
        game.video.cycle_colours();
    }
}

pub(crate) fn game_game_reset(game: &mut Game) {
    // gameScoreItems = 0
    game.score_items = 0;

    // gameScoreClock[0] = 0; gameScoreClock[1] = 7; gameScoreClock[2] = 0
    game.score_clock = ClockTime::default();

    // DoClockUpdate = do_draw_clock
    game.clock_redraw = true;

    // gameClockTicks = 0
    game.clock_ticks = 0;

    // gamePaused = 0 (both halves of the old combined int, for exact
    // reset-state parity: the Pause phase's sole entry re-seeds the
    // counter to 1 anyway)
    game.paused = false;
    game.pause_anim = 0;

    // miner_set_seq(0, 20)
    miner_set_seq(game, 0, 20);

    // gameLives = 7
    game.lives = 7;

    // audio_music(MUS_GAME, gameMusic)
    let music = game.music;
    audio_music(MusicScore::Game, music);
}

pub(crate) fn game_cheat_enabled(game: &mut Game) {
    if game.paused {
        // gameFrame = 1
        game.frame = true;

        // Pause with cheat: no ticker, no drawer.
        game.dispatch
            .set_screen(Screen::Game(GamePhase::PauseCheat));

        // game_draw_status(); game.video.set_border(levelBorder[gameLevel])
        game_draw_status(game);
        let level = game.level;
        game.video.set_border(
            u8::try_from(LEVEL_BORDER[usize::try_from(level).expect("level 0..59")])
                .expect("border palette index"),
        );
    }

    // cheatEnabled = 1
    game.cheat_enabled = true;

    // robots_draw_cheat(&mut game.video)
    RobotsState::draw_cheat(&mut game.video);
}

pub(crate) fn game_change_level(game: &mut Game, dir: Direction) {
    // int level = level_dir(dir)
    let level = level_dir(game.level, dir);

    // Special case for R_ABOVE from THEDRIVE or FIRSTLANDING
    if dir == Direction::Above
        && ((level == THEDRIVE && game.miner.x > 22 && game.miner.x < 32)
            || (level == FIRSTLANDING && game.miner.x > 182))
    {
        // minerWilly.air = 2; return
        game.miner.air = 2;
        return;
    }

    // gameLevel = level
    game.level = level;

    // Update minerWilly based on direction
    match dir {
        Direction::Above => {
            // minerWilly.y = 13 * 8 = 104
            game.miner.y = 13 * 8;
            // minerWilly.x = (minerWilly.tile & 31) * 8
            game.miner.x = (game.miner.tile & 31) * 8;
            // minerWilly.tile = 13 * 32 + (minerWilly.tile & 31)
            game.miner.tile = 13 * 32 + (game.miner.tile & 31);
            // minerWilly.align = 4
            game.miner.align = 4;
            // minerWilly.air = 0
            game.miner.air = 0;
        }
        Direction::Right => {
            // minerWilly.x = 0
            game.miner.x = 0;
            // minerWilly.tile &= ~31
            game.miner.tile &= !31;
        }
        Direction::Below => {
            // if (minerWilly.air < 11) { minerWilly.air = 2; }
            if game.miner.air < 11 {
                game.miner.air = 2;
            }
            // minerWilly.y = 0
            game.miner.y = 0;
            // minerWilly.tile &= 31
            game.miner.tile &= 31;
        }
        Direction::Left => {
            // minerWilly.x = 30 * 8 = 240
            game.miner.x = 30 * 8;
            // minerWilly.tile |= 30
            game.miner.tile |= 30;
        }
    }

    game_init_room(game);
}

pub(crate) fn do_draw_once(game: &mut Game) {
    do_game_drawer(game);

    // The old DRAWER-slot clear after the one-shot draw.
    game.dispatch
        .set_screen(Screen::Game(GamePhase::PauseCheat));
}

pub(crate) fn do_game_ticker(game: &mut Game) {
    // Inactivity check: pause after 5 minutes when music stopped
    if !game.music {
        let old = game.inactivity_timer;
        game.inactivity_timer += 1;
        if old == 256 * 5 && game.mode < GameMode::Running {
            game_pause(game, true);
            return;
        }
    }

    // Miner animation
    if game.music {
        miner_inc_seq(game);
    }

    // Update game frame
    let frame = timer_update(&mut game.timer);
    game.frame = frame != 0;
    if frame == 0 {
        return;
    }

    // Tick level and robots.
    level_ticker(&mut game.levels);
    game.robots.ticker(&game.miner, game.clock_ticks);

    // GM_TOILET mode: return to title after timeout
    if game.mode == GameMode::Toilet {
        let old_ticks = game.clock_ticks;
        game.clock_ticks += 1;
        if old_ticks == 256 {
            game.dispatch
                .queue_pending(Pending::Enter(Screen::Title(TitlePhase::Init)));
        }
        return;
    }

    // Tick miner
    miner_ticker(game);

    // GM_RUNNING mode
    if game.mode == GameMode::Running {
        game.miner.frame |= 1;

        if game.miner.x == 224 && game.level == THEBATHROOM {
            game.mode = GameMode::Toilet;
            game.robots.flush();
            game.clock_ticks = 0;
        }
        return;
    }

    // GM_MARIA mode: check for victory
    if game.mode == GameMode::Maria
        && game.level == MASTERBEDROOM
        && game.miner.air == 0
        && game.miner.x == 40
    {
        game.mode = GameMode::Running;
    }

    // Tick rope
    game.rope.tick();

    // Tick clock
    clock_ticker(game);
}

pub(crate) fn game_got_item(game: &mut Game, pan_x: i32) {
    // gameScoreItems++
    game.score_items += 1;

    // game_draw_status()
    game_draw_status(game);

    // if (--itemCount == 0) { gameMode = GM_MARIA; }
    // (atomic fetch_sub returned the pre-decrement value; `--itemCount == 0`
    // compares after decrementing, exactly like this)
    game.item_count -= 1;
    if game.item_count == 0 {
        game.mode = GameMode::Maria;
    }

    // C: audioPanX = minerWilly.x; Audio_Sfx(SFX_ITEM). pan_x is passed in
    // because the caller reads game.miner.x (borrow-wise the field is
    // borrowed for the call).
    audio_sfx(Sfx::Item, pan_x);
}

// Port of C's ClockTicker; called once per game frame from do_game_ticker.
pub(crate) fn clock_ticker(game: &mut Game) {
    // [ed: porting comments over directly]
    // 256 frames = 1 game minute
    // 19 game hours = 6.75... actual hours (19 * 60 * 256 / 12 / 60 / 60)
    // there's a guy on YouTube that can do it in less than 20m
    //  (2m15s using cheat mode)
    // Plain RMW: read the old value first (the atomic fetch_add returned
    // the pre-increment value), so `< 256` matches C's
    // `gameClockTicks++ < 256` exactly (a tick fires on the 257th call).
    let old = game.clock_ticks;
    game.clock_ticks += 1;
    if old < 256 {
        return;
    }

    game.clock_ticks = 0;

    let flipped_to_am = game.score_clock.tick_minute();
    if flipped_to_am && game.mode < GameMode::Maria {
        game.dispatch
            .queue_pending(Pending::Enter(Screen::GameOver(GameOverPhase::Init)));
    }

    game.clock_redraw = true;
}

pub(crate) fn game_draw_lives(game: &mut Game) {
    let lives = usize::try_from(game.lives).expect("lives >= 0 at draw");

    for (l, &ink) in LIFE_INK.iter().enumerate().take(lives) {
        let pos = LIVES + l * 16;
        // Upstream a53b948: lives animate with musicClock >> 4, as in the original.
        miner_draw_sprite(
            &mut game.video,
            i32::try_from(pos).expect("lives row position fits i32"),
            0x0,
            ink,
            audio_music_clock() >> 4,
        );
    }
}

pub(crate) fn game_draw_status(game: &mut Game) {
    // game.video.pixel_paper_fill(128 * WIDTH, 64 * WIDTH, 0x0);
    game.video.pixel_paper_fill(128 * WIDTH, 64 * WIDTH, 0x0);

    // game.video.pixel_ink_fill(129 * WIDTH, 8 * WIDTH, 0x6);
    game.video.pixel_ink_fill(129 * WIDTH, 8 * WIDTH, 0x6);

    // game.video.write_large(4, STATUS, "\x1\x0\x2\x1" "I" "\x2\x2" "t" "\x2\x3" "e" "\x2\x4" "m" "\x2\x5" "s");
    // Using vec! for the byte string as requested
    let items_label: Vec<u8> = vec![
        0x1, 0x0, 0x2, 0x1, b'I', 0x2, 0x2, b't', 0x2, 0x3, b'e', 0x2, 0x4, b'm', 0x2, 0x5, b's', 0,
    ];
    game.video.write_large(
        4,
        i32::try_from(STATUS).expect("STATUS row fits i32"),
        &items_label[..],
    );

    // DrawItems() equivalent: the two digit slots of the items count sit at
    // fixed offsets (tens [4], ones [7]) after the leading control pairs.
    const ITEMS_TENS_SLOT: usize = 4;
    const ITEMS_ONES_SLOT: usize = 7;

    let score_items = game.score_items;
    let mut items_text: Vec<u8> = vec![0x1, 0x0, 0x2, 0x6, b' ', 0x2, 0x7, b' ', 0];

    items_text[ITEMS_ONES_SLOT] = (score_items % 10) + b'0';
    if score_items > 9 {
        items_text[ITEMS_TENS_SLOT] = (score_items / 10) + b'0';
    }

    game.video.write_large(
        6 * 8 + 4,
        i32::try_from(STATUS).expect("STATUS row fits i32"),
        &items_text[..],
    );

    // do_draw_clock();
    do_draw_clock(game);

    // C: GameDrawLives();
    game_draw_lives(game);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facing_sprite_row_pins_the_c_packing() {
        // C: (dir << 2) | frame with D_RIGHT=0, D_LEFT=1, frame 0..=3.
        for frame in 0..4 {
            assert_eq!(Facing::Right.sprite_row(frame), frame);
            assert_eq!(Facing::Left.sprite_row(frame), 4 + frame);
        }
        assert_eq!(Facing::default(), Facing::Right);
    }

    // The C original compares the mode as an int (`gameMode < GM_RUNNING`):
    // the derived PartialOrd must keep state.h's declaration order.
    #[test]
    fn game_mode_ordering_matches_the_c_enum() {
        assert!(GameMode::Normal < GameMode::Maria);
        assert!(GameMode::Maria < GameMode::Running);
        assert!(GameMode::Running < GameMode::Toilet);
    }

    #[test]
    fn change_level_above_guard() {
        // level and the miner both live on the owned Game now (Phases 4a/5).
        let mut world = Game::new(0);
        let above = Direction::Above;

        // Set current room + Willy's x (tile kept consistent).
        let setup = |world: &mut Game, level: i32, x: i32| {
            world.level = level;
            world.miner.x = x;
            world.miner.y = 104;
            world.miner.tile = 13 * 32 + (x / 8);
            world.miner.air = 0;
        };
        let change = |world: &mut Game, dir: Direction| {
            game_change_level(world, dir);
        };

        // Guarded: entering The Drive from below with 22 < x < 32 is blocked.
        setup(&mut world, 45, 25);
        change(&mut world, above);
        assert_eq!(world.level, 45);
        assert_eq!(world.miner.air, 2);

        // Guarded: entering First Landing from below with x > 182 is blocked.
        setup(&mut world, 22, 200);
        change(&mut world, above);
        assert_eq!(world.level, 22);
        assert_eq!(world.miner.air, 2);

        // Boundaries are strict: x == 22 and x == 182 are NOT blocked.
        setup(&mut world, 45, 22);
        change(&mut world, above);
        assert_eq!(world.level, THEDRIVE); // 4
        assert_eq!(world.miner.y, 104); // Above branch repositions

        setup(&mut world, 22, 182);
        change(&mut world, above);
        assert_eq!(world.level, FIRSTLANDING); // 28

        // Unguarded plain Above transition: First Landing (28) -> Top Landing (34).
        setup(&mut world, 28, 40);
        change(&mut world, above);
        assert_eq!(world.level, 34);
    }
}
