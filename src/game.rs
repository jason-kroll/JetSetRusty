use crate::audio::{MusicScore, Sfx, audio_music, audio_music_clock, audio_play, audio_sfx};
use crate::levels::{level_dir, level_drawer, level_set_border, level_ticker};
use crate::misc::Timer;
use crate::rng::GlibcRand;
use crate::rope;
use crate::video::{
    video_cycle_colours, video_pixel_ink_fill, video_pixel_paper_fill, video_write_large,
};

use crate::common::{Key, WIDTH};

use crate::cheat::{CheatHandler, cheat_code_entry, cheat_handler, cheat_level_select};
use crate::dispatch::{Dispatch, GameOverPhase, GamePhase, Pending, Screen, TitlePhase};
use crate::game_main::{TICKRATE, system_border};
use crate::levels::level_init;
use crate::miner::{
    miner_draw_sprite, miner_drawer, miner_inc_seq, miner_save, miner_set_seq, miner_ticker,
};
use crate::misc::{timer_set, timer_update};
use crate::robots::{robots_draw_cheat, robots_drawer, robots_flush, robots_init, robots_ticker};
use crate::rope::rope_init;

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU8, Ordering};
use std::sync::{LazyLock, Mutex};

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

// Set when the clock display needs a redraw on the next game drawer pass;
// cleared by do_draw_clock after drawing. Was the DO_CLOCK_UPDATE fn-pointer
// slot.
thread_local! {
    static CLOCK_REDRAW: Cell<bool> = const { Cell::new(false) };
}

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

impl GameMode {
    fn from_u8(v: u8) -> GameMode {
        match v {
            0 => GameMode::Normal,
            1 => GameMode::Maria,
            2 => GameMode::Running,
            3 => GameMode::Toilet,
            // set_mode is the only writer, and the replay script's
            // `set mode` accepts only the four names, so anything else means
            // someone bypassed the accessor. Fail loudly rather than run the
            // game on a silently wrong mode.
            _ => unreachable!("GAME_STATE.mode stores GameMode discriminants only"),
        }
    }
}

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

// miner struct (from state.h)
#[derive(Clone, Copy, Debug, Default)]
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

/// The owned world (plans/OWNED-GAME-STATE.md). Phases move one kind of
/// field in at a time; until Phase 6 the rest of the shared state still
/// lives in GAME_STATE below, so a Game and GAME_STATE coexist and each
/// phase is still a correct program on its own.
pub(crate) struct Game {
    pub(crate) rng: GlibcRand,
    pub(crate) dispatch: Dispatch,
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
        }
    }
}

// Game state structure (private)
pub(crate) struct GameState {
    pub(crate) miner: Mutex<Miner>,

    // Frequently accessed, thread-safe, atomic fields (cheap access)
    pub(crate) cheat_enabled: AtomicBool,
    pub(crate) clock_ticks: AtomicI32,
    pub(crate) frame: AtomicBool,
    // The loader/title flash flag (was the VIDEO_FLASH thread-local)
    pub(crate) flash: AtomicBool,
    // Paused state, split from C's triple-duty `gamePaused` int: the flag,
    // plus the pause-screen attract animation counter, which advances one
    // per paused frame and wraps at PAUSE_ANIM_WRAP.
    pub(crate) paused: AtomicBool,
    pub(crate) pause_anim: AtomicU8,
    pub(crate) inactivity_timer: AtomicI32,
    pub(crate) item_count: AtomicI32,
    pub(crate) level: AtomicI32,
    pub(crate) lives: AtomicI32,
    // Sole owner (no longer synced to/from a C global); read directly by
    // miner.rs via GAME_STATE.
    pub(crate) miner_attr_split: AtomicI32,
    pub(crate) miner_willy_rope: AtomicI32,
    // GameMode discriminant, written only by set_mode; the field is private
    // to force the typed accessors (mode()/set_mode()) on every user.
    mode: AtomicU8,
    pub(crate) music: AtomicBool,
    pub(crate) score_items: AtomicU8,

    // Less frequent, needs interior mutability, mutex-protected fields (more expensive)
    pub(crate) score_clock: Mutex<ClockTime>,
    pub(crate) timer: Mutex<Timer>,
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

pub(crate) static GAME_STATE: LazyLock<GameState> = LazyLock::new(|| GameState {
    cheat_enabled: AtomicBool::new(false),
    clock_ticks: AtomicI32::new(0),
    frame: AtomicBool::new(false),
    flash: AtomicBool::new(false),
    paused: AtomicBool::new(false),
    pause_anim: AtomicU8::new(0),
    inactivity_timer: AtomicI32::new(0),
    item_count: AtomicI32::new(0),
    level: AtomicI32::new(0),
    lives: AtomicI32::new(7),
    miner: Mutex::new(Miner::default()),
    miner_attr_split: AtomicI32::new(6),
    miner_willy_rope: AtomicI32::new(0),
    mode: AtomicU8::new(GameMode::Normal as u8),
    // C: `int gameMusic = MUS_PLAY;` — music on by default.
    music: AtomicBool::new(true),
    score_items: AtomicU8::new(0),
    score_clock: Mutex::new(ClockTime::default()), // 7:00 AM
    timer: Mutex::new(Timer::default()),
});

// Typed accessors over the mode byte — the end of C's `gameMode = GM_MARIA`
// and `gameMode < GM_RUNNING` integer handling. Same Relaxed atomic as
// before; only the API is typed.
impl GameState {
    pub(crate) fn mode(&self) -> GameMode {
        GameMode::from_u8(self.mode.load(Ordering::Relaxed))
    }

    pub(crate) fn set_mode(&self, m: GameMode) {
        self.mode.store(m as u8, Ordering::Relaxed);
    }
}

// Game functions
//
// Runs exactly once as the Game(Init) phase's ticker: it sets up the room,
// then moves the phase to Play (or PausedDrawOnce when paused). Takes the
// miner explicitly — callers hold the one miner lock for the whole call.
pub(crate) fn game_init_room(game: &mut Game, miner: &mut Miner) {
    level_init();
    robots_init();
    rope_init();

    let state = &*GAME_STATE;
    let current_level = state.level.load(Ordering::Relaxed);

    // system_border(levelBorder[gameLevel])
    let border_value = LEVEL_BORDER[usize::try_from(current_level).expect("level 0..59")];
    system_border(u8::try_from(border_value).expect("border palette index"));

    miner_save(miner);

    // Write to GAME_STATE
    state.miner_attr_split.store(6, Ordering::Relaxed);
    if state.level.load(Ordering::Relaxed) == SWIMMINGPOOL {
        state.miner_attr_split.store(5, Ordering::Relaxed); // willy goes blue when underwater
    }

    // Timer
    timer_set(
        &mut state.timer.lock().expect("GAME_STATE.timer lock poisoned"),
        12,
        TICKRATE,
    );
    state.frame.store(true, Ordering::Relaxed);
    state.inactivity_timer.store(0, Ordering::Relaxed);
    state.miner_willy_rope.store(0, Ordering::Relaxed);

    // Phase: PausedDrawOnce when paused (the drawer runs once, then clears),
    // Play otherwise.
    if state.paused.load(Ordering::Relaxed) {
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
    let state = &*GAME_STATE;

    if state.paused.load(Ordering::Relaxed) == paused || state.mode() >= GameMode::Running {
        return;
    }

    state.paused.store(paused, Ordering::Relaxed);
    // The anim counter mirrors the old single int: 1 when pausing, cleared
    // on unpause (only the Pause-phase ticker advances it).
    state.pause_anim.store(u8::from(paused), Ordering::Relaxed);

    if state.paused.load(Ordering::Relaxed) {
        if state.cheat_enabled.load(Ordering::Relaxed) {
            game.dispatch
                .set_screen(Screen::Game(GamePhase::PauseCheat));
        } else {
            game.dispatch.set_screen(Screen::Game(GamePhase::Pause));
        }
        audio_play(false);
    } else {
        game.dispatch.set_screen(Screen::Game(GamePhase::Play));
        audio_play(state.music.load(Ordering::Relaxed));

        state.inactivity_timer.store(0, Ordering::Relaxed);
        // Original: `if (cheatEnabled == 0)`. Redraw the status band on unpause
        // when NOT cheating — do_pause_drawer's video_cycle_colours has been
        // cycling the ink of every pixel in the buffer, and the level playfield
        // recovers because it's repainted every frame, but the status/lives band
        // is only painted here. Without this redraw it keeps the last cycled
        // colour. (The condition was inverted, so it never fired in normal play.)
        if !state.cheat_enabled.load(Ordering::Relaxed) {
            game_draw_status();
            let level = state.level.load(Ordering::Relaxed);
            let border_value = LEVEL_BORDER[usize::try_from(level).expect("level 0..59")];
            system_border(u8::try_from(border_value).expect("border palette index"));
        }
    }
}

pub(crate) fn do_game_responder(game: &mut Game, key: Key) {
    let state = &*GAME_STATE;

    state.inactivity_timer.store(0, Ordering::Relaxed);

    match key {
        Key::Pause => game_pause(game, !state.paused.load(Ordering::Relaxed)),
        Key::Mute => {
            let new_music = !state.music.load(Ordering::Relaxed);
            state.music.store(new_music, Ordering::Relaxed);
            audio_play(new_music);
        }
        Key::Escape => game
            .dispatch
            .queue_pending(Pending::Enter(Screen::Title(TitlePhase::Init))),
        _ => match cheat_handler() {
            CheatHandler::LevelSelect => cheat_level_select(game),
            CheatHandler::CodeEntry => cheat_code_entry(game, key),
        },
    }
}

pub(crate) fn do_game_drawer(game: &mut Game) {
    let state = &*GAME_STATE;

    if !state.frame.load(Ordering::Relaxed) {
        return;
    }

    // Matches the C original's DoGameDrawer order: level and robots (including
    // the flushing toilet) are drawn in GM_TOILET mode; only miner/rope/clock
    // are skipped, so Willy visibly disappears into the toilet during the flush.
    level_drawer();
    robots_drawer();

    if state.music.load(Ordering::Relaxed) {
        game_draw_lives();
    }

    if state.mode() == GameMode::Toilet {
        return;
    }

    // One miner lock for the miner and rope draw passes.
    let mut miner = state.miner.lock().expect("GAME_STATE.miner lock poisoned");
    miner_drawer(game, &miner);
    rope::rope_draw(&mut miner);
    drop(miner);

    if CLOCK_REDRAW.with(Cell::get) {
        do_draw_clock();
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

pub(crate) fn do_draw_clock() {
    let state = &*GAME_STATE;

    let mut text: Vec<u8> = vec![
        0x1, 0x0, 0x2, 0x7, b' ', 0x2, 0x6, b' ', 0x2, 0x5, b':', 0x2, 0x4, b' ', 0x2, 0x3, b' ',
        0x2, 0x2, b' ', 0x2, 0x1, b'm', 0,
    ];

    let score_clock = *state
        .score_clock
        .lock()
        .expect("GAME_STATE.score_clock lock poisoned");

    text[CLOCK_AM_PM_SLOT] = if score_clock.pm { b'p' } else { b'a' };
    text[CLOCK_MINUTE_ONES_SLOT] = (score_clock.minute % 10) + b'0';
    text[CLOCK_MINUTE_TENS_SLOT] = (score_clock.minute / 10) + b'0';
    text[CLOCK_HOUR_ONES_SLOT] = (score_clock.hour % 10) + b'0';
    if score_clock.hour > 9 {
        text[CLOCK_HOUR_TENS_SLOT] = (score_clock.hour / 10) + b'0';
    }

    video_write_large(
        WIDTH - 60,
        i32::try_from(STATUS).expect("STATUS row fits i32"),
        &text[..],
    );
    CLOCK_REDRAW.with(|c| c.set(false));
}

pub(crate) fn do_pause_ticker() {
    let state = &*GAME_STATE;

    let old_anim = state.pause_anim.fetch_add(1, Ordering::Relaxed);
    if old_anim == PAUSE_ANIM_WRAP {
        state.pause_anim.store(1, Ordering::Relaxed);
    }
}

pub(crate) fn do_pause_drawer() {
    let state = &*GAME_STATE;

    if state.pause_anim.load(Ordering::Relaxed) == PAUSE_ANIM_WRAP {
        level_set_border();
        video_cycle_colours();
    }
}

pub(crate) fn game_game_reset() {
    let state = &*GAME_STATE;

    // gameScoreItems = 0
    state.score_items.store(0, Ordering::Relaxed);

    // gameScoreClock[0] = 0; gameScoreClock[1] = 7; gameScoreClock[2] = 0
    *state
        .score_clock
        .lock()
        .expect("GAME_STATE.score_clock lock poisoned") = ClockTime::default();

    // DoClockUpdate = do_draw_clock
    CLOCK_REDRAW.with(|c| c.set(true));

    // gameClockTicks = 0
    state.clock_ticks.store(0, Ordering::Relaxed);

    // gamePaused = 0 (both halves of the old combined int, for exact
    // reset-state parity: the Pause phase's sole entry re-seeds the
    // counter to 1 anyway)
    state.paused.store(false, Ordering::Relaxed);
    state.pause_anim.store(0, Ordering::Relaxed);

    // miner_set_seq(0, 20)
    miner_set_seq(0, 20);

    // gameLives = 7
    state.lives.store(7, Ordering::Relaxed);

    // audio_music(MUS_GAME, gameMusic)
    let music = state.music.load(Ordering::Relaxed);
    audio_music(MusicScore::Game, music);
}

pub(crate) fn game_cheat_enabled(game: &mut Game) {
    let state = &*GAME_STATE;

    if state.paused.load(Ordering::Relaxed) {
        // gameFrame = 1
        state.frame.store(true, Ordering::Relaxed);

        // Pause with cheat: no ticker, no drawer.
        game.dispatch
            .set_screen(Screen::Game(GamePhase::PauseCheat));

        // game_draw_status(); system_border(levelBorder[gameLevel])
        game_draw_status();
        let level = state.level.load(Ordering::Relaxed);
        system_border(
            u8::try_from(LEVEL_BORDER[usize::try_from(level).expect("level 0..59")])
                .expect("border palette index"),
        );
    }

    // cheatEnabled = 1
    state.cheat_enabled.store(true, Ordering::Relaxed);

    // robots_draw_cheat()
    robots_draw_cheat();
}

pub(crate) fn game_change_level(game: &mut Game, dir: Direction, miner: &mut Miner) {
    let state = &*GAME_STATE;

    // int level = level_dir(dir)
    let level = level_dir(dir);

    // Special case for R_ABOVE from THEDRIVE or FIRSTLANDING
    if dir == Direction::Above
        && ((level == THEDRIVE && miner.x > 22 && miner.x < 32)
            || (level == FIRSTLANDING && miner.x > 182))
    {
        // minerWilly.air = 2; return
        miner.air = 2;
        return;
    }

    // gameLevel = level
    state.level.store(level, Ordering::Relaxed);

    // Update minerWilly based on direction
    match dir {
        Direction::Above => {
            // minerWilly.y = 13 * 8 = 104
            miner.y = 13 * 8;
            // minerWilly.x = (minerWilly.tile & 31) * 8
            miner.x = (miner.tile & 31) * 8;
            // minerWilly.tile = 13 * 32 + (minerWilly.tile & 31)
            miner.tile = 13 * 32 + (miner.tile & 31);
            // minerWilly.align = 4
            miner.align = 4;
            // minerWilly.air = 0
            miner.air = 0;
        }
        Direction::Right => {
            // minerWilly.x = 0
            miner.x = 0;
            // minerWilly.tile &= ~31
            miner.tile &= !31;
        }
        Direction::Below => {
            // if (minerWilly.air < 11) { minerWilly.air = 2; }
            if miner.air < 11 {
                miner.air = 2;
            }
            // minerWilly.y = 0
            miner.y = 0;
            // minerWilly.tile &= 31
            miner.tile &= 31;
        }
        Direction::Left => {
            // minerWilly.x = 30 * 8 = 240
            miner.x = 30 * 8;
            // minerWilly.tile |= 30
            miner.tile |= 30;
        }
    }

    game_init_room(game, miner);
}

pub(crate) fn do_draw_once(game: &mut Game) {
    do_game_drawer(game);

    // The old DRAWER-slot clear after the one-shot draw.
    game.dispatch
        .set_screen(Screen::Game(GamePhase::PauseCheat));
}

pub(crate) fn do_game_ticker(game: &mut Game) {
    let state = &*GAME_STATE;

    // Inactivity check: pause after 5 minutes when music stopped
    if !state.music.load(Ordering::Relaxed) {
        let old = state.inactivity_timer.fetch_add(1, Ordering::Relaxed);
        if old == 256 * 5 && state.mode() < GameMode::Running {
            game_pause(game, true);
            return;
        }
    }

    // Miner animation
    if state.music.load(Ordering::Relaxed) {
        miner_inc_seq();
    }

    // Update game frame
    let frame = {
        let mut timer = state.timer.lock().expect("GAME_STATE.timer lock poisoned");
        timer_update(&mut timer)
    };
    state.frame.store(frame != 0, Ordering::Relaxed);
    if frame == 0 {
        return;
    }

    // Tick level and robots. The miner lock is taken once here and passed
    // down; nothing below re-locks it.
    level_ticker();
    let mut miner = state.miner.lock().expect("GAME_STATE.miner lock poisoned");
    robots_ticker(&miner);

    // GM_TOILET mode: return to title after timeout
    if state.mode() == GameMode::Toilet {
        let old_ticks = state.clock_ticks.fetch_add(1, Ordering::Relaxed);
        if old_ticks == 256 {
            game.dispatch
                .queue_pending(Pending::Enter(Screen::Title(TitlePhase::Init)));
        }
        return;
    }

    // Tick miner
    miner_ticker(game, &mut miner);

    // GM_RUNNING mode
    if state.mode() == GameMode::Running {
        miner.frame |= 1;

        if miner.x == 224 && state.level.load(Ordering::Relaxed) == THEBATHROOM {
            state.set_mode(GameMode::Toilet);
            robots_flush();
            state.clock_ticks.store(0, Ordering::Relaxed);
        }
        return;
    }

    // GM_MARIA mode: check for victory
    if state.mode() == GameMode::Maria
        && state.level.load(Ordering::Relaxed) == MASTERBEDROOM
        && miner.air == 0
        && miner.x == 40
    {
        state.set_mode(GameMode::Running);
    }

    // Tick rope
    rope::rope_tick();
    drop(miner);

    // Tick clock
    clock_ticker(game);
}

pub(crate) fn game_got_item(pan_x: i32) {
    let state = &*GAME_STATE;

    // gameScoreItems++
    state.score_items.fetch_add(1, Ordering::Relaxed);

    // game_draw_status()
    game_draw_status();

    // if (--itemCount == 0) { gameMode = GM_MARIA; }
    if state.item_count.fetch_sub(1, Ordering::Relaxed) == 1 {
        state.set_mode(GameMode::Maria);
    }

    // C: audioPanX = minerWilly.x; Audio_Sfx(SFX_ITEM). pan_x is passed in
    // because the caller holds the miner lock.
    audio_sfx(Sfx::Item, pan_x);
}

// Port of C's ClockTicker; called once per game frame from do_game_ticker.
pub(crate) fn clock_ticker(game: &mut Game) {
    // [ed: porting comments over directly]
    // 256 frames = 1 game minute
    // 19 game hours = 6.75... actual hours (19 * 60 * 256 / 12 / 60 / 60)
    // there's a guy on YouTube that can do it in less than 20m
    //  (2m15s using cheat mode)
    let state = &*GAME_STATE;
    // fetch_add returns the pre-increment value, so `< 256` matches C's
    // `gameClockTicks++ < 256` exactly (a tick fires on the 257th call).
    if state.clock_ticks.fetch_add(1, Ordering::Relaxed) < 256 {
        return;
    }

    state.clock_ticks.store(0, Ordering::Relaxed);

    let mut clock = state
        .score_clock
        .lock()
        .expect("GAME_STATE.score_clock lock poisoned");
    let flipped_to_am = clock.tick_minute();
    if flipped_to_am && state.mode() < GameMode::Maria {
        game.dispatch
            .queue_pending(Pending::Enter(Screen::GameOver(GameOverPhase::Init)));
    }

    CLOCK_REDRAW.with(|c| c.set(true));
}

pub(crate) fn game_draw_lives() {
    let state = &*GAME_STATE;
    let lives = usize::try_from(state.lives.load(Ordering::Relaxed)).expect("lives >= 0 at draw");

    for (l, &ink) in LIFE_INK.iter().enumerate().take(lives) {
        let pos = LIVES + l * 16;
        // Upstream a53b948: lives animate with musicClock >> 4, as in the original.
        miner_draw_sprite(
            i32::try_from(pos).expect("lives row position fits i32"),
            0x0,
            ink,
            audio_music_clock() >> 4,
        );
    }
}

pub(crate) fn game_draw_status() {
    let state = &*GAME_STATE;

    // video_pixel_paper_fill(128 * WIDTH, 64 * WIDTH, 0x0);
    video_pixel_paper_fill(128 * WIDTH, 64 * WIDTH, 0x0);

    // video_pixel_ink_fill(129 * WIDTH, 8 * WIDTH, 0x6);
    video_pixel_ink_fill(129 * WIDTH, 8 * WIDTH, 0x6);

    // video_write_large(4, STATUS, "\x1\x0\x2\x1" "I" "\x2\x2" "t" "\x2\x3" "e" "\x2\x4" "m" "\x2\x5" "s");
    // Using vec! for the byte string as requested
    let items_label: Vec<u8> = vec![
        0x1, 0x0, 0x2, 0x1, b'I', 0x2, 0x2, b't', 0x2, 0x3, b'e', 0x2, 0x4, b'm', 0x2, 0x5, b's', 0,
    ];
    video_write_large(
        4,
        i32::try_from(STATUS).expect("STATUS row fits i32"),
        &items_label[..],
    );

    // DrawItems() equivalent: the two digit slots of the items count sit at
    // fixed offsets (tens [4], ones [7]) after the leading control pairs.
    const ITEMS_TENS_SLOT: usize = 4;
    const ITEMS_ONES_SLOT: usize = 7;

    let score_items = state.score_items.load(Ordering::Relaxed);
    let mut items_text: Vec<u8> = vec![0x1, 0x0, 0x2, 0x6, b' ', 0x2, 0x7, b' ', 0];

    items_text[ITEMS_ONES_SLOT] = (score_items % 10) + b'0';
    if score_items > 9 {
        items_text[ITEMS_TENS_SLOT] = (score_items / 10) + b'0';
    }

    video_write_large(
        6 * 8 + 4,
        i32::try_from(STATUS).expect("STATUS row fits i32"),
        &items_text[..],
    );

    // do_draw_clock();
    do_draw_clock();

    // C: GameDrawLives();
    game_draw_lives();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering::Relaxed;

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

    // set_mode writes the discriminant; mode() reads it back typed.
    #[test]
    fn mode_accessors_round_trip_every_variant() {
        for m in [
            GameMode::Normal,
            GameMode::Maria,
            GameMode::Running,
            GameMode::Toilet,
        ] {
            GAME_STATE.set_mode(m);
            assert_eq!(GAME_STATE.mode(), m);
        }
        GAME_STATE.set_mode(GameMode::Normal);
    }

    // A foreign byte can only appear if some future code bypasses
    // set_mode; the original C would silently play on the wrong mode.
    #[test]
    #[should_panic(expected = "discriminants only")]
    fn mode_from_a_foreign_byte_panics() {
        GameMode::from_u8(7);
    }

    #[test]
    fn change_level_above_guard() {
        let state = &*GAME_STATE;
        let mut world = Game::new(0);
        let above = Direction::Above;

        // Set current room + Willy's x (tile kept consistent).
        let setup = |level: i32, x: i32| {
            state.level.store(level, Relaxed);
            let mut m = state.miner.lock().expect("GAME_STATE.miner lock poisoned");
            m.x = x;
            m.y = 104;
            m.tile = 13 * 32 + (x / 8);
            m.air = 0;
        };
        let mut change = |dir: Direction| {
            let mut m = state.miner.lock().expect("GAME_STATE.miner lock poisoned");
            game_change_level(&mut world, dir, &mut m);
        };

        // Guarded: entering The Drive from below with 22 < x < 32 is blocked.
        setup(45, 25);
        change(above);
        assert_eq!(state.level.load(Relaxed), 45);
        assert_eq!(
            state
                .miner
                .lock()
                .expect("GAME_STATE.miner lock poisoned")
                .air,
            2
        );

        // Guarded: entering First Landing from below with x > 182 is blocked.
        setup(22, 200);
        change(above);
        assert_eq!(state.level.load(Relaxed), 22);
        assert_eq!(
            state
                .miner
                .lock()
                .expect("GAME_STATE.miner lock poisoned")
                .air,
            2
        );

        // Boundaries are strict: x == 22 and x == 182 are NOT blocked.
        setup(45, 22);
        change(above);
        assert_eq!(state.level.load(Relaxed), THEDRIVE); // 4
        assert_eq!(
            state
                .miner
                .lock()
                .expect("GAME_STATE.miner lock poisoned")
                .y,
            104
        ); // Above branch repositions

        setup(22, 182);
        change(above);
        assert_eq!(state.level.load(Relaxed), FIRSTLANDING); // 28

        // Unguarded plain Above transition: First Landing (28) -> Top Landing (34).
        setup(28, 40);
        change(above);
        assert_eq!(state.level.load(Relaxed), 34);
    }
}
